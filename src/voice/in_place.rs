//! Service worker for effects on the selected PipeWire microphone.
use super::{
    FollowVoice, MIC_POLICY, MICROPHONE_ACTIVITY_UNKNOWN, MicrophoneActivity,
    VIRTUAL_INPUT_REQUIRED, VoiceProfile, VoiceStatus, direct_journal,
};
use crate::{
    audio_update::{self, FollowState, Update},
    capture::SourceTarget,
    dsp::{
        VoiceConfig, VoiceStream,
        direct_meter::{HELPER_ENV, MeterOwner},
    },
    error::{Error, Result},
    playback::process::{self, AudioHelper},
};
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use uuid::Uuid;

const CHANGE_BUDGET: Duration = Duration::from_secs(4);
const HANDOFF_VERIFICATION_BUDGET: Duration = Duration::from_millis(1500);

struct Route {
    helper: PathBuf,
    journal: Option<PathBuf>,
    source: SourceTarget,
    graph: Uuid,
    server_cookie: Option<u32>,
    cookie_prefix: Vec<u8>,
    lease: AudioHelper,
    config: VoiceConfig,
    readback: Readback,
    unconfirmed: bool,
    detach_unverified: bool,
    handoff_failure: Option<String>,
    activity: ActivityQuery,
    meter: Option<MeterOwner>,
}

pub(crate) struct DirectCleanup {
    pub(crate) helper: PathBuf,
    pub(crate) source: SourceTarget,
    pub(crate) graph: Uuid,
    pub(crate) server_cookie: Option<u32>,
    pub(crate) config: VoiceConfig,
    pub(crate) receipt_required: bool,
    pub(crate) journal: Option<PathBuf>,
}

impl DirectCleanup {
    pub(crate) fn verify(&self, deadline: Instant) -> Result<()> {
        self.verify_until(deadline, &AtomicBool::new(false))
    }

    fn verify_until(&self, deadline: Instant, stop: &AtomicBool) -> Result<()> {
        let record = if let Some(state) = &self.journal {
            let Some(record) = direct_journal::find(state, self.graph)? else {
                // The helper records its lease before publishing it. A reaped
                // helper with no file has either verified retirement or never published.
                return Ok(());
            };
            if record
                .peer
                .as_ref()
                .is_some_and(direct_journal::PipeWirePeer::retired)
            {
                direct_journal::remove(state, self.graph)?;
                return Ok(());
            }
            Some(record)
        } else {
            None
        };
        let mut command = request(
            &self.helper,
            "verify-mic-detached",
            &self.source,
            self.graph,
            &self.config,
            record
                .as_ref()
                .map(|record| record.server_cookie)
                .or(self.server_cookie),
            record
                .as_ref()
                .map_or(self.receipt_required, |record| record.receipt_required),
        );
        if let Some(record) = record {
            command.env(direct_journal::RECOVERY_SOCKET_ENV, record.socket);
        }
        verify_detached(command, deadline, stop)?;
        if let Some(state) = &self.journal {
            direct_journal::remove(state, self.graph)?;
        }
        Ok(())
    }
}

fn request(
    helper: &Path,
    action: &str,
    source: &SourceTarget,
    graph: Uuid,
    config: &VoiceConfig,
    server_cookie: Option<u32>,
    receipt_required: bool,
) -> Command {
    let mut spec = json!({
        "source": source, "graph": graph, "config": config, "server_cookie": server_cookie,
        "report_cookie": matches!(action, "start-mic" | "start-mic-handoff"),
        "receipt_required": receipt_required,
    });
    if action == "set-mic" {
        spec["report_update_status"] = true.into();
    }
    let mut command = Command::new(helper);
    command
        .env_remove(direct_journal::STATE_ENV)
        .env_remove(direct_journal::RECOVERY_SOCKET_ENV)
        .env_remove(HELPER_ENV)
        .arg(action)
        .arg(spec.to_string());
    command
}

#[derive(PartialEq, Eq)]
pub(super) enum Availability {
    Ready(Readback),
    Unsupported,
    PolicyMissing,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Readback {
    Properties,
    Dsp,
}

struct Settings<'a> {
    config: &'a VoiceConfig,
    readback: Readback,
}

pub(super) fn availability(
    helper: &Path,
    source: &SourceTarget,
    config: &VoiceConfig,
    deadline: Instant,
    stop: &AtomicBool,
) -> Result<Availability> {
    let reply = process::output(
        request(
            helper,
            "probe-mic",
            source,
            Uuid::new_v4(),
            config,
            None,
            false,
        ),
        deadline.min(Instant::now() + Duration::from_secs(1)),
        stop,
    )?;
    match reply.strip_prefix(MIC_POLICY.as_bytes()) {
        Some(b" yes\n") => Ok(Availability::Ready(Readback::Properties)),
        Some(b" receipt\n") => Ok(Availability::Ready(Readback::Dsp)),
        Some(b" no\n") => Ok(Availability::Unsupported),
        Some(b" no-policy\n") => Ok(Availability::PolicyMissing),
        _ => Err(Error::Protocol("Unexpected microphone policy reply".into())),
    }
}

impl Route {
    fn open(
        helper: &Path,
        source: SourceTarget,
        settings: Settings<'_>,
        deadline: Instant,
        stop: &AtomicBool,
        cleanup: &mut Vec<DirectCleanup>,
        journal: Option<&Path>,
    ) -> Result<Self> {
        let mut route = Self::spawn(
            helper,
            source,
            settings,
            "start-mic",
            deadline,
            stop,
            journal,
        )?;
        if let Err(error) = route.wait_ready(deadline, stop) {
            route.discard_provisional(cleanup);
            return Err(error);
        }
        Ok(route)
    }

    fn spawn(
        helper: &Path,
        source: SourceTarget,
        settings: Settings<'_>,
        action: &str,
        deadline: Instant,
        stop: &AtomicBool,
        journal: Option<&Path>,
    ) -> Result<Self> {
        let graph = Uuid::new_v4();
        let receipt_required = settings.readback == Readback::Dsp;
        let mut command = request(
            helper,
            action,
            &source,
            graph,
            settings.config,
            None,
            receipt_required,
        );
        let meter = match MeterOwner::start(graph) {
            Ok(meter) => Some(meter),
            Err(error) if receipt_required => {
                return Err(Error::Unavailable(format!(
                    "Microphone DSP readback: {error}"
                )));
            }
            Err(_) => None,
        };
        if meter.is_some() {
            command.env(HELPER_ENV, "1");
        }
        if let Some(state) = journal {
            command.env(direct_journal::STATE_ENV, state);
        }
        let lease = AudioHelper::spawn(command, deadline, stop)?;
        Ok(Self {
            helper: helper.to_owned(),
            journal: journal.map(Path::to_owned),
            source,
            graph,
            server_cookie: None,
            cookie_prefix: Vec::new(),
            lease,
            config: settings.config.clone(),
            readback: settings.readback,
            unconfirmed: false,
            detach_unverified: false,
            handoff_failure: None,
            activity: ActivityQuery::Scheduled(Instant::now() + ACTIVITY_INTERVAL),
            meter,
        })
    }

