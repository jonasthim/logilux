//! Service worker for effects on the selected PipeWire microphone.
use super::{FollowVoice, MIC_POLICY, VIRTUAL_INPUT_REQUIRED, VoiceProfile, VoiceStatus};
use crate::{
    audio_update::{self, FollowState, Update},
    capture::SourceTarget,
    dsp::{VoiceConfig, VoiceStream},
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

struct Route {
    helper: PathBuf,
    source: SourceTarget,
    graph: Uuid,
    lease: AudioHelper,
    unconfirmed: bool,
    activity_pending: bool,
}

fn request(
    helper: &Path,
    action: &str,
    source: &SourceTarget,
    graph: Uuid,
    config: &VoiceConfig,
) -> Command {
    let mut command = Command::new(helper);
    command
        .arg(action)
        .arg(json!({ "source": source, "graph": graph, "config": config }).to_string());
    command
}

#[derive(PartialEq, Eq)]
pub(super) enum Availability {
    Ready,
    Unsupported,
    PolicyMissing,
}

pub(super) fn availability(
    helper: &Path,
    source: &SourceTarget,
    config: &VoiceConfig,
    deadline: Instant,
    stop: &AtomicBool,
) -> Result<Availability> {
    let reply = process::output(
        request(helper, "probe-mic", source, Uuid::new_v4(), config),
        deadline.min(Instant::now() + Duration::from_secs(1)),
        stop,
    )?;
    match reply.strip_prefix(MIC_POLICY.as_bytes()) {
        Some(b" yes\n") => Ok(Availability::Ready),
        Some(b" no\n") => Ok(Availability::Unsupported),
        Some(b" no-policy\n") => Ok(Availability::PolicyMissing),
        _ => Err(Error::Protocol("Unexpected microphone policy reply".into())),
    }
}

impl Route {
    fn open(
        helper: &Path,
        source: SourceTarget,
        config: &VoiceConfig,
        deadline: Instant,
        stop: &AtomicBool,
    ) -> Result<Self> {
        let graph = Uuid::new_v4();
        let mut lease = AudioHelper::spawn(
            request(helper, "start-mic", &source, graph, config),
            deadline,
            stop,
        )?;
        while !lease.is_ready()? {
            if stop.load(Ordering::Acquire) {
                return Err(Error::Unavailable("Microphone setup cancelled".into()));
            }
            if Instant::now() >= deadline {
                return Err(Error::Timeout);
            }
            thread::sleep(Duration::from_millis(5));
        }
        Ok(Self {
            helper: helper.to_owned(),
            source,
            graph,
            lease,
            unconfirmed: false,
            activity_pending: false,
        })
    }

    fn configure(
        &mut self,
        input: Option<SourceTarget>,
        config: &VoiceConfig,
        deadline: Instant,
        stop: &AtomicBool,
    ) -> Result<()> {
        if let Some(input) = input
            && input != self.source
        {
            if availability(&self.helper, &input, config, deadline, stop)? != Availability::Ready {
                return Err(Error::Unavailable(VIRTUAL_INPUT_REQUIRED.into()));
            }
            let replacement = Self::open(
                &self.helper,
                input,
                config,
                deadline - Duration::from_millis(300),
                stop,
            )?;
            self.lease.release(deadline)?;
            *self = replacement;
            return Ok(());
        }
        self.lease.ensure_process_live()?;
        // A killed helper can have written new controls before the reply.
        // Retire the graph if that update cannot be confirmed.
        self.unconfirmed = true;
        let reply = process::output(
            request(&self.helper, "set-mic", &self.source, self.graph, config),
            deadline,
            stop,
        )?;
        if reply != b"Verified\n" {
            return Err(Error::Protocol("Unexpected microphone readback".into()));
        }
        self.lease.ensure_process_live()?;
        self.unconfirmed = false;
        Ok(())
    }
}

const ACTIVITY_INTERVAL: Duration = Duration::from_millis(250);

struct Change {
    source: Option<SourceTarget>,
    config: VoiceConfig,
    followed_profile: Option<VoiceProfile>,
}

pub(super) struct Job {
    stop: Arc<AtomicBool>,
    changes: SyncSender<Update<Change>>,
    status: Arc<Mutex<VoiceStatus>>,
    worker: Option<JoinHandle<()>>,
    baseline: VoiceConfig,
    follow: FollowState<FollowVoice>,
}

impl Job {
    pub(super) fn start(
        helper: &Path,
        source: SourceTarget,
        config: &VoiceConfig,
        deadline: Instant,
    ) -> Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let (changes, requests) = mpsc::sync_channel::<Update<Change>>(1);
        let (ready, acknowledgement) = mpsc::sync_channel(0);
        let status = Arc::new(Mutex::new(VoiceStatus {
            input: source.source.clone(),
            output: source.source.clone(),
            phase: "Waiting for audio".into(),
            in_place: true,
            effects_bypassed: config.bypass,
            ..Default::default()
        }));
        let (cancel, shared) = (stop.clone(), status.clone());
        let helper = helper.to_owned();
        let settings = config.clone();
        let worker = thread::Builder::new()
            .name("microphone-effects".into())
            .spawn(move || {
                let mut route = match Route::open(&helper, source, &settings, deadline, &cancel) {
                    Ok(route) => route,
                    Err(error) => {
                        let _ = ready.send(Err(error));
                        return;
                    }
                };
                if ready.send(Ok(())).is_err() {
                    let _ = route.lease.release(Instant::now() + Duration::from_secs(1));
                    return;
                }
                let mut next_activity = Instant::now() + ACTIVITY_INTERVAL;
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
                    if route.activity_pending || Instant::now() >= next_activity {
                        match route.lease.microphone_activity(&mut route.activity_pending) {
                            Ok(Some(active)) => {
                                if let Ok(mut status) = shared.lock() {
                                    status.phase = if active {
                                        "Processing"
                                    } else {
                                        "Waiting for audio"
                                    }
                                    .into();
                                }
                                next_activity = Instant::now() + ACTIVITY_INTERVAL;
                            }
                            Ok(None) => (),
                            Err(error) => break Err(error),
                        }
                    }
                    match requests.recv_timeout(Duration::from_millis(20)) {
                        Ok(change) => {
                            change.execute_bounded(Duration::from_secs(4), |change, deadline| {
                                let source_changed = change
                                    .source
                                    .as_ref()
                                    .is_some_and(|source| source != &route.source);
                                route.configure(
                                    change.source,
                                    &change.config,
                                    deadline,
                                    &cancel,
                                )?;
                                let mut status = shared.lock().map_err(|_| {
                                    Error::Unavailable("Microphone status is unavailable".into())
                                })?;
                                if source_changed {
                                    status.phase = "Waiting for audio".into();
                                }
                                status.input.clone_from(&route.source.source);
                                status.output.clone_from(&route.source.source);
                                status.effects_bypassed = change.config.bypass;
                                status.followed_profile = change.followed_profile;
                                Ok(())
                            })
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => (),
                        Err(mpsc::RecvTimeoutError::Disconnected) => break Ok(()),
                    }
                };
                let released = route.lease.release(Instant::now() + Duration::from_secs(1));
                if let Ok(mut status) = shared.lock() {
                    match outcome.and(released) {
                        Ok(()) => status.phase = "Stopped".into(),
                        Err(error) => {
                            status.phase = "Failed".into();
                            status.error = Some(error.to_string());
                        }
                    }
                }
            })?;
        let result = acknowledgement
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap_or(Err(Error::Timeout));
        drop(acknowledgement);
        if let Err(error) = result {
            stop.store(true, Ordering::Release);
            let _ = worker.join();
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

    pub(super) fn stop(mut self) -> VoiceStatus {
        self.finish();
        self.status()
    }

    fn finish(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take()
            && worker.join().is_err()
            && let Ok(mut status) = self.status.lock()
        {
            status.phase = "Failed".into();
            status.error = Some("Microphone worker terminated unexpectedly".into());
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.finish();
    }
}
