//! Service-owned lifetime of a verified in-place PipeWire playback graph.
use super::{
    EQ_POLICY, PlaybackConfig, SurroundActivity, process,
    server::{Control, Pactl},
    target::OutputTarget,
};
use crate::{
    error::{Error, Result},
    model::PlaybackLayout,
};
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use uuid::Uuid;

pub(super) struct InPlaceRoute {
    endpoint: OutputTarget,
    instance: Uuid,
    helper: PathBuf,
    child: process::AudioHelper,
    surround: Option<DirectSurround>,
    pending_stereo: Option<StereoCleanup>,
}

struct DirectSurround {
    spec: String,
    next_observation: Instant,
}

const SURROUND_OBSERVATION_INTERVAL: Duration = Duration::from_millis(750);

pub(crate) struct StereoCleanup {
    endpoint: OutputTarget,
    instance: Uuid,
    helper: PathBuf,
}

impl StereoCleanup {
    pub(crate) fn verify(&self, deadline: Instant, cancel: &AtomicBool) -> Result<()> {
        let reply = process::output(
            command(
                &self.helper,
                "verify-eq-detached",
                &self.endpoint,
                self.instance,
                [0.; 10],
            ),
            deadline,
            cancel,
        )?;
        if reply != b"Detached\n" {
            return Err(Error::Protocol(
                "Unexpected stereo EQ detachment reply".into(),
            ));
        }
        Ok(())
    }
}

pub(super) enum Startup {
    Active(Box<InPlaceRoute>),
    Unavailable,
    PolicyMissing,
}

fn command(
    helper: &Path,
    action: &str,
    target: &OutputTarget,
    instance: Uuid,
    gains: [f32; 10],
) -> Command {
    let mut command = Command::new(helper);
    command.arg(action).arg(
        json!({ "sink": target.name, "serial": target.serial, "graph": instance, "gains": gains })
            .to_string(),
    );
    command
}

fn surround_command(helper: &Path, action: &str, spec: &str) -> Command {
    let mut command = Command::new(helper);
    command.arg(action).arg(spec);
    command
}

impl InPlaceRoute {
    pub(super) fn try_start(
        helper: &Path,
        endpoint: OutputTarget,
        config: PlaybackConfig,
        deadline: Instant,
        cancel: &AtomicBool,
        pending: &mut Option<StereoCleanup>,
    ) -> Result<Startup> {
        if config.layout != PlaybackLayout::Stereo {
            return Self::try_start_surround(helper, endpoint, config, deadline, cancel).map(
                |route| {
                    route.map_or(Startup::Unavailable, |route| {
                        Startup::Active(Box::new(route))
                    })
                },
            );
        }
        let instance = Uuid::new_v4();
        let reply = process::output(
            command(helper, "probe-eq", &endpoint, instance, config.gains),
            deadline.min(Instant::now() + Duration::from_secs(1)),
            cancel,
        )?;
        match reply.strip_prefix(EQ_POLICY.as_bytes()) {
            Some(b" no\n") => return Ok(Startup::Unavailable),
            Some(b" no-policy\n") => return Ok(Startup::PolicyMissing),
            Some(b" yes\n") => {}
            _ => {
                return Err(Error::Protocol(
                    "Unexpected in-place EQ policy reply".into(),
                ));
            }
        }
        *pending = Some(StereoCleanup {
            endpoint: endpoint.clone(),
            instance,
            helper: helper.to_owned(),
        });
        let mut child = process::AudioHelper::spawn(
            command(helper, "start-eq", &endpoint, instance, config.gains),
            deadline,
            cancel,
        )?;
        child.wait_ready(deadline, cancel)?;
        *pending = None;
        Ok(Startup::Active(Box::new(Self {
            endpoint,
            instance,
            helper: helper.to_owned(),
            child,
            surround: None,
            pending_stereo: None,
        })))
    }