    fn wait_ready(&mut self, deadline: Instant, stop: &AtomicBool) -> Result<()> {
        loop {
            if stop.load(Ordering::Acquire) {
                return Err(Error::Unavailable("Microphone setup cancelled".into()));
            }
            if Instant::now() >= deadline {
                return Err(Error::Timeout);
            }
            self.read_cookie()?;
            if self.server_cookie.is_some() && self.lease.is_ready()? {
                return Ok(());
            }
            self.lease.ensure_process_live()?;
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn read_cookie(&mut self) -> Result<()> {
        if self.server_cookie.is_none() {
            self.server_cookie = self.lease.read_microphone_cookie(&mut self.cookie_prefix)?;
        }
        Ok(())
    }

    fn prepare_change(
        &mut self,
        change: &Change,
        replacement: &mut Option<Self>,
        status: &Mutex<VoiceStatus>,
        deadline: Instant,
        stop: &AtomicBool,
    ) -> Result<Option<&'static str>> {
        let config = &change.config;
        if let Some(input) = &change.source
            && input != &self.source
        {
            let Availability::Ready(readback) =
                availability(&self.helper, input, config, deadline, stop)?
            else {
                return Err(Error::Unavailable(VIRTUAL_INPUT_REQUIRED.into()));
            };
            let release_deadline = deadline - HANDOFF_VERIFICATION_BUDGET;
            let ready_deadline = release_deadline - Duration::from_millis(300);
            let replacement = replacement.insert(Self::spawn(
                &self.helper,
                input.clone(),
                Settings { config, readback },
                "start-mic-handoff",
                ready_deadline,
                stop,
                self.journal.as_deref(),
            )?);
            replacement.wait_ready(ready_deadline, stop)?;
            if Instant::now() >= release_deadline || stop.load(Ordering::Acquire) {
                return Err(Error::Timeout);
            }
            // From here the previous lease is closing. If the replacement
            // cannot be published, retain the cause for the terminal status.
            self.handoff_failure = Some("Microphone input handoff could not be confirmed".into());
            if let Ok(mut status) = status.lock() {
                status.phase = "Switching input".into();
                status.error = None;
                status.clear_direct_level();
            }
            let phase = self
                .release_for_handoff(release_deadline, deadline, stop)
                .and_then(|()| replacement.confirm_activity(deadline, stop))
                .inspect_err(|error| {
                    self.handoff_failure = Some(error.to_string());
                    if let Ok(mut status) = status.lock() {
                        status.phase = "Failed".into();
                        status.applied_character = None;
                        status.error.clone_from(&self.handoff_failure);
                    }
                })?;
            replacement.activity = ActivityQuery::Scheduled(Instant::now() + ACTIVITY_INTERVAL);
            return Ok(Some(phase));
        }
        self.lease.ensure_process_live()?;
        // A killed helper can have written new controls before the reply.
        // Retire the graph if that update cannot be confirmed.
        self.unconfirmed = true;
        let mut command = request(
            &self.helper,
            "set-mic",
            &self.source,
            self.graph,
            config,
            None,
            self.readback == Readback::Dsp,
        );
        if self.meter.is_some() {
            command.env(HELPER_ENV, "1");
        }
        let reply = process::output(command, deadline, stop)?;
        if let Some(reason) = reply
            .strip_prefix(crate::voice::MICROPHONE_UPDATE_UNCHANGED.as_bytes())
            .and_then(|reason| reason.strip_suffix(b"\n"))
            .and_then(|reason| std::str::from_utf8(reason).ok())
            .filter(|reason| !reason.is_empty())
        {
            // The helper either refused before a write or verified rollback.
            // Keep the applied settings and let the next activity check recover.
            self.unconfirmed = false;
            return Err(Error::Unavailable(reason.into()));
        }
        if reply != b"Verified\n" {
            return Err(Error::Protocol("Unexpected microphone readback".into()));
        }
        self.lease.ensure_process_live()?;
        Ok(None)
    }

    fn release_for_handoff(
        &mut self,
        release_deadline: Instant,
        deadline: Instant,
        stop: &AtomicBool,
    ) -> Result<()> {
        let Err(release_error) = self.lease.release(release_deadline) else {
            return Ok(());
        };
        self.detach_unverified = true;
        self.lease.stop()?;
        let result = self.verify_detached(deadline, stop).map_err(|error| {
            let reason = match error {
                Error::Timeout => {
                    "Timed out verifying that the previous microphone effects detached".into()
                }
                error => error.to_string(),
            };
            match release_error {
                Error::Timeout => Error::Unavailable(reason),
                release_error => Error::Unavailable(format!("{release_error}. {reason}")),
            }
        });
        self.detach_unverified = result.is_err();
        result
    }

    fn verify_detached(&self, deadline: Instant, stop: &AtomicBool) -> Result<()> {
        self.cleanup().verify_until(deadline, stop)
    }

    fn cleanup(&self) -> DirectCleanup {
        DirectCleanup {
            helper: self.helper.clone(),
            source: self.source.clone(),
            graph: self.graph,
            server_cookie: self.server_cookie,
            config: self.config.clone(),
            receipt_required: self.readback == Readback::Dsp,
            journal: self.journal.clone(),
        }
    }

    fn confirm_activity(&mut self, deadline: Instant, stop: &AtomicBool) -> Result<&'static str> {
        self.lease.ensure_process_live()?;
        self.lease.verify_microphone_activity()?;
        loop {
            if Instant::now() >= deadline || stop.load(Ordering::Acquire) {
                return Err(Error::Timeout);
            }
            match self.lease.read_microphone_activity()? {
                Some(activity @ (MicrophoneActivity::Idle | MicrophoneActivity::Processing)) => {
                    self.lease.ensure_process_live()?;
                    return Ok(if activity == MicrophoneActivity::Idle {
                        "Waiting for audio"
                    } else {
                        "Processing"
                    });
                }
                Some(
                    MicrophoneActivity::GraphMissing
                    | MicrophoneActivity::PolicyReplaced
                    | MicrophoneActivity::TimedOut,
                ) => {
                    return Err(Error::Unavailable(
                        "The replacement microphone graph is unavailable".into(),
                    ));
                }
                None => thread::sleep(Duration::from_millis(5)),
            }
        }
    }

