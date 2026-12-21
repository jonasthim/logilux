# Shared HID++2 device families — 2026-12-07

Logilux0.5.0 adds actual feature adapters rather than extending a PID allowlist.
A matching USB ID or catalogue capability is not a guarantee of implemented or
physically verified controls. The existing150-model catalogue is unchanged.

## Sources

Protocol facts were checked against [Logitech HID++ documentation](https://github.com/Logitech/cpg-docs/blob/f9107a4e3190d798f9be8c5d596f255f5e5741d2/hidpp20/README.rst),
[libratbag HID++2](https://github.com/libratbag/libratbag/blob/f77322f9c8fa3d6ef27685628a5bed8080954ac9/src/hidpp20.c),
and [Solaar feature settings](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/settings_templates.py)
and [effect descriptions](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/hidpp20.py).
Original Rust implementations use these wire facts; no vendor executable or
source bundle is included. Source inspection/fixture agreement does not prove
physical compatibility with every firmware version.

## Implemented contracts

- Parse vendor-page HID input/output report definitions, including global
  push/pop, to choose the control interface among composite input siblings.
  HID++ short/long/very-long reports are7/20/64bytes. Only advertised output
  formats are emitted. Time, malformed replies and notification floods are bounded.
- Root ping checks a challenge; transactions match endpoint, feature, function
  and nonzero software ID. Both error formats are recognized. A matched
  rejection completes the request. Transport or framing failure poisons the
  session, and an ambiguous hardware transaction is never replayed. A deadline
  that expires before a send leaves the command lock available for rollback.
- Explicit Read probes direct ff, then receiver slots1–6 where needed.
  Paired endpoints have distinct profile IDs containing slot and unit identity.
  Apply rechecks the unit identity; missing receiver identity disables writes.
  Parent disconnect/path changes and completed empty scans clear cached endpoints.
  Receivers stay accessible, and children have an explicit Rescan receiver action.
  Read does not require the write-only stable-identity guard. Cached readings are
  labelled as last read; sleep/hotplug is not a continuous state stream.
- DPI2201 and extended2202 use advertised discrete/range values, select sensor0
  and verify readback. Extended writes validate X/Y and preserve lift-off
  distance. Only the active software stage is written. Hardware stage storage,
  alternate sensors and list pagination beyond a complete first page remain open.
- Report rate8060 uses period flags;8061 supports advertised125–8000Hz selectors.
  Unsupported choices fail before the setter; readback is checked.
- Battery1004/1000/0104 queries retain charging and coarse-level distinctions.
  Zero/unknown and complete/charging statuses are decoded per feature; a coarse
  level is displayed without a fabricated exact percentage.
- Lighting8070/8071 enumerates zones and each effect's runtime index. Off, Static,
  Breathing, Cycle (`0x03` and `0x15`) and Wave `0x16` are encoded when every zone
  advertises a supported variant. Destination byte `0` for `8070` and `1` for `8071` both
  select volatile storage. Logilux verifies `8070` readback where available
  and reports command acknowledgement for `8071`.
- Enable software control / Return control to device are explicit actions.
  They change the active `0x8100` mode and version-supported LED control.
  The `0x8071` change verifies cluster ownership and preserves the observed
  power-management and notification flags. The command checks the connection
  and paired identity immediately before each write. Restoration keeps the
  command lock when the session is healthy and reserves time to verify the
  previous onboard mode before restoring RGB ownership. If the transport
  fails, restoration opens a fresh handle with a separate HID++ software ID.
  The service excludes IDs used by the kernel and known userspace tools,
  and retires an ID only when a request may still have an outstanding reply.
  A timeout waiting for the HID command lock leaves the ID available. The
  service records the reserve in a shared, per-user HID++ journal before the
  first command. An interface lock spans selection, recovery and the final
  journal update across state directories. Normal completion keeps only IDs
  with a possible outstanding reply. A new HID connection or boot clears the
  reservation for that slot.
  Function 5 readbacks match the read selector, and write acknowledgements
  echo the setter request before readback can confirm cluster ownership.
  A mode change reserves a spare ID for recovery when it
  has writes to perform. A read of an already-correct mode can use the final
  available ID. The previous onboard mode may need restoring before the
  first RGB write was reached. Restoration checks device identity again
  after the final readback. The subsequent settings refresh also requires
  the same paired unit ID.
- Lighting reserves six seconds for the forward phase and six for rollback.
  A paired fixture completes sixteen requests with 250 ms replies inside
  the forward budget. The client includes a local monotonic deadline so
  an expired request cannot start after queueing. Apply and lighting require
  time remaining for their bounded device work before dispatch.
  [Linux clock reference](https://man7.org/linux/man-pages/man3/clock_gettime.3.html).
- Development IPC 26 identifies the client deadline and the revised lighting
  command semantics. The prior protocol cannot dispatch a lighting write.
  [libratbag identifier](https://github.com/libratbag/libratbag/blob/f77322f9c8fa3d6ef27685628a5bed8080954ac9/src/hidpp20.c#L130-L141) ·
  [Firmware and userspace IDs](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/base.py#L903-L915) ·
  [RGB command format](https://openlogi.org/hidpp/features/x8071-rgb-effects#get_sw_control-fn-5). Legacy lighting without a
  readback reports an unconfirmed result. These commands do not write onboard flash.
  [RGB software control fields](https://openlogi.org/hidpp/features/x8071-rgb-effects#get-sw-control-fn-5).

## User flow

Configure a device and Read live settings. Receiver children appear separately
in the gallery and receiver links. Enable software control where needed, save
DPI/rate/lighting preferences, then Apply. The selected DPI stage becomes the
active setting. Saved effects that the device cannot apply stay in the profile
until replaced and produce an unavailable result on Apply. Discovery and opening
a profile leave the hardware unchanged. Apply can partially succeed. A failed hardware transaction closes its HID++
session without replaying the failed setting. The service rechecks the original
interface, receiver identity and onboard mode before trying the remaining
settings within the same request deadline. The report keeps any earlier
verified writes and shows when an interface change prevented the remaining
settings.

Generated wire replies cover a DPI timeout followed by verified report rate
readback, a changed interface after a verified DPI write, and a switch to
onboard mode before the next write. Physical device acceptance remains open.

```sh
cargo test --locked --test hidpp_controls
```

### Advertised DPI steps

After a device read, Sensitivity uses the sorted DPI values from the HID++
response within the supported profile range. The slider follows those discrete
steps and the value field only accepts a member of the same list. A saved value
outside the current list remains in the profile until changed. The replacement
button offers the closest supported value, choosing the lower value for a tie.
Before a successful read, the editor accepts the regular profile range and
the service checks the selected stage against the device before writing.

The desktop fixture passed on X11 and Weston Wayland with four uneven steps.
It verified preservation of the saved 777 DPI stage, explicit replacement
with 750 DPI, adding an advertised stage, rejecting typed 999 DPI and saving
typed 1200 DPI. A two-axis fixture advertised 750 DPI for X alone and
400, 1200 and 4200 DPI for both axes. **Use current DPI** could not copy the
750 DPI X reading. The fixture chose 400 DPI to replace the saved 777 DPI
stage and 4200 DPI for the added stage. Both fixtures passed on X11 and
Weston Wayland. The editor issued no hardware commands. Physical DPI
verification remains open.

### Lighting effect availability

Both the Lighting menu and the hardware encoder use the same HID++ effect IDs.
Before a read, users can stage any of the implemented effects. After a
read, the menu requires each discovered zone to advertise the effect. The
encoder checks the zones again before sending a lighting command. A saved
choice that is unavailable remains selected until the user edits it.

For Apply, a zone's effect lookup ends as soon as it finds the preferred
variant. Cycle still checks later entries for `0x03` after finding `0x15`.
All zones must pass validation before the first write, and a full device
read still enumerates every advertised effect. The wire fixtures include
unused trailing descriptors and a mixed Cycle configuration.

A timed two-zone receiver fixture used the 300 ms automatic profile deadline
and generated HID++ replies 12 ms apart. Both builds included the final
connection check. With the preferred Off effect first
in each list, scanning five entries per zone previously wrote only one zone.
With nine entries per zone it wrote neither. Stopping at the preferred entry
completed both writes and the final identity check in about 253 ms in both
cases. At 16 ms per reply the final confirmation can still exceed the
deadline. These measurements describe the generated fixture.

The 20-command desktop fixture passed on X11 and Weston Wayland. Two zones
both offered Off and Static, with Breathing and Cycle each present on only one
zone. The editor kept the saved Wave setting until the user replaced it. Saving
Static and then Off preserved the saved colour, brightness and period, and sent
no hardware operations. The minimum window kept the zone count and controls
visible. Physical lighting and additional effects remain open.

Wave uses the advertised `0x16` variant with saved saturation and direction.
A profile without these parameters uses full saturation and device cycle,
as before. Brightness and period use the saved Lighting values. A zone
that advertises only `0x04` cannot apply this variant. The wire fixtures check
both RAM destination encodings, the runtime effect index, period and intensity
bytes, and the complete readback when the device supplies one. A mixed-zone
response fails before the first write. X11 and Wayland fixtures cover both
selecting and saving Wave on two compatible zones and preserving an existing
saved Wave on mixed zones. The desktop fixtures send no hardware operations.
[Wave parameter layout](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/hidpp20.py#L1254-L1258).

The Cycle editor accepts either advertised ID per zone. At full saturation
the encoder prefers `0x03` when a zone advertises both. Reduced saturation
requires `0x15` on every affected zone and sets the corresponding raw value.
Both variants use the saved period and brightness. An external G515 capture records an
RGB Effects cluster with `0x15` as its Cycle entry. Generated responses
exercise both layouts in one RAM-only RGB write and verify the full
response for readable colour LEDs. The mixed-variant wire fixture remains covered, along with exact
parameter verification. Physical Logilux validation is
pending. [Cycle parameter layout](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/hidpp20.py#L1249-L1253) ·
[G515 capability capture](https://github.com/mevdschee/logirgb/blob/210216ec4097dd56aa88ed3858d6c562789af846/research/hardware-log.md#0x8071-rgbeffects).

Wire5 prevents an old service from silently omitting receiver routing/state.
Profile/database schema4 prevents older builds from accepting newly supported
legacy polling values that they cannot represent. Schemas1–3 still import. Stop the old service and restart the app
when upgrading. Existing PRO X2 Centurion, camera and microphone paths remain.

## Acceptance boundaries

Literal wire fixtures cover framing/correlation, descriptor selection, supported
DPI/rate/effect validation, readback mismatch, receiver identity/disconnect and
absence of setters during enumeration. The default suite, strict clippy/fmt,
optimized build and native fixture UI are checked at delivery. Native fixture
screens are simulations, not physical hardware observations. No hardware setter,
physical microphone recording or firmware operation is used for this increment.

Full-app compatibility still requires other protocol families, device-specific
quirks, additional controls, onboard persistence, racing, firmware and physical
acceptance. This increment does not label all150 models fully supported.

### Final lighting readback

On a `0x8070` device advertising readback, the adapter writes the validated
RAM effects and then reads the zones. A successful result requires every
final reply to match the requested bytes. The write loop still checks
the selected connection before each zone. An error stops further writes
and may leave some settings changed. `0x8071` still reports command
acknowledgement.

The generated two-zone fixture accepts the first write, then changes that
zone again when it receives the second write. An immediate read after each
setter used to return success. With final readback, the application reports
a mismatch. A second run verifies both matching values. The test does not
establish that a particular physical device has coupled zones.

```sh
cargo test --locked --test hidpp_controls lighting_checks_earlier_zones_after_the_last_setter
```

## Review fixes and remaining polish

The fresh read-only review found8 Important issues. The fix pass corrected the
8071 destination and cluster-only takeover, isolated failed features/slots using
fresh handles after failed transactions, restored receiver rescanning and empty
scan invalidation, exposed all legacy periods and keyboard rate control, counted
whole HID reports, decoded battery uncertainty/full status, and limited the
Bluetooth ff/00 alias to direct Bluetooth endpoints. Software ID0x0c avoids the
known G HUB/Solaar/OpenRGB/LGSTrayEx IDs, and invalid extended lift-off values
are rejected before a setter. The latter two findings were graded Important
because they can select a wrong reply or emit invalid hardware parameters.

Two review minors remain: the `devices` CLI lists the physical inventory rather
than cached receiver-child IDs; the lighting UI shows the zone count rather than
individual locations/effect lists. The native UI and explicit receiver rescan
provide the implemented device-control workflow. No review finding is omitted
from this record.

Physical acceptance, onboard storage/flash/firmware, physical assignments/racing,
full multi-page DPI decoding and continuous RGB power management remain separate
work. Refusing incomplete DPI data no longer suppresses other controls or peers.
A cluster-only claim does not take ownership of power management; physical
cluster-only behavior remains unverified on particular device firmware.

### Verification and decisions

186 default automated tests,3 opt-in synthetic PipeWire lifecycle checks, strict
all-target/all-feature clippy, fmt and optimized build pass. Native fixture UI
checks cover940x640 and1180x780, including keyboard rates and receiver rescan.
A private schema4 database retained its profile while the actual0.4 executable
refused to open it. The user's running0.4 app/state was not migrated.

Decisions: continue the authorized shared-protocol Rust approach in the clean
dedicated checkout; physical verification stays per device. Preserve the running
application and use private fixture/upgrade states (cost: restart is required to
use0.5). Keep receiver parents reachable alongside distinct child identities
(cost: an additional gallery entry). Use RAM-only, cluster-only controls instead
of claiming unimplemented power handling (cost: firmware-specific support stays
unverified). Raise schema4 to protect old readers (cost: upgraded data requires
an older-build backup to downgrade). Incomplete DPI lists remain refused (cost:
those sensor controls remain unavailable, with diagnostics). Source/packet and
native fixture checks do not prove universal device/compositor portability.
