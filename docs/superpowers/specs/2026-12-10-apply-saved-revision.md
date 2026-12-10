# Apply the intended saved revision

The existing 1.0 readiness scope requires saved profile operations to preserve
newer edits and reject stale intent. ApplyDevice currently carries only profile
and device IDs; the service loads whichever revision is current, and the desktop
can clear pending settings when an older attempt completes. The protocol and a
private-service probe confirm the missing revision boundary; no physical wrong
write is claimed.

Use the existing saved-revision pattern from playback: require expected_revision
on ApplyDevice and compare it with the stored profile before device resolution or
hardware access. Return profile ID and applied revision alongside the existing
device-scoped ApplyReport. Validate the complete request/reply context before
displaying its result. Clear pending settings only when that revision is still
the unique current saved profile and no newer draft edits exist for it.

Keep historical device reports explicitly historical. Preserve partial-apply
reporting; complete unsupported-field coverage is a separate readiness item.
Update every existing caller and synthetic fixture. Bump app/IPC together for
the breaking pre-1.0 contract, without development-build migrations. Tests use
private state/socket/database, a nonexistent device and synthetic desktop events;
they do not write hardware or change host services/audio.

This is the next reliability iteration under the user's authorized continuous
1.0 loop. It does not complete device adapters, vendor DSP or physical acceptance.