    fn restore_graph(&mut self, stop: &AtomicBool, cleanup: &mut Vec<DirectCleanup>) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(4);
        self.release_for_handoff(
            deadline - Duration::from_secs(3),
            deadline - Duration::from_secs(2),
            stop,
        )?;
        *self = self.reopen_graph(deadline, stop, cleanup).map_err(|error| {
            Error::Unavailable(format!(
                "Could not restore the PipeWire microphone effects ({error}). Start microphone again when the audio input is available."
            ))
        })?;
        Ok(())
    }

    fn reopen_graph(
        &self,
        deadline: Instant,
        stop: &AtomicBool,
        cleanup: &mut Vec<DirectCleanup>,
    ) -> Result<Self> {
        const RETRY_INTERVAL: Duration = Duration::from_millis(150);
        loop {
            // Recheck the original target before each attempt. A failed identity
            // check or a missing component ends recovery without opening a lease.
            let error = match availability(&self.helper, &self.source, &self.config, deadline, stop)
            {
                Ok(Availability::Ready(readback)) => match Self::open(
                    &self.helper,
                    self.source.clone(),
                    Settings {
                        config: &self.config,
                        readback,
                    },
                    deadline,
                    stop,
                    cleanup,
                    self.journal.as_deref(),
                ) {
                    Err(error @ Error::Unavailable(_)) if cleanup.is_empty() => error,
                    result => return result,
                },
                Ok(Availability::Unsupported) => Error::Unavailable(
                    "The selected input has not regained a compatible PipeWire graph".into(),
                ),
                Ok(Availability::PolicyMissing) => {
                    return Err(Error::Unavailable(
                        "The WirePlumber microphone component is unavailable".into(),
                    ));
                }
                Err(Error::Timeout) => {
                    Error::Unavailable("Checking the PipeWire microphone graph timed out".into())
                }
                Err(error) => return Err(error),
            };
            if stop.load(Ordering::Acquire)
                || deadline.saturating_duration_since(Instant::now()) <= RETRY_INTERVAL
            {
                return Err(error);
            }
            thread::sleep(RETRY_INTERVAL);
        }
    }
    fn discard_provisional(&mut self, cleanup: &mut Vec<DirectCleanup>) {
        if self.release_provisional().is_err() {
            cleanup.push(self.cleanup());
        }
    }

    fn release_provisional(&mut self) -> Result<()> {
        let now = Instant::now();
        if self.lease.release(now + Duration::from_millis(350)).is_ok() {
            return Ok(());
        }
        self.lease.stop()?;
        let _ = self.read_cookie();
        self.verify_detached(now + Duration::from_millis(1100), &AtomicBool::new(false))
    }
}

fn verify_detached(command: Command, deadline: Instant, stop: &AtomicBool) -> Result<()> {
    // The client is reaped, but WirePlumber may still be removing its graph.
    if process::output(command, deadline, stop)? != b"Detached\n" {
        return Err(Error::Protocol("Unexpected microphone detach reply".into()));
    }
    Ok(())
}

const ACTIVITY_INTERVAL: Duration = Duration::from_millis(250);
const ACTIVITY_REPLY_TIMEOUT: Duration = Duration::from_millis(750);

enum ActivityQuery {
    Scheduled(Instant),
    Awaiting(Instant),
    Draining,
}

impl ActivityQuery {
    fn poll(
        &mut self,
        lease: &mut AudioHelper,
        now: Instant,
    ) -> Result<Option<MicrophoneActivity>> {
        match *self {
            Self::Scheduled(due) if now >= due => {
                lease.request_microphone_activity()?;
                *self = Self::Awaiting(now + ACTIVITY_REPLY_TIMEOUT);
            }
            Self::Awaiting(deadline) if now >= deadline => {
                *self = Self::Draining;
                return Ok(Some(MicrophoneActivity::TimedOut));
            }
            Self::Awaiting(_) => {
                if let Some(activity) = lease.read_microphone_activity()? {
                    *self = Self::Scheduled(now + ACTIVITY_INTERVAL);
                    return Ok(Some(activity));
                }
            }
            Self::Draining => {
                // The old reply belongs to an expired observation. Drain exactly
                // one reply before issuing a fresh query on the same connection.
                if lease.read_microphone_activity()?.is_some() {
                    *self = Self::Scheduled(now);
                }
            }
            Self::Scheduled(_) => (),
        }
        Ok(None)
    }
}

struct Change {
    source: Option<SourceTarget>,
    config: VoiceConfig,
    followed_profile: Option<VoiceProfile>,
}

pub(super) struct Job {
    stop: Arc<AtomicBool>,
    changes: SyncSender<Update<Change>>,
    status: Arc<Mutex<VoiceStatus>>,
    worker: Option<JoinHandle<Vec<DirectCleanup>>>,
    baseline: VoiceConfig,
    follow: FollowState<FollowVoice>,
}

