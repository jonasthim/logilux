# Stored format-7 bunny hopping

An independent G HUB capture for the wired PRO X Superlight 2 identifies the
bunny-hopping timeout at byte `0x25` of the format-7 profile sector. Off is zero;
the recorded 100 and 200 ms settings encode as 10 and 20. The documented setting
range is 100–1000 ms.
[Recovered layout and physical captures](https://github.com/OpenMouse-Project/mouse-protocol/blob/95f7226c16b68b509493c32992392b0ca5f9730a/docs/logitech-onboard-profiles.md#format-selection).

Logilux accepts only zero or an exact multiple of 10 in this range. The existing
verified sensitivity decoder recognizes the timeout independently of the DPI
values. A byte outside the documented range leaves the timeout unavailable and
is preserved by other edits. An unrecognized original value cannot be replaced
through the service. The UI offers an enable checkbox and a timeout control.
The setting shares the existing checksum-verified draft, guarded inactive wired
slot transaction, full-sector readback and reconnect recovery. IPC 66 extends
the stored sensitivity value with the optional timeout.

## Verification

- The scripted format-7 endpoint verified a single combined DPI, polling,
  bunny-hopping (200 ms) and button-sector write followed by full restoration.
  The independent whole-sector comparison includes byte `0x25` and the CRC.
  Off-grid values, attempts to overwrite an unrecognized original timeout and
  other invalid settings were rejected. A separate edit kept the unknown byte
  exactly unchanged.
- Five disposable kernel guests used real hidraw with the emulated mouse and
  unprivileged service. The combined 200 ms edit and full restoration passed
  on CachyOS 7.3.10-1, CachyOS LTS 6.18.69-1, Debian 6.12.117, Ubuntu
  6.8.0-155 and Ubuntu 5.15.0-208. The existing 73-report flash and two runtime
  selection checks also passed. All five guests exited zero.
- Native X11 and Weston Wayland both verified enabling bunny hopping at 100 ms,
  combining it with DPI, polling and button edits, exporting the exact updated
  sector, cancellation before confirmation and a single confirmed write request.
  Both flows completed 80 commands and 35 service requests in total, without
  fixture errors, physical writes or retained private state.
- Workspace testing passed 1,361 tests with 73 ignored integration contracts.
  Strict workspace Clippy, the native build and headless test build passed.

A subsequent development iteration distinguishes the documented erased byte
`0xff` (never configured) from unrecognized values. It can be enabled directly,
while unrelated edits retain the erased byte. See the
[stored name and unset-timeout evidence](2026-12-21-onboard-profile-name.md).

Physical acceptance of Logilux's write remains open.
