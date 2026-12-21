//! Explicit continuous playback job with a persistent owner thread.
use super::{
    PLAYBACK_UPDATE_BUDGET, PlaybackConfig, PlaybackMix, SurroundOutput,
    in_place::{InPlaceRoute, Startup, StereoCleanup},
    processor::StereoEqStream,
    resources::RouteDirectory,
    route::{OwnedRoute, RouteObserver},
    server::{self, Pactl},
    target::OutputTarget,
};
use crate::{
    audio_update as updates,
    error::{Error, Result},
    model::{PlaybackLayout, StereoPresentation, SurroundLevels, SurroundRoom},
};
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackOwner {
    pub profile_id: uuid::Uuid,
    pub device_id: String,
    pub revision: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SurroundActivity {
    Attached,
    WaitingForStream,
    Checking,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PlaybackStatus {
    pub phase: String,
    pub owner: Option<PlaybackOwner>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub followed_profile: Option<PlaybackOwner>,
    pub output: String,
    #[serde(default)]
    pub in_place: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surround_activity: Option<SurroundActivity>,
    #[serde(default)]
    pub started_without_direct_policy: bool,
    pub target: Option<OutputTarget>,
    pub gains: [f32; 10],
    #[serde(default)]
    pub levels: SurroundLevels,
    #[serde(default)]
    pub room: SurroundRoom,
    #[serde(default)]
    pub stereo_presentation: StereoPresentation,
    #[serde(default)]
    pub layout: PlaybackLayout,
    pub frames: u64,
    pub peak: f32,
    pub error: Option<String>,
}
struct Shared {
    cancel: AtomicBool,
    stop_time: Mutex<Option<Instant>>,
    status: Mutex<PlaybackStatus>,
    stereo_cleanup: Mutex<Option<StereoCleanup>>,
}
impl Shared {
    fn request_stop(&self) {
        if let Ok(mut time) = self.stop_time.lock() {
            time.get_or_insert_with(Instant::now);
        }
        self.cancel.store(true, Ordering::Release);
        if let Ok(mut status) = self.status.lock()
            && matches!(status.phase.as_str(), "Running" | "Recovering")
        {
            status.phase = "Stopping".into();
        }
    }
    fn cleanup_deadline(&self) -> Instant {
        self.stop_time
            .lock()
            .ok()
            .and_then(|time| *time)
            .unwrap_or_else(Instant::now)
            // Reserve100ms of the1s worker Stop bound for joining/reaping and
            // status publication after a stalled control request times out.
            + Duration::from_millis(900)
    }
    fn retain_stereo_cleanup(&self, pending: Option<StereoCleanup>) {
        if let Some(cleanup) = pending
            && let Ok(mut stored) = self.stereo_cleanup.lock()
        {
            *stored = Some(cleanup);
        }
    }

    fn status(&self) -> PlaybackStatus {
        self.status
            .lock()
            .map(|status| status.clone())
            .unwrap_or_else(|_| PlaybackStatus {
                phase: "Failed".into(),
                error: Some("Playback status is unavailable".into()),
                ..Default::default()
            })
    }
}
enum Change {
    Manual(u64),
    Follow(Option<PlaybackOwner>),
}

enum Route {
    Virtual(Box<OwnedRoute>),
    InPlace(Box<InPlaceRoute>),
}

impl Route {
    fn close(&mut self, deadline: Instant) -> Result<()> {
        match self {
            Self::Virtual(route) => route.close(deadline),
            Self::InPlace(route) => route.close(deadline),
        }
    }

    fn endpoint(&self) -> &OutputTarget {
        match self {
            Self::Virtual(route) => &route.target,
            Self::InPlace(route) => route.endpoint(),
        }
    }

    fn output(&self) -> &str {
        match self {
            Self::Virtual(route) => route.sink(),
            Self::InPlace(route) => &route.endpoint().name,
        }
    }
}

pub struct PlaybackJob {
    shared: Arc<Shared>,
    updates: SyncSender<updates::Update<(PlaybackMix, Change)>>,
    worker: Option<JoinHandle<()>>,
    baseline_mix: PlaybackMix,
    follow: updates::FollowState<FollowProfile>,
}

#[derive(Clone, PartialEq)]
pub(crate) struct FollowProfile {
    pub owner: PlaybackOwner,
    pub mix: PlaybackMix,
}

pub fn recover_orphans(root: &Path) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let directory = RouteDirectory::open_for_recovery(root, deadline)?;
    server::recover(&directory, &mut Pactl, deadline)
}
fn monitor(
    observer: RouteObserver,
    shared: Arc<Shared>,
) -> Result<(Receiver<String>, JoinHandle<()>)> {
    const CHECK_INTERVAL: Duration = Duration::from_millis(500);
    // Three inventory requests share this budget. A responsive but busy
    // server can take longer than the ordinary polling interval.
    const CHECK_TIMEOUT: Duration = Duration::from_secs(1);
    let (errors, receive) = mpsc::sync_channel(1);
    let worker = std::thread::Builder::new()
        .name("logilux-output-watch".into())
        .spawn(move || {
            let mut timed_out = false;
            while !shared.cancel.load(Ordering::Acquire) {
                let start = Instant::now();
                let result = observer.check(start + CHECK_TIMEOUT, &shared.cancel);
                let error = match result {
                    Ok(true) => {
                        timed_out = false;
                        None
                    }
                    Ok(false) => Some("Playback output disconnected".into()),
                    // The running audio helper still owns and pins the same
                    // stream. Give one slow inventory a fresh, bounded check.
                    Err(Error::Timeout) if !timed_out => {
                        timed_out = true;
                        None
                    }
                    Err(Error::Timeout) => Some("Playback output check timed out".into()),
                    Err(error) => Some(error.to_string()),
                };
                if let Some(error) = error {
                    if !shared.cancel.load(Ordering::Acquire) {
                        let _ = errors.try_send(error);
                    }
                    return;
                }
                while !shared.cancel.load(Ordering::Acquire) && start.elapsed() < CHECK_INTERVAL {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        })?;
    Ok((receive, worker))
}
fn validate_update(status: &PlaybackStatus, shared: &Shared, change: &Change) -> Result<()> {
    let current = status
        .owner
        .as_ref()
        .filter(|_| status.phase == "Running" && !shared.cancel.load(Ordering::Acquire))
        .ok_or_else(|| Error::Unavailable("Playback is no longer running".into()))?;
    match change {
        Change::Manual(revision)
            if *revision <= current.revision || status.followed_profile.is_some() =>
        {
            Err(Error::Unavailable(
                "Playback saved revision is stale or a linked profile is active".into(),
            ))
        }
        Change::Follow(Some(profile))
            if profile.device_id != current.device_id || profile.revision == 0 =>
        {
            Err(Error::Unavailable(
                "Linked EQ belongs to another device or has no saved revision".into(),
            ))
        }
        _ => Ok(()),
    }
}

fn publish_update(status: &mut PlaybackStatus, mix: PlaybackMix, change: Change) {
    status.gains = mix.gains;
    status.levels = mix.levels;
    status.room = mix.room;
    status.stereo_presentation = mix.stereo_presentation;
    match change {
        Change::Manual(revision) => status.owner.as_mut().unwrap().revision = revision,
        Change::Follow(profile) => status.followed_profile = profile,
    }
}

fn apply_update(
    route: &mut Route,
    shared: &Shared,
    command: updates::Update<(PlaybackMix, Change)>,
) -> Result<()> {
    if !command.active() {
        return Ok(());
    }
    let lock_status = || {
        shared
            .status
            .lock()
            .map_err(|_| Error::Unavailable("Playback status is unavailable".into()))
    };
    match route {
        Route::Virtual(route) => {
            let ready = route.check(Instant::now() + Duration::from_millis(500), &shared.cancel);
            command.commit(|(mix, change)| {
                if !ready? {
                    return Err(Error::Unavailable("Playback output disconnected".into()));
                }
                let mut status = lock_status()?;
                validate_update(&status, shared, &change)?;
                route.update(mix)?;
                publish_update(&mut status, mix, change);
                Ok(())
            });
        }
        Route::InPlace(route) => {
            let mut failed = None;
            command.execute_bounded(PLAYBACK_UPDATE_BUDGET, |(mix, change), deadline| {
                validate_update(&shared.status(), shared, &change)?;
                if !route
                    .update(mix, deadline, &shared.cancel)
                    .inspect_err(|error| {
                        failed = Some(error.to_string());
                    })?
                {
                    return Err(Error::Unavailable(
                        "Play a matching surround stream on your headset before updating EQ".into(),
                    ));
                }
                let mut status = lock_status()?;
                validate_update(&status, shared, &change)?;
                publish_update(&mut status, mix, change);
                Ok(())
            });
            if let Some(error) = failed {
                return Err(Error::Unavailable(error));
            }
        }
    }
    Ok(())
}
fn run_loop(
    route: &mut Route,
    shared: &Shared,
    commands: Receiver<updates::Update<(PlaybackMix, Change)>>,
    errors: Option<Receiver<String>>,
) -> Result<()> {
    while !shared.cancel.load(Ordering::Acquire) {
        match errors.as_ref().map(Receiver::try_recv) {
            Some(Ok(error)) => return Err(Error::Unavailable(error)),
            Some(Err(mpsc::TryRecvError::Disconnected)) => {
                return Err(Error::Unavailable("Playback output monitor ended".into()));
            }
            _ => {}
        }
        let update = commands
            .try_recv()
            .map_or(Ok(()), |command| apply_update(route, shared, command));
        if shared.cancel.load(Ordering::Acquire) {
            break;
        }
        match route {
            Route::InPlace(route) => {
                // A failed control write can observe a policy restart before
                // the lease process receives the matching removal event.
                let grace = if update.is_err() {
                    Duration::from_millis(250)
                } else {
                    Duration::ZERO
                };
                let result = update.and_then(|()| route.tick(&shared.cancel));
                if let Ok(Some(activity)) = result
                    && let Ok(mut status) = shared.status.lock()
                    && !shared.cancel.load(Ordering::Acquire)
                {
                    status.surround_activity = Some(activity);
                }
                if let Err(error) = result {
                    let ended = route.stereo_helper_ended(Instant::now() + grace, &shared.cancel);
                    if shared.cancel.load(Ordering::Acquire) {
                        break;
                    }
                    if !ended {
                        return Err(error);
                    }
                    let mix = {
                        let mut status = shared.status.lock().map_err(|_| {
                            Error::Unavailable("Playback status is unavailable".into())
                        })?;
                        if shared.cancel.load(Ordering::Acquire) {
                            break;
                        }
                        status.phase = "Recovering".into();
                        PlaybackMix {
                            gains: status.gains,
                            levels: status.levels,
                            room: status.room,
                            stereo_presentation: status.stereo_presentation,
                        }
                    };
                    let result = route.restore_stereo(mix, &shared.cancel);
                    if shared.cancel.load(Ordering::Acquire) {
                        break;
                    }
                    result.map_err(|error| {
                        Error::Unavailable(format!(
                            "Could not restore playback EQ on the original output ({error})"
                        ))
                    })?;
                    if let Ok(mut status) = shared.status.lock()
                        && !shared.cancel.load(Ordering::Acquire)
                    {
                        status.phase = "Running".into();
                    }
                }
            }
            Route::Virtual(route) => {
                update?;
                let progress = route.tick(&shared.cancel)?;
                if progress.frames > 0
                    && let Ok(mut status) = shared.status.lock()
                {
                    status.frames = status.frames.saturating_add(progress.frames);
                    status.peak = progress.peak;
                }
            }
        }
    }
    Ok(())
}
// Keep teardown on the worker, including when a start caller disappears.
struct Start {
    root: std::path::PathBuf,
    helper: std::path::PathBuf,
    selected: String,
    pinned: Option<OutputTarget>,
    config: PlaybackConfig,
    owner: PlaybackOwner,
    deadline: Instant,
}
fn worker(
    start: Start,
    shared: &Arc<Shared>,
    commands: Receiver<updates::Update<(PlaybackMix, Change)>>,
    ready: SyncSender<Result<()>>,
) {
    let Start {
        root,
        helper,
        selected,
        pinned,
        config,
        owner,
        deadline,
    } = start;
    let mut pending_start = None;
    let route = (|| {
        let setup_end = deadline - Duration::from_millis(100);
        let direct = pinned.as_ref().filter(|_| {
            config.layout == PlaybackLayout::Stereo
                || config.surround_output != SurroundOutput::LogiluxHeadphones
        });
        let started_without_direct_policy = if let Some(target) = direct {
            match InPlaceRoute::try_start(
                &helper,
                target.clone(),
                config,
                setup_end,
                &shared.cancel,
                &mut pending_start,
            )? {
                Startup::Active(route) => {
                    pending_start = route.stereo_cleanup();
                    server::recover(&RouteDirectory::open(&root)?, &mut Pactl, setup_end)?;
                    return Ok((Route::InPlace(route), false));
                }
                Startup::PolicyMissing => true,
                Startup::Unavailable => false,
            }
        } else {
            false
        };
        OwnedRoute::start(
            &root,
            &helper,
            &selected,
            pinned,
            config,
            setup_end,
            &shared.cancel,
        )
        .map(|route| {
            (
                Route::Virtual(Box::new(route)),
                started_without_direct_policy,
            )
        })
    })();
    let (mut route, started_without_direct_policy) = match route {
        Ok(route) => route,
        Err(error) => {
            if let Some(cleanup) = pending_start
                && cleanup.verify(deadline, &AtomicBool::new(false)).is_err()
            {
                shared.retain_stereo_cleanup(Some(cleanup));
            }
            if let Ok(mut status) = shared.status.lock() {
                status.phase = "Failed".into();
                status.error = Some(error.to_string());
            }
            let _ = ready.send(Err(error));
            return;
        }
    };
    let watch = match &route {
        Route::Virtual(route) => route
            .observer()
            .and_then(|observer| monitor(observer, shared.clone()))
            .map(Some),
        Route::InPlace(_) => Ok(None),
    };
    let (errors, watch) = match watch {
        Ok(Some((errors, watch))) => (Some(errors), Some(watch)),
        Ok(None) => (None, None),
        Err(error) => {
            let cleanup = route.close(deadline);
            let detail = cleanup
                .err()
                .map(|e| format!("{error}; cleanup pending: {e}"))
                .unwrap_or_else(|| error.to_string());
            let _ = ready.send(Err(Error::Unavailable(detail)));
            return;
        }
    };
    if let Ok(mut status) = shared.status.lock() {
        status.phase = "Running".into();
        status.owner = Some(owner);
        status.output = route.output().into();
        status.target = Some(route.endpoint().clone());
        status.in_place = matches!(route, Route::InPlace(_));
        status.surround_activity = match &route {
            Route::InPlace(route) => route.initial_surround_activity(),
            Route::Virtual(_) => None,
        };
        status.started_without_direct_policy = started_without_direct_policy;
        status.gains = config.gains;
        status.levels = config.levels;
        status.room = config.room;
        status.stereo_presentation = config.stereo_presentation;
        status.layout = config.layout;
    }
    if ready.send(Ok(())).is_err() {
        shared.request_stop();
        if route.close(deadline).is_err()
            && let Route::InPlace(route) = &mut route
        {
            shared.retain_stereo_cleanup(route.take_stereo_cleanup());
        }
        if let Some(watch) = watch {
            let _ = watch.join();
        }
        return;
    }
    // run borrows the route so explicit teardown can combine transfer and server
    // errors and retain an unconfirmed cleanup record.
    let result = run_loop(&mut route, shared, commands, errors);
    shared.cancel.store(true, Ordering::Release);
    if let Ok(mut status) = shared.status.lock() {
        status.phase = "Stopping".into();
        status.error = result.as_ref().err().map(ToString::to_string);
    }
    let cleanup = route.close(shared.cleanup_deadline());
    let cleanup_failed = cleanup.is_err();
    if cleanup_failed && let Route::InPlace(route) = &mut route {
        shared.retain_stereo_cleanup(route.take_stereo_cleanup());
    }
    let watch_result = watch.map_or(Ok(()), JoinHandle::join);
    let error = match (result, cleanup, watch_result) {
        (Ok(()), Ok(()), Ok(())) => None,
        (Err(error), Err(cleanup), _) => {
            Some(format!("{error}; playback cleanup pending: {cleanup}"))
        }
        (Err(error), _, _) | (_, Err(error), _) => Some(error.to_string()),
        _ => Some("Playback output monitor ended unexpectedly".into()),
    };
    if let Ok(mut status) = shared.status.lock() {
        status.phase = if cleanup_failed { "Failed" } else { "Stopped" }.into();
        status.error = error;
        status.peak = 0.;
        status.surround_activity = None;
    }
}
fn await_start(
    mut job: PlaybackJob,
    receive: Receiver<Result<()>>,
    deadline: Instant,
    pending: &mut Option<StereoCleanup>,
) -> Result<PlaybackJob> {
    match receive.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        Ok(Ok(())) => Ok(job),
        Ok(Err(error)) => {
            job.stop();
            *pending = job.take_stereo_cleanup();
            Err(error)
        }
        Err(_) => {
            // Release the rendezvous before joining a worker that may be just
            // about to report readiness after this caller's deadline.
            drop(receive);
            job.stop();
            *pending = job.take_stereo_cleanup();
            Err(Error::Unavailable(
                "Playback startup timed out; inspect status or retry to recover pending cleanup"
                    .into(),
            ))
        }
    }
}
impl PlaybackJob {
    pub fn start(
        root: &Path,
        selected: &str,
        gains: [f32; 10],
        owner: PlaybackOwner,
    ) -> Result<Self> {
        Self::start_with_helper(root, selected, gains, owner, &super::audio_helper_path()?)
    }
    /// Library embedders provide the matching helper explicitly. Desktop builds
    /// use `start`, resolving the sibling installed executable without PATH.
    pub fn start_with_helper(
        root: &Path,
        selected: &str,
        gains: [f32; 10],
        owner: PlaybackOwner,
        helper: &Path,
    ) -> Result<Self> {
        Self::start_selected(
            Start {
                root: root.to_owned(),
                helper: helper.to_owned(),
                selected: selected.to_owned(),
                pinned: None,
                config: PlaybackConfig {
                    gains,
                    ..Default::default()
                },
                owner,
                deadline: Instant::now() + Duration::from_secs(5),
            },
            &mut None,
        )
    }

    fn start_selected(start: Start, pending: &mut Option<StereoCleanup>) -> Result<Self> {
        let Start {
            deadline,
            ref owner,
            config,
            ..
        } = start;
        if Instant::now() >= deadline {
            return Err(Error::Timeout);
        }
        if owner.revision == 0
            || owner.device_id.is_empty()
            || owner.device_id.len() > 1024
            || owner.device_id.chars().any(char::is_control)
        {
            return Err(Error::Protocol(
                "Playback requires a valid saved owner revision".into(),
            ));
        }
        config.mix().validate()?;
        StereoEqStream::new(config.gains)?;
        let shared = Arc::new(Shared {
            cancel: AtomicBool::new(false),
            stop_time: Mutex::new(None),
            stereo_cleanup: Mutex::new(None),
            status: Mutex::new(PlaybackStatus {
                phase: "Starting".into(),
                ..Default::default()
            }),
        });
        let (updates, commands) = mpsc::sync_channel(1);
        let (ready, receive) = mpsc::sync_channel(0);
        let baseline_mix = config.mix();
        let status = shared.clone();
        let worker = std::thread::Builder::new()
            .name("logilux-playback".into())
            .spawn(move || worker(start, &status, commands, ready))?;
        let job = Self {
            shared,
            updates,
            worker: Some(worker),
            baseline_mix,
            follow: Default::default(),
        };
        await_start(job, receive, deadline, pending)
    }
    /// Begin on an already resolved identity supplied by the device service.
    pub fn start_with_target(
        root: &Path,
        target: OutputTarget,
        gains: [f32; 10],
        owner: PlaybackOwner,
        helper: &Path,
    ) -> Result<Self> {
        Self::start_with_target_until(
            root,
            target,
            PlaybackConfig {
                gains,
                ..Default::default()
            },
            owner,
            helper,
            Instant::now() + Duration::from_secs(5),
            &mut None,
        )
    }
    pub(crate) fn start_with_target_until(
        root: &Path,
        target: OutputTarget,
        config: PlaybackConfig,
        owner: PlaybackOwner,
        helper: &Path,
        deadline: Instant,
        pending: &mut Option<StereoCleanup>,
    ) -> Result<Self> {
        Self::start_selected(
            Start {
                root: root.to_owned(),
                helper: helper.to_owned(),
                selected: target.name.clone(),
                pinned: Some(target),
                config,
                owner,
                deadline,
            },
            pending,
        )
    }
    pub fn is_finished(&self) -> bool {
        self.worker.as_ref().is_none_or(JoinHandle::is_finished)
    }
    pub fn status(&self) -> PlaybackStatus {
        self.shared.status()
    }
    pub fn update(&mut self, mix: impl Into<PlaybackMix>, revision: u64) -> Result<()> {
        let mix = mix.into();
        mix.validate()?;
        StereoEqStream::new(mix.gains)?;
        let status = self.status();
        if self.follow.enabled() || status.followed_profile.is_some() {
            return Err(Error::Unavailable(
                "Playback is following a linked profile".into(),
            ));
        }
        if status.phase != "Running"
            || status
                .owner
                .as_ref()
                .is_none_or(|owner| revision <= owner.revision)
        {
            return Err(Error::Unavailable(
                "Playback requires a newer saved revision of its running owner".into(),
            ));
        }
        let (command, waiter) = updates::pair((mix, Change::Manual(revision)));
        self.updates.try_send(command).map_err(|_| {
            Error::Unavailable("Playback update is already pending or its worker ended".into())
        })?;
        waiter.wait(Duration::from_secs(1))?;
        self.baseline_mix = mix;
        Ok(())
    }

    pub(crate) fn follow_profile(&mut self, desired: Option<FollowProfile>, now: Instant) {
        let status = self.status();
        let needs_update = status.phase == "Running"
            && status.followed_profile.as_ref() != desired.as_ref().map(|profile| &profile.owner);
        self.follow
            .reconcile(desired, now, needs_update, |profile| {
                let mix = profile.map_or(self.baseline_mix, |profile| profile.mix);
                let change = Change::Follow(profile.map(|profile| profile.owner.clone()));
                let (command, pending) = updates::pair((mix, change));
                self.updates.try_send(command).map_err(|_| {
                    Error::Unavailable("Playback worker cannot accept a linked EQ update".into())
                })?;
                Ok(pending)
            });
    }

    pub(crate) fn follow_error(&self) -> Option<&str> {
        self.follow.error()
    }
    pub(crate) fn take_stereo_cleanup(&mut self) -> Option<StereoCleanup> {
        self.shared.stereo_cleanup.lock().ok()?.take()
    }

    pub fn stop(&mut self) -> PlaybackStatus {
        self.shared.request_stop();
        if let Some(worker) = self.worker.take()
            && worker.join().is_err()
            && let Ok(mut status) = self.shared.status.lock()
        {
            status.phase = "Failed".into();
            status.error =
                Some("Playback worker ended unexpectedly; retry startup for scoped cleanup".into());
        }
        self.status()
    }
}
impl Drop for PlaybackJob {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};
    fn owner() -> PlaybackOwner {
        PlaybackOwner {
            profile_id: uuid::Uuid::nil(),
            device_id: "synthetic-headset".into(),
            revision: 1,
        }
    }
    #[test]
    fn a_new_target_cancels_the_queued_curve_and_has_its_own_settle_time() {
        let current = owner();
        let shared = Arc::new(Shared {
            cancel: AtomicBool::new(false),
            stop_time: Mutex::new(None),
            stereo_cleanup: Mutex::new(None),
            status: Mutex::new(PlaybackStatus {
                phase: "Running".into(),
                owner: Some(current.clone()),
                ..Default::default()
            }),
        });
        let (updates, commands) = mpsc::sync_channel(1);
        let mut job = PlaybackJob {
            shared,
            updates,
            worker: None,
            baseline_mix: PlaybackMix::default(),
            follow: Default::default(),
        };
        let desired = |gain| FollowProfile {
            owner: PlaybackOwner {
                profile_id: uuid::Uuid::new_v4(),
                ..current.clone()
            },
            mix: PlaybackMix {
                gains: [gain; 10],
                levels: SurroundLevels([gain as u8; 8]),
                room: SurroundRoom::Sports,
                stereo_presentation: StereoPresentation::Wide,
            },
        };
        let first = desired(3.);
        let second = desired(6.);
        let now = Instant::now();
        job.follow_profile(Some(first.clone()), now);
        assert!(commands.try_recv().is_err());
        job.follow_profile(Some(first), now + Duration::from_millis(350));
        let stale = commands.try_recv().unwrap();
        assert!(stale.active());
        job.follow_profile(Some(second.clone()), now + Duration::from_millis(400));
        assert!(!stale.active());
        assert!(commands.try_recv().is_err());
        job.follow_profile(Some(second), now + Duration::from_millis(750));
        let next = commands.try_recv().unwrap();
        assert!(next.active());
        assert_eq!(next.payload.0.gains, [6.; 10]);
        assert_eq!(next.payload.0.levels, SurroundLevels([6; 8]));
        assert_eq!(next.payload.0.room, SurroundRoom::Sports);
        assert_eq!(next.payload.0.stereo_presentation, StereoPresentation::Wide);
    }

    #[test]
    fn timed_out_start_releases_its_rendezvous_before_joining_worker() {
        let stalled = Arc::new(AtomicBool::new(false));
        let observed = stalled.clone();
        let (ready, receive) = mpsc::sync_channel(0);
        let (updates, _commands) = mpsc::sync_channel(1);
        let worker = std::thread::spawn(move || {
            let (sent, result) = mpsc::channel();
            let blocked = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(20));
                let closed = ready.send(Ok(())).is_err();
                let _ = sent.send(closed);
            });
            if result.recv_timeout(Duration::from_millis(150)) != Ok(true) {
                observed.store(true, Ordering::Release);
            } else {
                blocked.join().unwrap();
            }
        });
        let shared = Arc::new(Shared {
            cancel: AtomicBool::new(false),
            stop_time: Mutex::new(None),
            stereo_cleanup: Mutex::new(None),
            status: Mutex::new(PlaybackStatus::default()),
        });
        let job = PlaybackJob {
            shared,
            updates,
            worker: Some(worker),
            baseline_mix: PlaybackMix::default(),
            follow: Default::default(),
        };
        assert!(
            await_start(
                job,
                receive,
                Instant::now() + Duration::from_millis(1),
                &mut None
            )
            .is_err()
        );
        assert!(
            !stalled.load(Ordering::Acquire),
            "timed-out caller left a live rendezvous receiver while joining"
        );
    }
    #[test]
    fn invalid_owner_or_eq_rejects_before_any_state_or_audio_mutation() {
        let root = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let mut bad = owner();
        bad.revision = 0;
        assert!(PlaybackJob::start(root.path(), "unused", [0.; 10], bad).is_err());
        let mut bad = owner();
        bad.device_id.clear();
        assert!(PlaybackJob::start(root.path(), "unused", [0.; 10], bad).is_err());
        assert!(PlaybackJob::start(root.path(), "unused", [f32::NAN; 10], owner()).is_err());
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    }
    #[test]
    #[ignore = "requires tests/private_audio.py; private virtual outputs only"]
    fn private_continuous_job_survives_start_caller_and_acknowledges_saved_updates() {
        assert_eq!(std::env::var("LOGILUX_PRIVATE_AUDIO").as_deref(), Ok("1"));
        let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap();
        assert!(runtime.starts_with("/tmp/logilux-audio-qa-"));
        let root = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in(runtime)
            .unwrap();
        let state = root.path().to_owned();
        let mut job = std::thread::spawn(move || {
            PlaybackJob::start(&state, "logilux_qa_baseline", [0.; 10], owner()).unwrap()
        })
        .join()
        .unwrap();
        let before = job.status();
        assert_eq!(before.phase, "Running");
        std::thread::sleep(Duration::from_millis(350));
        assert_eq!(job.status().phase, "Running");
        job.update([3.; 10], 2).unwrap();
        let active = job.status();
        assert_eq!(active.owner.unwrap().revision, 2);
        assert_eq!(active.gains, [3.; 10]);
        assert_eq!(active.output, before.output);
        assert!(job.update([6.; 10], 1).is_err());
        assert!(job.update([f32::NAN; 10], 3).is_err());
        assert_eq!(job.status().gains, [3.; 10]);
        let now = Instant::now();
        let stopped = job.stop();
        assert!(now.elapsed() < Duration::from_secs(1));
        assert_eq!(stopped.phase, "Stopped");
        assert!(stopped.error.is_none(), "{stopped:?}");
        assert_eq!(job.stop().phase, "Stopped");
        assert!(
            RouteDirectory::open(root.path())
                .unwrap()
                .records()
                .unwrap()
                .is_empty()
        );
    }
}
