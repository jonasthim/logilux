# Service upgrades, automatic reads and window resizing

## Intent

The user confirmed the0.8.3 CLI discovers the physical BRIO4K Stream046d:086b,
but Gear did not show it. Its running daemon used a deleted/replaced executable;
closing the GUI, stopping that daemon and reopening fixed Gear. Existing IPC7
accepted the older service silently. Upgrades must recover that state. The same
user asks for automatic reads for supported devices and normal window resizing.
Standing autonomous-work authority covers implementation and release, without a
new design questionnaire. No physical setting writes, camera recording or default
audio changes are needed for these fixes.

## Approach

Keep the current daemon/client and frameless UI. Add a read-only service-info
handshake and build guard, an owned upgrade transaction, a desktop auto-read
scheduler over existing getters, and native edge/corner resize requests. Package
post-install restarts would run outside the owning app session and can interrupt
a call; native window decorations would duplicate the custom title bar. Neither
is needed for the chosen workflow.

Candidate0.8.4, IPC8, schema5. Normal wire requests identify the client package
version; normal replies identify the service package version. Reject mismatched
versions before dispatching mutations. Version1 remains available only for
read-only ServiceInfo, conditional idle shutdown, and explicit Shutdown. Known
legacy IPC7 Snapshot inspection is read-only and used only for safe upgrade
status, not profile migration. Never downgrade a newer running service.

## Upgrade workflow and ownership

A new window inspects the service. Matching builds continue normally. An older
idle service is upgraded automatically; an active microphone/macro or unknown
activity requires an explicit Restart service action that explains what stops.
A newer backend tells the old window to reopen the installed app. Stale service
state must show an upgrade/connect message rather than Connect your gear or
Service ready. Hardware errors from a reachable service must not mark it offline.

Current services support atomic ShutdownIfIdle. For legacy7, first inspect public
Snapshot. Only explicitly empty/Stopped voice and null macro status permit an
idle upgrade. Quiesce its public socket by atomically renaming it to a shorter
random private name, then inspect again after all pre-existing queued requests.
Only that final proven idle state permits Shutdown through the private socket.
This prevents a concurrent old client from starting work between inspection and
shutdown. If it became active, restore its public socket and show Restart.

Serialize upgraders with a0600 state-scoped upgrade lock. Validate directory,
socket ownership and kernel peer UID/PID; forced Restart applies to the peer the
user reviewed, never a replacement peer. Keep socket inode identity. Reserve
private names without overwrite. Guard rollback restores the old socket on error;
next-start recovery restores a live abandoned private socket or removes only a
dead owned socket. Recovery must preserve active work after an upgrader SIGKILL.
Do not remove arbitrary sockets or profiles. Wait for old socket/instance lock
release before starting the new service; handle another new window winning startup.

Use the installed executable for a normal build and the original APPIMAGE launcher
in extract-and-run mode for an AppImage daemon, so closing the launching window
cannot delete the daemon's backing executable. Bound inspect/upgrade/startup and
surface failure; never report success until the expected build answers. Keep
profile data and GUI drafts intact. Do not restart the real active microphone
while testing this workflow.

## Automatic reads

Listen to processed udev events for USB, hidraw and video4linux, not raw kernel
events before device-node rules complete. Use the maintained Rust udev crate and
update build/runtime package dependencies. Subscribe before initial discovery,
wake the worker for hotplug changes, coalesce interface bursts with bounded
debouncing, and release monitoring when the window closes. Retain the existing
status refresh as a missed-event/monitor-unavailable fallback; battery and
wireless receiver connection changes do not always produce USB hotplug events.
Event-triggered discovery queues the same automatic getters as initial discovery.
No privileged udev rules or root event injection are needed for testing.

Queue existing read-only adapters for supported connected devices: Centurion
PROX2, HID++ endpoints/receivers and V4L2 cameras. Metadata-only catalogue entries
with no implemented getter remain labelled accordingly. Read automatically on a
new connection, after observed reconnect, and when successful observations reach
30seconds while the app is open. The selected device has priority. Keep one auto
read in flight, defer to pending user actions, retry failures after2s and5s at most,
then leave a visible Retry control. Explicit refresh remains available.

Use a distinct AutomaticReadDevice request for read intent/provenance; dispatch
it only through the existing getter adapters. Normal snapshot polling cannot
renew proof. Actual automatic replies create fresh observations with read times;
empty/error replies and connection loss retire proof as before. Preserve saved
preferences and dirty drafts. Track a connection epoch so a late reply from a
prior connection cannot populate a newly reconnected unit. Coalesce ordinary
snapshots and receiver child enrichment; do not loop because optional identity
metadata is absent. Unsupported getters must not flood the service.

Auto success updates values without recurring toasts. Show persistent loading,
read failure or last-read status, with refresh/retry. This starts no camera stream
or microphone processing and sends no settings writes. Periodic automatic reads
are actual I/O, not fabricated freshness from cached snapshots.

## Frameless resizing

Explicitly enable native resize and add thin edge/corner hit regions that issue
eframe BeginResize with the correct native direction while primary drag is active.
Show native resize cursors; respect maximized/fullscreen state. Keep the existing
940×640 minimum and custom title bar. Reserve only the edge strips so normal
controls remain clickable. Add a small bottom-right affordance if useful.

Existing QA resize commands configure the window directly and do not establish
that a user drag works. Validate actual edge/corner dragging under an owned X11
window manager and an owned Wayland desktop shell, including enlargement/shrink,
minimum size and ordinary nearby controls. No host desktop input is permitted.

## Verification and delivery

Observe RED→GREEN for build mismatch before mutation, idle/active/unknown/newer
upgrade behavior, concurrent work during legacy quiescence, abandoned-upgrade
recovery and AppImage launch lifetime. Test scheduler initial/reconnect/periodic,
retry/coalescing/priority and stale connection replies with a fake clock. Test all
resize directions and actual private-compositor drag behavior.

Private native fixtures include ServiceInfo/build versions and read-only automatic
replies. Retain all request logs; baseline explicit workflow assertions may exclude
the distinct auto-read operation, but dedicated tests must assert its targets,
counts, preserved drafts and zero writes/capture. Existing manual refresh flows
remain covered. Refresh affected synthetic screenshots/docs. Run full/headless,
strict Clippy/fmt, native X11/Wayland, packaging/Actionlint, one final fresh review
and its regression-tested fix pass, CI/merge/branch cleanup/release, then verify all
nine frozen-source artifacts and the actual downloaded AppImage. Preserve the EQ
processor branch/target-test stash and preview branch/codec stash. Headphone EQ's
planned IPC becomes9 after this release; preview is renumbered when resumed.