    fn try_start_surround(
        helper: &Path,
        endpoint: OutputTarget,
        config: PlaybackConfig,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<Option<Self>> {
        let now = Instant::now();
        let fallback_start = deadline - Duration::from_secs(2);
        if fallback_start < now + Duration::from_millis(1600) {
            return Ok(None);
        }
        let instance = Uuid::new_v4();
        let spec = json!({
            "sink": endpoint.name,
            "serial": endpoint.serial,
            "graph": instance,
            "request": Uuid::new_v4(),
            "layout": config.layout,
            "gains": config.gains,
        })
        .to_string();
        let setup_end = now + Duration::from_millis(500);
        match process::output(
            surround_command(helper, "status-surround", &spec),
            setup_end,
            cancel,
        ) {
            Ok(reply) if reply == b"unavailable\n" => return Ok(None),
            Ok(reply) if reply == b"inactive\n" => {}
            Err(Error::Timeout) => return Ok(None),
            Err(error) => return Err(error),
            _ => return Err(Error::Protocol("Unexpected direct surround status".into())),
        }
        let mut child = match process::AudioHelper::spawn(
            surround_command(helper, "start-surround", &spec),
            setup_end,
            cancel,
        ) {
            Err(Error::Timeout) => return Ok(None),
            result => result?,
        };

        // A late helper may already own a lease. Skip attachment, then use
        // the same verified release as an unattached helper before fallback.
        let attach_budget = match child.wait_ready(setup_end, cancel) {
            Ok(()) => Duration::from_millis(350),
            Err(Error::Timeout) => Duration::ZERO,
            Err(error) => return Err(error),
        };
        let attach_end = Instant::now() + attach_budget;
        while Instant::now() < attach_end {
            child.ensure_live()?;
            match process::output(
                surround_command(helper, "status-surround", &spec),
                attach_end,
                cancel,
            ) {
                Ok(reply) if reply == b"attached\n" => {
                    child.ensure_live()?;
                    return Ok(Some(Self {
                        endpoint,
                        instance,
                        helper: helper.to_owned(),
                        child,
                        surround: Some(DirectSurround {
                            spec,
                            next_observation: Instant::now() + SURROUND_OBSERVATION_INTERVAL,
                        }),
                        pending_stereo: None,
                    }));
                }
                Ok(reply) if matches!(reply.as_slice(), b"ready\n" | b"inactive\n") => {
                    // This connection can see the policy before its receipt.
                    // Only an attached receipt is enough to start direct playback.
                    thread::sleep(
                        Duration::from_millis(50)
                            .min(attach_end.saturating_duration_since(Instant::now())),
                    );
                }
                Err(Error::Timeout) => break,
                Err(error) => return Err(error),
                _ => return Err(Error::Protocol("Unexpected direct surround status".into())),
            }
        }
        child.release(fallback_start.min(Instant::now() + Duration::from_millis(750)))?;
        Ok(None)
    }

    pub(super) fn endpoint(&self) -> &OutputTarget {
        &self.endpoint
    }

    pub(super) fn update(
        &mut self,
        gains: [f32; 10],
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<bool> {
        self.child.ensure_live()?;
        if let Some(surround) = &self.surround {
            let status = process::output(
                surround_command(&self.helper, "status-surround", &surround.spec),
                deadline.min(Instant::now() + Duration::from_millis(100)),
                cancel,
            )?;
            return match status.as_slice() {
                b"attached\n" => {
                    self.child.update_surround(gains, deadline, cancel)?;
                    Ok(true)
                }
                b"ready\n" => Ok(false),
                _ => Err(Error::Unavailable(
                    "Direct surround policy disconnected".into(),
                )),
            };
        }
        let reply = process::output(
            command(&self.helper, "set-eq", &self.endpoint, self.instance, gains),
            deadline,
            cancel,
        )?;
        if reply != b"Verified\n" {
            return Err(Error::Protocol("Unexpected in-place EQ readback".into()));
        }
        self.child.ensure_live()?;
        Ok(true)
    }

    pub(super) fn tick(&mut self, cancel: &AtomicBool) -> Result<Option<SurroundActivity>> {
        self.child.ensure_live()?;
        let now = Instant::now();
        if let Some(surround) = &mut self.surround
            && now >= surround.next_observation
        {
            surround.next_observation = now + SURROUND_OBSERVATION_INTERVAL;
            let reply = process::output(
                surround_command(&self.helper, "status-surround", &surround.spec),
                now + Duration::from_millis(150),
                cancel,
            );
            // A missing receipt is distinct from a policy that has confirmed
            // it is ready but has no compatible stream attached.
            let activity = match reply {
                Ok(reply) => match reply.as_slice() {
                    b"attached\n" => SurroundActivity::Attached,
                    b"ready\n" => SurroundActivity::WaitingForStream,
                    b"inactive\n" | b"unavailable\n" => SurroundActivity::Checking,
                    _ => return Err(Error::Protocol("Unexpected direct surround status".into())),
                },
                Err(Error::Timeout | Error::Unavailable(_)) => SurroundActivity::Checking,
                Err(error) => return Err(error),
            };
            return Ok(Some(activity));
        }
        thread::sleep(Duration::from_millis(10));
        Ok(None)
    }

    pub(super) fn initial_surround_activity(&self) -> Option<SurroundActivity> {
        self.surround.as_ref().map(|_| SurroundActivity::Attached)
    }

    pub(super) fn stereo_helper_ended(&mut self, deadline: Instant, cancel: &AtomicBool) -> bool {
        if self.surround.is_some() {
            return false;
        }
        loop {
            match self.child.ensure_process_live() {
                Err(Error::Unavailable(_)) => return true,
                Err(_) => return false,
                Ok(()) => {}
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() || cancel.load(Ordering::Acquire) {
                return false;
            }
            thread::sleep(remaining.min(Duration::from_millis(10)));
        }
    }

    pub(super) fn restore_stereo(&mut self, gains: [f32; 10], cancel: &AtomicBool) -> Result<()> {
        const RETRY_INTERVAL: Duration = Duration::from_millis(100);
        let deadline = Instant::now() + Duration::from_secs(4);
        self.pending_stereo = self.stereo_cleanup();
        self.child.stop()?;
        loop {
            let now = Instant::now();
            let inventory = Pactl.call(
                &["--format=json", "list", "sinks"],
                deadline.min(now + Duration::from_millis(500)),
                cancel,
            )?;
            // Names can be reused after a reconnect. Only restore the observed sink.
            self.endpoint.require_current(&inventory)?;
            if let Some(cleanup) = &self.pending_stereo {
                match cleanup.verify(deadline.min(now + Duration::from_millis(800)), cancel) {
                    Ok(()) => self.pending_stereo = None,
                    Err(_)
                        if !cancel.load(Ordering::Acquire)
                            && deadline.saturating_duration_since(Instant::now())
                                > RETRY_INTERVAL =>
                    {
                        thread::sleep(RETRY_INTERVAL);
                        continue;
                    }
                    Err(error) => return Err(error),
                }
            }
            let error = match Self::try_start(
                &self.helper,
                self.endpoint.clone(),
                PlaybackConfig {
                    gains,
                    layout: PlaybackLayout::Stereo,
                },
                deadline.min(now + Duration::from_millis(1500)),
                cancel,
                &mut self.pending_stereo,
            ) {
                Ok(Startup::Active(replacement)) => {
                    *self = *replacement;
                    return Ok(());
                }
                Ok(Startup::PolicyMissing) => {
                    Error::Unavailable("The WirePlumber playback component is unavailable".into())
                }
                Ok(Startup::Unavailable) => {
                    return Err(Error::Unavailable(
                        "The original playback output no longer supports direct EQ".into(),
                    ));
                }
                Err(error @ (Error::Timeout | Error::Unavailable(_))) => error,
                Err(error) => return Err(error),
            };
            if cancel.load(Ordering::Acquire)
                || deadline.saturating_duration_since(Instant::now()) <= RETRY_INTERVAL
            {
                return Err(error);
            }
            thread::sleep(RETRY_INTERVAL);
        }
    }

    pub(super) fn stereo_cleanup(&self) -> Option<StereoCleanup> {
        self.surround.is_none().then(|| StereoCleanup {
            endpoint: self.endpoint.clone(),
            instance: self.instance,
            helper: self.helper.clone(),
        })
    }

    pub(super) fn take_stereo_cleanup(&mut self) -> Option<StereoCleanup> {
        self.pending_stereo.take()
    }

    pub(super) fn close(&mut self, deadline: Instant) -> Result<()> {
        let release = self.child.release(deadline);
        if release.is_err() && self.pending_stereo.is_none() {
            self.pending_stereo = self.stereo_cleanup();
        }
        if let Some(cleanup) = &self.pending_stereo {
            cleanup.verify(deadline, &AtomicBool::new(false))?;
            self.pending_stereo = None;
            Ok(())
        } else {
            release
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_layout::ChannelLayout;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[test]
    fn a_surround_receipt_can_be_temporarily_inactive_after_helper_readiness() {
        for attachment_arrives in [true, false] {
            let directory = tempfile::tempdir().unwrap();
            let helper = directory.path().join("helper");
            fs::write(
                &helper,
                format!(
                    r#"#!/bin/sh
root=${{0%/*}}
case "$1" in
    status-surround)
        if [ -f "$root/checked" ] && [ -f "$root/attach" ]; then
            printf 'attached\n'
        else
            if [ -f "$root/started" ]; then : > "$root/checked"; fi
            printf 'inactive\n'
        fi
        ;;
    start-surround)
        : > "$root/started"
        printf '%s' '{ready}'
        cat >/dev/null
        : > "$root/released"
        ;;
    *) exit 2 ;;
esac
"#,
                    ready = crate::playback::HELPER_READY,
                ),
            )
            .unwrap();
            fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).unwrap();
            if attachment_arrives {
                fs::write(directory.path().join("attach"), "").unwrap();
            }
            let result = InPlaceRoute::try_start(
                &helper,
                OutputTarget {
                    name: "fixture-headset".into(),
                    index: 7,
                    serial: 31,
                    layout: ChannelLayout::Stereo,
                },
                PlaybackConfig {
                    layout: PlaybackLayout::Surround71,
                    ..Default::default()
                },
                Instant::now() + Duration::from_secs(5),
                &AtomicBool::new(false),
                &mut None,
            )
            .expect("an inactive receipt is allowed within the attachment deadline");
            assert!(directory.path().join("checked").exists());
            if attachment_arrives {
                let Startup::Active(mut route) = result else {
                    panic!("direct surround did not attach");
                };
                assert!(!directory.path().join("released").exists());
                route
                    .close(Instant::now() + Duration::from_secs(1))
                    .unwrap();
            } else {
                assert!(matches!(result, Startup::Unavailable));
            }
            assert!(directory.path().join("released").exists());
        }
    }

    #[test]
    fn a_late_surround_helper_only_allows_fallback_after_clean_release() {
        for release_succeeds in [true, false] {
            let directory = tempfile::tempdir().unwrap();
            let helper = directory.path().join("helper");
            fs::write(
                &helper,
                r#"#!/bin/sh
case "$1" in
    status-surround) printf 'inactive\n' ;;
    start-surround)
        : > "${0%/*}/started"
        if IFS= read -r line; then exit 2; fi
        if [ -f "${0%/*}/release-fails" ]; then
            printf 'fixture release failed\n' >&2
            exit 1
        fi
        : > "${0%/*}/released"
        ;;
    *) exit 2 ;;
esac
"#,
            )
            .unwrap();
            fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).unwrap();
            if !release_succeeds {
                fs::write(directory.path().join("release-fails"), "").unwrap();
            }
            let result = InPlaceRoute::try_start(
                &helper,
                OutputTarget {
                    name: "fixture-headset".into(),
                    index: 7,
                    serial: 31,
                    layout: ChannelLayout::Stereo,
                },
                PlaybackConfig {
                    layout: PlaybackLayout::Surround51,
                    ..Default::default()
                },
                Instant::now() + Duration::from_secs(5),
                &AtomicBool::new(false),
                &mut None,
            );
            assert!(directory.path().join("started").exists());
            assert_eq!(directory.path().join("released").exists(), release_succeeds);
            if release_succeeds {
                assert!(matches!(result, Ok(Startup::Unavailable)));
            } else {
                assert!(
                    matches!(result, Err(Error::Unavailable(message)) if message.contains("fixture release failed"))
                );
            }
        }
    }
}
