# Playback service acceptance

The development source is 0.9.0 / IPC9 with profile/database schema5 unchanged.
The playback backend is connected to the service; Headphones desktop controls
and release verification are still pending. This is not a released feature or
physical audio/device acceptance.

## Saved state and activity

Start/Update carry profile ID, device ID and the expected saved revision. The
service checks the database revision before touching the audio route, obtains
EQ values from that saved profile, and uses Flat when the device entry is absent.
A running job retains its original profile/device owner. Other owners require
Stop first. Saving or selecting a profile does not silently change processing;
only an acknowledged Update advances the running revision.

Start/Update/Stop return a typed playback status directly. They avoid unrelated
full audio/device inventory after a bounded mutation; snapshots also include the
acknowledged status. Playback counts as active work in bootstrap inspection and
atomic idle shutdown. Known pre-playback services can still be inspected before
normal IPC/package matching. No data migration was added.

## Executed boundaries

The stale/deleted-profile socket/database test fails before the new interface and
passes with it. Stale Start and Update reject before creating a FIFO/owner record;
repeated Stop is safe. A playback-only bootstrap regression initially classified
the service idle, then passes with activity tracking. A synthetic older-build
fixture confirms the client sends no shutdown while playback is active and
explains the required explicit restart.

Two opt-in cases pass against owned PipeWire/Pulse/WirePlumber servers:

- The actual service uses the saved EQ/revision, retains its owner across profile
  selection, rejects stale/different-owner edits without replacing the export,
  acknowledges saved updates and stops a deleted owner. The other profile's
  synthetic microphone stays present. Missing device entries use Flat; failed
  Start preserves prior state and permits a later retry.
- An owned daemon is killed after playback starts. Restart recovers that state's
  pending export/FIFO, keeps the saved profile/revision and accepts a new Start.
  Active playback rejects idle shutdown; after Stop, idle shutdown exits cleanly.

These are actual socket, database and private native-audio boundaries. The test
launcher checks there are no hardware devices, and both private audio defaults
remain unchanged. No installed daemon, personal profile, physical audio stream,
hardware setter or host audio routing was changed.

## Cleanup verification correction

The first full run failed the process-cancellation fixture: after waiting for
the direct child, the descendant still had state R and stat field31=256
(SIGKILL pending). The [process-stat reference](https://man7.org/linux/man-pages/man5/proc_pid_stat.5.html)
identifies that field, and [wait semantics](https://man7.org/linux/man-pages/man2/waitpid.2.html)
cover children of the caller rather than arbitrary reparented descendants.
Twenty-five diagnostic full-library runs did not reproduce the timing window;
they were not treated as a fix.

The fixture now waits for a complete two-PID publication before cancellation,
asserts the direct child was reaped and observes descendant exit within the same
original500ms total budget. It can no longer pass vacuously on an empty PID file.
Production process termination is unchanged; native blocked-child and process-
crash acceptance remain the stronger playback-lifecycle checks.

## Native source check for load recovery

The upstream PipeWire1.6.12 [module implementation](https://github.com/PipeWire/pipewire/blob/1.6.12/src/modules/module-protocol-pulse/module.c)
registers modules before invoking load. Its [module inventory](https://github.com/PipeWire/pipewire/blob/1.6.12/src/modules/module-protocol-pulse/pulse-server.c)
includes pending entries without requiring a completed load; disconnecting the
requesting client alone does not cancel a pending module. The
[server I/O path](https://github.com/PipeWire/pipewire/blob/1.6.12/src/modules/module-protocol-pulse/server.c)
handles hangup before reading more requests. This supports exact argument-based
ownership and explicit unload rather than relying on sink readiness or a lost
CLI acknowledgement. It does not claim every distro patch/version is equivalent.
The fetched blobs are pinned as8321fe703147590d2652ba73f061c3a786265618
(pulse-server.c),35b5c9952db6e9dcf09f4414d783c31192565fe9(module.c), and
61d36f47314575417d2dc306b1bc3c111d11ad19(server.c). Existing native acceptance
covers the observed1.6.12 server; broader distro audio-version coverage remains
part of integrated delivery/1.0 work.

## Final increment verification

Current source:429 full /317 headless tests, strict Clippy/fmt and all-target
checks pass. All five existing microphone lifecycle cases separately pass on
private servers after the IPC9/service change. Four packaging contracts pass.
The seven-command explicit-upgrade fixture passes on private X11 and Weston
Wayland, with errors empty, no physical operations and owned state removed.
Synthetic upgrade screenshots are refreshed under docs/images/v0.9.0.

These checks complete the saved-revision service increment. The desktop currently
only accepts the new status type into its snapshot cache; Headphones controls
are the next planned step, and integrated review/release gates remain pending.

## Failed-start status and explicit recovery

During desktop integration, an actual service regression showed an absent-output
Start returned an error while Snapshot still reported Stopped. A second private
daemon test used child-only tool wrappers to create an actual module-pipe-sink,
corrupt its acknowledgement and block unload. The real owner marker and FIFO
remained, but status again reported Stopped. This also prevented the no-job Stop
branch from retrying orphan recovery. The initial resource assertion was corrected
to count playback files only, since the simultaneously running microphone owns
its own FIFO; both final RED runs failed on the intended status assertion.

The Start handler now retains Failed, attempted saved owner/gains and error after
the backend returns an error. Busy/revision guards still return before changing
an existing route. After the fault is removed, explicit Stop recovers the export
and its files; the microphone output stays present. All three private native
service cases pass together in6.59s. Evidence is under
target/private-playback-start-status-green/tests.log; RED runs are under
target/private-playback-start-status-red and
target/private-playback-cleanup-status-red-2. No host audio device or installed
service was changed. This does not establish physical acceptance or all server
failure modes.