impl Job {
    pub(super) fn start(
        helper: &Path,
        source: SourceTarget,
        config: &VoiceConfig,
        readback: Readback,
        deadline: Instant,
        pending_cleanup: &mut Vec<DirectCleanup>,
        journal: Option<&Path>,
    ) -> Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let (changes, requests) = mpsc::sync_channel::<Update<Change>>(1);
        let (ready, acknowledgement) = mpsc::sync_channel(0);
        let status = Arc::new(Mutex::new(VoiceStatus {
            input: source.source.clone(),
            output: source.source.clone(),
            phase: "Waiting for audio".into(),
            in_place: true,
            effects_bypassed: config.effects_bypassed(),
            applied_character: Some(config.applied_character()),
            ..Default::default()
        }));
        let (cancel, shared) = (stop.clone(), status.clone());
        let helper = helper.to_owned();
        let settings = config.clone();
        let journal = journal.map(Path::to_owned);
        let worker = thread::Builder::new()
            .name("microphone-effects".into())
            .spawn(move || {
                let mut cleanup = Vec::new();
                let mut route = match Route::open(
                    &helper, source, Settings { config: &settings, readback }, deadline, &cancel,
                    &mut cleanup, journal.as_deref(),
                ) {
                    Ok(route) => route,
                    Err(error) => {
                        let _ = ready.send(Err(error));
                        return cleanup;
                    }
                };
                if ready.send(Ok(())).is_err() {
                    route.discard_provisional(&mut cleanup);
                    return cleanup;
                }
                let mut graph_missing_since = None;
                let mut pending_detach: Option<(Route, String)> = None;
                let outcome = loop {
                    if cancel.load(Ordering::Acquire) {
                        break Ok(());
                    }
                    if route.unconfirmed {
                        break Err(Error::Unavailable(
                            "Microphone settings could not be verified. Processing stopped.".into(),
                        ));
                    }
                    if let Err(error) = route.lease.ensure_process_live() {
                        break Err(error);
                    }
                    // The status query shares the lease without delaying a saved
                    // update or Stop when PipeWire takes longer to reply.
                    let mut policy_replaced = false;
                    match route.activity.poll(&mut route.lease, Instant::now()) {
                        Ok(Some(activity)) => {
                            let phase = match activity {
                                MicrophoneActivity::Idle => "Waiting for audio",
                                MicrophoneActivity::Processing => "Processing",
                                MicrophoneActivity::GraphMissing
                                | MicrophoneActivity::PolicyReplaced
                                | MicrophoneActivity::TimedOut => MICROPHONE_ACTIVITY_UNKNOWN,
                            };
                            let level = route.meter.as_mut().and_then(MeterOwner::take_level);
                            if let Ok(mut status) = shared.lock() {
                                status.phase = phase.into();
                                if let (MicrophoneActivity::Processing, Some((frames, peak))) = (activity, level) {
                                    status.frames = frames;
                                    status.peak = peak;
                                    status.in_place_meter = true;
                                } else {
                                    status.clear_direct_level();
                                }
                            }
                            policy_replaced = activity == MicrophoneActivity::PolicyReplaced;
                            if matches!(
                                activity,
                                MicrophoneActivity::GraphMissing | MicrophoneActivity::TimedOut
                            ) {
                                graph_missing_since.get_or_insert_with(Instant::now);
                            } else {
                                graph_missing_since = None;
                            }
                        }
                        Ok(None) => (),
                        Err(error) => break Err(error),
                    }
                    // If a reply never arrives, the status query can stay in its
                    // draining state indefinitely. Retire the uncertain lease if no
                    // fresh observation confirms it during the recovery grace period.
                    if policy_replaced
                        || graph_missing_since
                            .is_some_and(|missing| missing.elapsed() >= Duration::from_millis(650))
                    {
                        if let Err(error) = route.restore_graph(&cancel, &mut cleanup) {
                            break if cancel.load(Ordering::Acquire) {
                                Ok(())
                            } else {
                                Err(error)
                            };
                        }
                        graph_missing_since = None;
                    }
                    match requests.recv_timeout(Duration::from_millis(20)) {
                        Ok(change) => {
                            let switching_input = change
                                .payload
                                .source
                                .as_ref()
                                .is_some_and(|input| input != &route.source);
                            let budget = if switching_input {
                                CHANGE_BUDGET + HANDOFF_VERIFICATION_BUDGET
                            } else {
                                CHANGE_BUDGET
                            };
                            let current_route = &mut route;
                            let mut replacement = None;
                            let candidate = &mut replacement;
                            let graph_missing_since = &mut graph_missing_since;
                            let shared = &shared;
                            change.execute_prepared(budget, |change, deadline| {
                                if switching_input && let Some((abandoned, warning)) = &pending_detach {
                                    abandoned.verify_detached(
                                        deadline.min(Instant::now() + Duration::from_millis(750)),
                                        &cancel,
                                    ).map_err(|error| Error::Unavailable(format!("{warning}. {error}")))?;
                                    if let Ok(mut status) = shared.lock()
                                        && status.error.as_ref() == Some(warning)
                                    {
                                        status.error = None;
                                    }
                                    pending_detach = None;
                                }
                                let phase = current_route.prepare_change(
                                    &change, candidate, shared, deadline, &cancel,
                                )?;
                                Ok(move || {
                                    let mut status = shared.lock().map_err(|_| {
                                        Error::Unavailable(
                                            "Microphone status is unavailable".into(),
                                        )
                                    })?;
                                    if let Some(phase) = phase {
                                        *current_route = candidate.take().expect("verified replacement");
                                        *graph_missing_since = None;
                                        status.phase = phase.into();
                                    }
                                    if let Some(meter) = &mut current_route.meter {
                                        meter.take_level();
                                    }
                                    status.clear_direct_level();
                                    status.input.clone_from(&current_route.source.source);
                                    status.output.clone_from(&current_route.source.source);
                                    status.effects_bypassed = change.config.effects_bypassed();
                                    status.applied_character = Some(change.config.applied_character());
                                    status.followed_profile = change.followed_profile;
                                    current_route.config = change.config;
                                    current_route.unconfirmed = false;
                                    Ok(())
                                })
                            });
                            let failure = route.handoff_failure.take();
                            if let Some(error) = &failure
                                && let Ok(mut status) = shared.lock()
                            {
                                status.phase = "Failed".into();
                                status.applied_character = None;
                                status.error = Some(error.clone());
                            }
                            // The caller already has the primary result. Keep ownership of any
                            // unpublished graph here until its separate cleanup deadline.
                            let unresolved = replacement.and_then(|mut route| {
                                let error = route.release_provisional().err()?;
                                Some((route, format!("Replacement microphone cleanup could not be verified. {error}")))
                            });
                            if let Some((abandoned, error)) = unresolved {
                                if failure.is_none() && let Ok(mut status) = shared.lock() {
                                    status.error = Some(error.clone());
                                }
                                pending_detach = Some((abandoned, error));
                            }
                            if let Some(error) = failure {
                                break Err(Error::Unavailable(error));
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => (),
                        Err(mpsc::RecvTimeoutError::Disconnected) => break Ok(()),
                    }
                };
                let recovery_cleanup_pending = !cleanup.is_empty();
                // Leave time for the helper to connect and confirm retirement before reaping it.
                let released = route.lease.release(
                    Instant::now() + super::MICROPHONE_RETIREMENT_WINDOW + Duration::from_millis(300),
                );
                if route.detach_unverified || released.is_err() {
                    let _ = route.lease.stop();
                    cleanup.push(route.cleanup());
                }
                let warning = pending_detach.and_then(|(abandoned, warning)| {
                    let check = abandoned.cleanup();
                    if check.verify(Instant::now() + Duration::from_millis(750)).is_ok() {
                        None
                    } else {
                        cleanup.push(check);
                        Some(warning)
                    }
                });
                if let Ok(mut status) = shared.lock() {
                    const CLEANUP_WARNING: &str = "Microphone cleanup could not be verified.";
                    let failure = outcome.and(released).err();
                    let cleanup_warning = warning.or_else(|| {
                        (recovery_cleanup_pending || (failure.is_none() && !cleanup.is_empty()))
                            .then(|| CLEANUP_WARNING.to_owned())
                    });
                    status.error = match (failure, cleanup_warning) {
                        (Some(error), Some(warning)) => Some(format!("{error}. {warning}")),
                        (Some(error), None) => Some(error.to_string()),
                        (None, warning) => warning,
                    };
                    status.clear_direct_level();
                    status.applied_character = None;
                    status.phase = if status.error.is_some() { "Failed" } else { "Stopped" }.into();
                }
                cleanup
            })?;
        let result = acknowledgement
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap_or(Err(Error::Timeout));
        drop(acknowledgement);
        if let Err(error) = result {
            stop.store(true, Ordering::Release);
            if let Ok(cleanup) = worker.join() {
                pending_cleanup.extend(cleanup);
            }
            return Err(error);
        }
        Ok(Self {
            stop,
            changes,
            status,
            worker: Some(worker),
            baseline: config.clone(),
            follow: FollowState::default(),
        })
    }

    pub(super) fn restart(&mut self, source: SourceTarget, config: &VoiceConfig) -> Result<()> {
        VoiceStream::new(config)?;
        self.follow = FollowState::default();
        let (command, pending) = audio_update::pair(Change {
            source: Some(source),
            config: config.clone(),
            followed_profile: None,
        });
        self.changes
            .try_send(command)
            .map_err(|_| Error::Unavailable("Microphone worker cannot accept a restart".into()))?;
        pending.wait(Duration::from_secs(1))?;
        self.baseline = config.clone();
        Ok(())
    }

    pub(super) fn baseline_config(&self) -> &VoiceConfig {
        &self.baseline
    }

    pub(super) fn follow_profile(&mut self, desired: Option<FollowVoice>, now: Instant) {
        let status = self.status();
        let needs_update = status.running()
            && status.followed_profile.as_ref() != desired.as_ref().map(|voice| &voice.profile);
        self.follow
            .reconcile(desired, now, needs_update, |desired| {
                let config = desired.map_or(&self.baseline, |voice| &voice.config);
                VoiceStream::new(config)?;
                let (command, pending) = audio_update::pair(Change {
                    source: None,
                    config: config.clone(),
                    followed_profile: desired.map(|voice| voice.profile.clone()),
                });
                self.changes.try_send(command).map_err(|_| {
                    Error::Unavailable(
                        "Microphone worker cannot accept a linked profile update".into(),
                    )
                })?;
                Ok(pending)
            });
    }

    pub(super) fn follow_error(&self) -> Option<&str> {
        self.follow.error()
    }

    pub(super) fn status(&self) -> VoiceStatus {
        self.status
            .lock()
            .map(|status| status.clone())
            .unwrap_or_else(|_| VoiceStatus {
                phase: "Failed".into(),
                error: Some("Microphone status is unavailable".into()),
                ..Default::default()
            })
    }

    pub(super) fn is_finished(&self) -> bool {
        self.worker
            .as_ref()
            .is_none_or(|worker| worker.is_finished())
    }

    pub(super) fn stop(mut self) -> (VoiceStatus, Vec<DirectCleanup>) {
        let cleanup = self.finish();
        (self.status(), cleanup)
    }

    fn finish(&mut self) -> Vec<DirectCleanup> {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            match worker.join() {
                Ok(cleanup) => return cleanup,
                Err(_) => {
                    if let Ok(mut status) = self.status.lock() {
                        status.phase = "Failed".into();
                        status.applied_character = None;
                        status.error = Some("Microphone worker terminated unexpectedly".into());
                    }
                }
            }
        }
        Vec::new()
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    fn microphone_handoff_fixture(fault: &str) -> (tempfile::TempDir, Job) {
        let scratch = tempfile::tempdir().unwrap();
        let helper = scratch.path().join("helper");
        fs::write(
            &helper,
            format!(
                r#"#!/usr/bin/env python3
import json, os, pathlib, select, sys, time

action, payload = sys.argv[1:]
fault = {fault:?}
root = pathlib.Path(__file__).parent
allow_second = root / 'allow-second'
if action == 'probe-mic':
    print({MIC_POLICY:?} + ' yes', flush=True)
    sys.exit(0)
if action == 'set-mic':
    if fault == 'unchanged-update':
        assert json.loads(payload)['report_update_status']
        rejected = root / 'update-rejected'
        if not rejected.exists():
            rejected.touch()
            print({unchanged:?} + 'fixture policy is unavailable', flush=True)
            sys.exit(0)
    if fault == 'unknown-update':
        sys.exit('fixture write could not be verified')
    print('Verified', flush=True)
    sys.exit(0)
if action == 'verify-mic-detached':
    source = json.loads(payload)['source']['source']
    if source == 'first-input' and fault == 'both-cleanups-stall':
        time.sleep(30)
    if source == 'first-input' and fault == 'old-graph-retained':
        sys.exit('fixture old graph still attached')
    if source == 'second-input' and fault in ('replacement-cleanup-stalls', 'both-cleanups-stall'):
        sys.exit('fixture replacement graph still attached')
    if source == 'second-input' and fault == 'unconfirmed-replacement' and not allow_second.exists():
        sys.exit('fixture replacement graph still attached')
    print('Detached', flush=True)
    sys.exit(0)
assert action in ('start-mic', 'start-mic-handoff')
source = json.loads(payload)['source']['source']
with (root / source).open('a') as starts:
    starts.write(str(os.getpid()) + '\n')
first = source == 'first-input'
if not first and fault == 'unconfirmed-replacement' and not allow_second.exists():
    sys.stdin.buffer.read()
    time.sleep(30)
sys.stdout.write('abc12345\n' + {ready:?})
sys.stdout.flush()
release = root / 'releasing-first'
while True:
    if fault == 'replacement-exits' and not first and release.exists():
        sys.exit('fixture replacement exited after readiness')
    readable, _, _ = select.select([sys.stdin], [], [], 0.01)
    if readable:
        query = sys.stdin.buffer.read(1)
        if query not in (b'?', b'!'):
            break
        if not first:
            with (root / 'replacement-queries').open('a') as queries:
                queries.write(query.decode() + '\n')
        graph_missing = (first and fault not in ('unconfirmed-replacement', 'unchanged-update', 'unknown-update')) or fault in ('replacement-graph-missing', 'replacement-cleanup-stalls')
        print('2' if graph_missing else '1', end='', flush=True)
if first:
    release.touch()
    if fault == 'old-helper-exits-nonzero':
        sys.exit('fixture helper timed out releasing the old graph')
    if fault not in ('unchanged-update', 'unknown-update'):
        time.sleep(30)
elif fault in ('replacement-cleanup-stalls', 'both-cleanups-stall'):
    time.sleep(30)
"#,
                ready = crate::playback::HELPER_READY,
                unchanged = crate::voice::MICROPHONE_UPDATE_UNCHANGED,
            ),
        )
        .unwrap();
        fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).unwrap();
        let job = Job::start(
            &helper,
            handoff_input("first-input", 42),
            &VoiceConfig::default(),
            Readback::Properties,
            Instant::now() + Duration::from_secs(3),
            &mut Vec::new(),
            None,
        )
        .unwrap();
        (scratch, job)
    }

