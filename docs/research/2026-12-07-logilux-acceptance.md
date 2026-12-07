# Logilux0.4.0 acceptance and decisions

Logilux is the independent name explicitly chosen by the user. Source is
GPL-3.0-or-later; bundled OFL font notices are preserved verbatim. Vendor names
identify compatibility only. No vendor executable, artwork, encrypted depot,
private workspace or authentication material is distributed.

## Verification

-149 automated tests;3 opt-in synthetic PipeWire lifecycle routes.
- Optimized high-pass, native-limiter and full voice-stage tests passed.
- Strict all-target/all-feature clippy, fmt and optimized build passed.
- Actual native screens inspected at1180x780 and940x640. A saved preset was
  selected/reopened; the80-character profile name kept Stop visible.
- Native GUI Start processed53,248frames from an owned null-sink/remap source,
  then header Stop removed the virtual export. Default input stayed unchanged;
  synthetic modules were unloaded. No physical microphone or hardware Apply.
- First source publication and final archive are verified separately from
  these local checks. See repository CI for the hosted result.

## Fresh review and one fix pass

Four Important findings were reproduced before correction: long names hid
Stop, absent-service shutdown migrated old databases, noise suppression failed
following mute/unmute, and advanced effect sections shared IDs. Regressions
now test bounded actual egui geometry, shutdown without state creation or
schema changes, resumed stationary-noise attenuation and independent disclosure
interaction. The complete suite remained green.

Legacy export recovery and selected-color preview were graded Important by the
executor because they affect upgrade cleanup/feedback prevention and an
existing working feature. Tests reproduce both before fixes: prototype outputs
stay classified as processed, recovery unloads only its exact path and retains
failed retry markers, and mouse/keyboard rendered meshes contain selected RGB.
Reset and charging controls were restored under the design's requirement to
retain existing controls; compatibility wording now includes default-limiter
measurements. Nothing from this review is deferred.

## Decisions and costs

- Continue in the dedicated Rust/egui checkout and established user-directed
  reference design. Unrelated changes would require separate review; none were
  present before this increment.
- Use screenshots/interaction for visual work, and meaningful headless geometry,
  disclosure and rendered-color tests for the concrete review regressions.
  This cannot prove all compositor/distribution behavior.
- Keep Logilux's state directory separate from prototype data. Import legacy
  exports or explicitly choose a prototype state path; no silent data move.
  The cost is an explicit import for users of the old prototype.
- Ship functional original voice stages with exact factual preset parameters.
  High-pass and default limiter have captured equality; complete-chain,
  nondefault limiter and physical acoustic equality remain unclaimed.
- Retain the native limiter's128frame ring plus32frame stream adapter. With
  NR512, enabled combined buffering is672samples/14ms, plus server/device time.
  Bound its post-effect input to±16 for finite numerical behavior; that bound
  is an application policy outside the captured native-chain claim.
- Root verifies packaging/publication after review. Local installation/source
  identity does not establish universal binary portability.
- Physical device writes, acoustic/compositor acceptance and unfinished full-app
  capabilities stay documented in parity.md. Their absence is a real remaining
  scope, not something inferred from capability catalogue names.
- Preserve the existing default-device draft on first opening an unconfigured
  profile. It requires Save, with hardware Apply still separate and unavailable
  on the microphone page; opening a page never applies those defaults.

The repository is a continuing implementation of Linux G HUB compatibility;
this increment is not a declaration that all devices/features are complete.
