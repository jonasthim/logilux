# Preserve microphone consumers across explicit Restart

Existing quality goal, no unrelated feature. Audit reproduced source identity
replacement on Stop→Start, with an explicit no-fallback synthetic consumer exiting.
User should Save, Restart and keep the calling app connected. Stop still immediately
ends capture and removes the virtual source; default routes never change.

Restart must validate the saved profile/config and selected raw input before
replacing the running capture/processor. Reuse the export/FIFO and source identity.
A rejected configuration/input leaves the current stream alive and draft/restart
state retryable. If the running stream actually fails, retain current bounded
failure cleanup rather than silently switching to a default microphone.

Implement as an explicit RestartMicrophone request using the existing request
fields; bump only IPC using its existing guard (pre1.0, no compatibility layers).
An in-worker replacement channel plus bounded wake lets the worker swap capture
and Rust VoiceStream while retaining export ownership. Capture child lifecycle,
parent-death handling and no-fallback/no-reconnect properties remain enforced.
Replacing input kills/reaps the former owned child. A validated replacement owns
its cleanup if the worker has already failed. No live auto-apply on Save/selection.

Tests use only synthetic monitors and no-fallback consumer streams. Hold one
consumer through Off→Giant and a change to another synthetic input. Verify the
same output identity/node, continued measured PCM and shifted spectral component,
old owned capture reaped, and final Stop cleanup/default source unchanged. Failed
restart must preserve old output and continue signal. Headless/desktop, exact
native operation counts, real service IPC and crash/recovery remain acceptance.

Docs/user guide/version notes/screenshots change with the workflow. State physical
speech and compositor limits honestly. One whole-branch final reviewer, one tested
fix pass, final CI and public package verification follow existing authority.