    fn unready_microphone_fixture(recovery: bool, stall: bool) -> (tempfile::TempDir, PathBuf) {
        let scratch = tempfile::tempdir().unwrap();
        let helper = scratch.path().join("helper");
        fs::write(
            &helper,
            format!(
                r#"#!/usr/bin/env python3
import json, os, pathlib, sys, time

action, payload = sys.argv[1:]
root = pathlib.Path(__file__).parent
starts = root / 'starts'
request = json.loads(payload)
if action == 'probe-mic':
    print({MIC_POLICY:?} + ' yes', flush=True)
    sys.exit(0)
if action == 'verify-mic-detached':
    with (root / 'verified').open('a') as log:
        log.write(request['graph'] + '\n')
    assert request['source']['source'] == 'first-input'
    assert request['server_cookie'] == 0xabc12345
    assert request['graph'] in starts.read_text().splitlines()
    if not (root / 'released').exists():
        sys.exit('fixture graph still attached')
    print('Detached', flush=True)
    sys.exit(0)
assert action == 'start-mic'
first = not starts.exists()
with starts.open('a') as log:
    log.write(request['graph'] + '\n')
print('abc12345', flush=True)
if {recovery} and first:
    sys.stdout.write({ready:?})
    sys.stdout.flush()
    while sys.stdin.buffer.read(1) == b'?':
        print('2', end='', flush=True)
    sys.exit(0)
if {stall}:
    time.sleep(30)
sys.exit('fixture exited before readiness')
"#,
                recovery = u8::from(recovery),
                stall = u8::from(stall),
                ready = crate::playback::HELPER_READY,
            ),
        )
        .unwrap();
        fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).unwrap();
        (scratch, helper)
    }

    #[test]
    fn a_reaped_helper_without_a_record_does_not_hold_cleanup() {
        let scratch = tempfile::tempdir().unwrap();
        let missing_helper = scratch.path().join("no-verifier-needed");
        let cleanup = DirectCleanup {
            helper: missing_helper,
            source: handoff_input("first-input", 42),
            graph: Uuid::new_v4(),
            server_cookie: Some(0xabc12345),
            config: VoiceConfig::default(),
            receipt_required: false,
            journal: Some(scratch.path().to_owned()),
        };
        cleanup
            .verify(Instant::now() + Duration::from_secs(1))
            .unwrap();
    }

    #[test]
    fn initial_readiness_timeout_retains_an_unverified_microphone_graph() {
        let (scratch, helper) = unready_microphone_fixture(false, true);
        let mut cleanup = Vec::new();
        let result = Job::start(
            &helper,
            handoff_input("first-input", 42),
            &VoiceConfig::default(),
            Readback::Properties,
            Instant::now() + Duration::from_millis(750),
            &mut cleanup,
            None,
        );
        assert!(matches!(result, Err(Error::Timeout)));
        let [retained] = cleanup.as_slice() else {
            panic!("expected one retained startup graph");
        };
        assert_eq!(retained.server_cookie, Some(0xabc12345));
        let checked = fs::read_to_string(scratch.path().join("verified")).unwrap();
        assert_eq!(checked.trim(), retained.graph.to_string());
        fs::write(scratch.path().join("released"), "").unwrap();
        retained
            .verify(Instant::now() + Duration::from_secs(1))
            .unwrap();
    }

    #[test]
    fn a_failed_initial_helper_does_not_reserve_an_already_detached_graph() {
        let (scratch, helper) = unready_microphone_fixture(false, false);
        fs::write(scratch.path().join("released"), "").unwrap();
        let mut cleanup = Vec::new();
        let result = Job::start(
            &helper,
            handoff_input("first-input", 42),
            &VoiceConfig::default(),
            Readback::Properties,
            Instant::now() + Duration::from_secs(2),
            &mut cleanup,
            None,
        );
        assert!(result.is_err());
        assert!(cleanup.is_empty());
        let started = fs::read_to_string(scratch.path().join("starts")).unwrap();
        let checked = fs::read_to_string(scratch.path().join("verified")).unwrap();
        assert_eq!(started, checked);
    }

    #[test]
    fn recovery_does_not_retry_over_an_unconfirmed_microphone_graph() {
        let (scratch, helper) = unready_microphone_fixture(true, false);
        let mut cleanup = Vec::new();
        let job = Job::start(
            &helper,
            handoff_input("first-input", 42),
            &VoiceConfig::default(),
            Readback::Properties,
            Instant::now() + Duration::from_secs(3),
            &mut cleanup,
            None,
        )
        .unwrap();
        assert!(cleanup.is_empty());
        let deadline = Instant::now() + Duration::from_secs(6);
        while !job.is_finished() {
            assert!(Instant::now() < deadline, "recovery did not finish");
            thread::sleep(Duration::from_millis(10));
        }
        let (status, cleanup) = job.stop();
        assert_eq!(status.phase, "Failed");
        assert!(
            status
                .error
                .unwrap()
                .contains("cleanup could not be verified")
        );
        let [retained] = cleanup.as_slice() else {
            panic!("expected one retained recovery graph");
        };
        let started = fs::read_to_string(scratch.path().join("starts")).unwrap();
        assert_eq!(started.lines().count(), 2);
        assert_eq!(started.lines().nth(1).unwrap(), retained.graph.to_string());
        let checked = fs::read_to_string(scratch.path().join("verified")).unwrap();
        assert_eq!(checked.trim(), retained.graph.to_string());
    }

    fn handoff_input(name: &str, serial: u64) -> SourceTarget {
        SourceTarget {
            source: name.into(),
            node: name.into(),
            serial,
            monitor: false,
            layout: crate::capture::SourceLayout::Mono,
        }
    }

    fn handoff_config() -> VoiceConfig {
        VoiceConfig {
            character: crate::dsp::character::CharacterVoice::Robot,
            ..VoiceConfig::default()
        }
    }

    fn expect_activity(job: &Job, phase: &str) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while job.status().phase != phase {
            assert!(Instant::now() < deadline, "{:?}", job.status());
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn sole_handoff_helper(scratch: &tempfile::TempDir, source: &str) -> u32 {
        fs::read_to_string(scratch.path().join(source))
            .unwrap()
            .trim()
            .parse()
            .unwrap()
    }

    fn assert_reaped(pid: u32) {
        assert_eq!(
            process::exited(pid).unwrap_err().raw_os_error(),
            Some(libc::ECHILD)
        );
    }

    #[test]
    fn a_rejected_microphone_update_keeps_the_applied_settings_and_lease() {
        let (scratch, mut job) = microphone_handoff_fixture("unchanged-update");
        let input = handoff_input("first-input", 42);
        let config = handoff_config();
        let pid = sole_handoff_helper(&scratch, &input.source);
        expect_activity(&job, "Processing");
        let error = job.restart(input.clone(), &config).unwrap_err();
        assert!(error.to_string().contains("fixture policy is unavailable"));
        assert_eq!(
            job.baseline_config().character,
            VoiceConfig::default().character
        );
        assert_eq!(
            job.status().applied_character,
            Some(VoiceConfig::default().character)
        );
        assert_eq!(job.status().phase, "Processing");

        job.restart(input.clone(), &config).unwrap();
        assert_eq!(job.status().applied_character, Some(config.character));
        assert_eq!(job.status().input, input.source);
        assert_eq!(sole_handoff_helper(&scratch, &input.source), pid);
        let (status, cleanup) = job.stop();
        assert_eq!(status.phase, "Stopped");
        assert!(cleanup.is_empty());
    }

    #[test]
    fn an_unconfirmed_microphone_update_still_retires_the_lease() {
        let (scratch, mut job) = microphone_handoff_fixture("unknown-update");
        let input = handoff_input("first-input", 42);
        let pid = sole_handoff_helper(&scratch, &input.source);
        expect_activity(&job, "Processing");
        assert!(job.restart(input, &handoff_config()).is_err());
        expect_activity(&job, "Failed");
        assert!(job.status().applied_character.is_none());
        let (_, cleanup) = job.stop();
        assert!(cleanup.is_empty());
        assert_reaped(pid);
    }

    #[test]
    fn switching_microphones_keeps_the_ready_input_if_the_previous_helper_stalls() {
        let (scratch, mut job) = microphone_handoff_fixture("none");
        let first_pid = sole_handoff_helper(&scratch, "first-input");
        expect_activity(&job, MICROPHONE_ACTIVITY_UNKNOWN);
        let config = handoff_config();
        job.restart(handoff_input("second-input", 43), &config)
            .unwrap();
        assert_reaped(first_pid);
        expect_activity(&job, "Processing");
        let status = job.status();
        assert_eq!(status.input, "second-input");
        assert_eq!(status.output, "second-input");
        assert_eq!(job.baseline_config().character, config.character);
        let deadline = Instant::now() + Duration::from_secs(3);
        while fs::read_to_string(scratch.path().join("replacement-queries"))
            .unwrap_or_default()
            .lines()
            .count()
            < 2
        {
            assert!(Instant::now() < deadline, "{:?}", job.status());
            thread::sleep(Duration::from_millis(10));
        }
        let second_pid = sole_handoff_helper(&scratch, "second-input");
        assert_eq!(job.stop().0.phase, "Stopped");
        assert_reaped(second_pid);
    }

    #[test]
    fn a_replacement_exiting_during_release_cannot_change_the_selected_input() {
        assert_handoff_fails(
            "replacement-exits",
            "fixture replacement exited after readiness",
        );
    }

    #[test]
    fn a_replacement_without_a_working_graph_cannot_change_the_selected_input() {
        assert_handoff_fails(
            "replacement-graph-missing",
            "replacement microphone graph is unavailable",
        );
    }

    #[test]
    fn a_handoff_requires_confirmation_that_the_previous_graph_is_detached() {
        assert_handoff_fails("old-graph-retained", "fixture old graph still attached");
    }

    #[test]
    fn a_reaped_nonzero_helper_can_still_detach_and_finish_the_switch() {
        let (scratch, mut job) = microphone_handoff_fixture("old-helper-exits-nonzero");
        let first = sole_handoff_helper(&scratch, "first-input");
        job.restart(handoff_input("second-input", 43), &handoff_config())
            .unwrap();
        assert_reaped(first);
        assert_eq!(job.status().input, "second-input");
        assert_eq!(job.stop().0.phase, "Stopped");
    }

    #[test]
    fn a_settings_update_cannot_erase_an_unconfirmed_replacement() {
        let (scratch, mut job) = microphone_handoff_fixture("unconfirmed-replacement");
        let config = handoff_config();
        assert!(
            job.restart(handoff_input("second-input", 43), &config)
                .is_err()
        );
        let deadline = Instant::now() + Duration::from_secs(2);
        let warning = loop {
            if let Some(warning) = job.status().error {
                break warning;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(10));
        };
        assert!(warning.contains("Replacement microphone cleanup could not be verified"));
        job.restart(handoff_input("first-input", 42), &config)
            .unwrap();
        assert_eq!(job.status().error.as_deref(), Some(warning.as_str()));
        assert!(
            job.restart(handoff_input("second-input", 43), &config)
                .is_err()
        );
        assert_eq!(
            fs::read_to_string(scratch.path().join("second-input"))
                .unwrap()
                .lines()
                .count(),
            1
        );
        fs::write(scratch.path().join("allow-second"), "").unwrap();
        job.restart(handoff_input("second-input", 43), &config)
            .unwrap();
        assert!(job.status().error.is_none());
        assert_eq!(job.status().input, "second-input");
        assert_eq!(job.stop().0.phase, "Stopped");
    }

    #[test]
    fn a_failed_handoff_reports_replacement_cleanup_alongside_the_graph_error() {
        for (fault, reason) in [
            (
                "replacement-cleanup-stalls",
                "replacement microphone graph is unavailable",
            ),
            (
                "both-cleanups-stall",
                "Timed out verifying that the previous microphone effects detached",
            ),
        ] {
            let (scratch, mut job) = microphone_handoff_fixture(fault);
            let error = job
                .restart(handoff_input("second-input", 43), &handoff_config())
                .unwrap_err();
            assert!(error.to_string().contains(reason), "{error}");
            assert!(!job.status().running(), "{:?}", job.status());
            let (stopped, cleanup) = job.stop();
            let terminal = stopped.error.unwrap();
            assert!(terminal.contains(reason), "{terminal}");
            assert!(
                terminal.contains("Replacement microphone cleanup could not be verified"),
                "{terminal}"
            );
            let sources: Vec<_> = cleanup
                .iter()
                .map(|graph| graph.source.source.as_str())
                .collect();
            if fault == "both-cleanups-stall" {
                assert_eq!(sources, ["first-input", "second-input"]);
                assert_ne!(cleanup[0].graph, cleanup[1].graph);
            } else {
                assert_eq!(sources, ["second-input"]);
            }
            assert_reaped(sole_handoff_helper(&scratch, "second-input"));
        }
    }

    fn assert_handoff_fails(fault: &str, message: &str) {
        let (scratch, mut job) = microphone_handoff_fixture(fault);
        let first_pid = sole_handoff_helper(&scratch, "first-input");
        let error = job
            .restart(handoff_input("second-input", 43), &handoff_config())
            .unwrap_err();
        assert!(error.to_string().contains(message), "{error}");
        let status = job.status();
        assert_eq!(status.input, "first-input");
        assert_eq!(status.output, "first-input");
        assert_eq!(
            job.baseline_config().character,
            VoiceConfig::default().character
        );
        assert_reaped(first_pid);
        expect_activity(&job, "Failed");
        let (stopped, cleanup) = job.stop();
        assert_eq!(stopped.phase, "Failed");
        assert_eq!(stopped.error.as_deref(), Some(error.to_string().as_str()));
        if fault == "old-graph-retained" {
            assert_eq!(cleanup.len(), 1);
            assert_eq!(cleanup[0].source.source, "first-input");
        } else {
            assert!(cleanup.is_empty());
        }
        assert_reaped(sole_handoff_helper(&scratch, "second-input"));
    }

    #[test]
    fn a_stalled_microphone_helper_is_replaced_on_the_same_input() {
        let scratch = tempfile::tempdir().unwrap();
        let helper = scratch.path().join("helper");
        fs::write(
            &helper,
            format!(
                r#"#!/bin/sh
case "$1" in
    probe-mic)
        state=${{0%/*}}
        if [ ! -e "$state/first-probe" ]; then
            : > "$state/first-probe"
            exec sleep 20
        fi
        printf '%s\n' '{MIC_POLICY} yes'
        ;;
    start-mic)
        state=${{0%/*}}
        printf '%s\n' 'abc12345'
        if [ ! -e "$state/first" ]; then
            printf '%s' "$2" > "$state/first"
            printf '%s' '{ready}'
            dd bs=1 count=1 of=/dev/null 2>/dev/null
            exec sleep 20
        fi
        printf '%s' "$2" > "$state/second"
        printf '%s' '{ready}'
        while [ "$(dd bs=1 count=1 2>/dev/null)" = '?' ]; do printf '1'; done
        ;;
    verify-mic-detached) printf 'Detached\n';;
    *) exit 1 ;;
esac
"#,
                ready = crate::playback::HELPER_READY,
            ),
        )
        .unwrap();
        fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).unwrap();
        let input = SourceTarget {
            source: "fixture-microphone".into(),
            node: "fixture-microphone".into(),
            serial: 42,
            monitor: false,
            layout: crate::capture::SourceLayout::Mono,
        };
        let job = Job::start(
            &helper,
            input.clone(),
            &VoiceConfig::default(),
            Readback::Properties,
            Instant::now() + Duration::from_secs(3),
            &mut Vec::new(),
            None,
        )
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            let status = job.status();
            assert_ne!(status.phase, "Failed", "{:?}", status.error);
            if status.phase == "Processing" {
                assert_eq!(status.input, input.source);
                assert_eq!(status.output, input.source);
                break;
            }
            assert!(
                Instant::now() < deadline,
                "The stalled helper was not replaced"
            );
            thread::sleep(Duration::from_millis(10));
        }
        let first: serde_json::Value =
            serde_json::from_slice(&fs::read(scratch.path().join("first")).unwrap()).unwrap();
        let second: serde_json::Value =
            serde_json::from_slice(&fs::read(scratch.path().join("second")).unwrap()).unwrap();
        assert_eq!(first["source"], serde_json::to_value(input).unwrap());
        assert_eq!(first["source"], second["source"]);
        assert_eq!(first["config"], second["config"]);
        assert_ne!(first["graph"], second["graph"]);
        assert_eq!(job.stop().0.phase, "Stopped");
    }

    #[test]
    fn confirmed_policy_replacement_retires_the_old_lease_after_one_query() {
        let scratch = tempfile::tempdir().unwrap();
        let helper = scratch.path().join("helper");
        fs::write(
            &helper,
            format!(
                r#"#!/bin/sh
state=${{0%/*}}
case "$1" in
    probe-mic) printf '%s\n' '{MIC_POLICY} yes';;
    start-mic)
        printf '%s\n' 'abc12345'
        if [ ! -e "$state/first" ]; then
            printf '%s' "$2" > "$state/first"
            printf '%s' '{ready}'
            while [ "$(dd bs=1 count=1 2>/dev/null)" = '?' ]; do
                printf 'query\n' >> "$state/old-queries"
                printf '3'
            done
        else
            printf '%s' "$2" > "$state/second"
            printf '%s' '{ready}'
            while [ "$(dd bs=1 count=1 2>/dev/null)" = '?' ]; do printf '1'; done
        fi
        ;;
    verify-mic-detached) printf 'Detached\n';;
    *) exit 1;;
esac
"#,
                ready = crate::playback::HELPER_READY,
            ),
        )
        .unwrap();
        fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).unwrap();
        let input = handoff_input("fixture-microphone", 42);
        let job = Job::start(
            &helper,
            input.clone(),
            &handoff_config(),
            Readback::Properties,
            Instant::now() + Duration::from_secs(3),
            &mut Vec::new(),
            None,
        )
        .unwrap();

        expect_activity(&job, "Processing");
        assert_eq!(job.status().input, input.source);
        assert_eq!(job.status().output, input.source);
        let old_queries = fs::read_to_string(scratch.path().join("old-queries")).unwrap();
        assert_eq!(old_queries.lines().count(), 1);
        let first: serde_json::Value =
            serde_json::from_slice(&fs::read(scratch.path().join("first")).unwrap()).unwrap();
        let second: serde_json::Value =
            serde_json::from_slice(&fs::read(scratch.path().join("second")).unwrap()).unwrap();
        assert_eq!(first["source"], serde_json::to_value(input).unwrap());
        assert_eq!(first["source"], second["source"]);
        assert_eq!(first["config"], second["config"]);
        assert_ne!(first["graph"], second["graph"]);
        let (status, cleanup) = job.stop();
        assert_eq!(status.phase, "Stopped");
        assert!(cleanup.is_empty());
    }

    #[test]
    fn expired_activity_reply_is_drained_before_asking_again() {
        let scratch = tempfile::tempdir().unwrap();
        let release_reply = scratch.path().join("release-reply");
        let mut command = Command::new("sh");
        command.args([
            "-c",
            r#"
                printf '%s' "$1"
                [ "$(dd bs=1 count=1 2>/dev/null)" = '?' ] || exit 1
                while [ ! -e "$2" ]; do sleep .01; done
                printf '1'
                [ "$(dd bs=1 count=1 2>/dev/null)" = '?' ] || exit 1
                printf '2'
                cat >/dev/null
            "#,
            "activity-helper",
            crate::playback::HELPER_READY,
        ]);
        command.arg(&release_reply);
        let now = Instant::now();
        let deadline = now + Duration::from_secs(3);
        let stop = AtomicBool::new(false);
        let mut lease = AudioHelper::spawn(command, deadline, &stop).unwrap();
        while !lease.is_ready().unwrap() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        let mut query = ActivityQuery::Scheduled(now);
        assert_eq!(query.poll(&mut lease, now).unwrap(), None);
        let expired = now + ACTIVITY_REPLY_TIMEOUT;
        assert_eq!(
            query.poll(&mut lease, expired).unwrap(),
            Some(MicrophoneActivity::TimedOut)
        );
        assert_eq!(query.poll(&mut lease, expired).unwrap(), None);
        std::fs::write(&release_reply, b"").unwrap();
        loop {
            assert_eq!(query.poll(&mut lease, expired).unwrap(), None);
            if matches!(query, ActivityQuery::Scheduled(_)) {
                break;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        loop {
            if let Some(phase) = query.poll(&mut lease, expired).unwrap() {
                assert_eq!(phase, MicrophoneActivity::GraphMissing);
                break;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        lease.release(deadline).unwrap();
    }
}
