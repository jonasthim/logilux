# Headset audio routing correction design

## Existing request and scope

Make the existing microphone and playback EQ work with valid auxiliary mono and
stereo endpoints, and make the headset page use the selected headset's physical
output. Keep the existing effects, explicit Start/Restart/Stop controls and saved
profile semantics. This is a compatibility/usability repair, not another effect
or a claim of full vendor parity. The hardware onboard-EQ readback mismatch is a
separate unresolved device-write result; its check must remain strict.

## Evidence and uncertainty

The paired 0.13.1 helper starts a generated FL/FR sink in about 40 ms, but its
route planner times out on the same server's AUX0/AUX1 sink after 4.008 s. The
actual SourceTarget parser rejects generated aux0 and aux0,aux1 sources with the
reported capture-layout message. The source observation and helper experiment
are retained with hashes in manifest.json. Neither establishes the user's
physical headset channel map; one requested read-only diagnostic is pending.

Current SourceLayout only represents Mono/Stereo. Capture port proofs and native
SPA format construction consume those same canonical labels. Playback target
identity omits layout, and its route planner demands FL/FR. Merely admitting an
auxiliary string in the parser leaves these later boundaries incorrect.

The current headset page offers every physical sink in one global picker, and
StartPlaybackEq does not verify that its target belongs to the selected device.
Names and descriptions cannot distinguish two identical units reliably.

## Approach

1. Use a shared bounded channel-layout type for MONO, FL/FR, AUX0 and AUX0/AUX1.
   Preserve ordered physical labels from the selected endpoint through native
   format construction, route creation/readiness and continued identity checks.
   Capture still converts one/two channels to the existing mono DSP. Playback
   remains two channels; unsupported layouts fail before helper startup with the
   actual map in the diagnostic. Do not select the first two unknown channels.
2. Resolve endpoint ownership using ALSA card identity and canonical USB parents
   shared with the selected HID interface. PipeWire documents api.alsa.card as
   the card number and api.alsa.pcm.card as the PCM card number:
   https://docs.pipewire.org/group__spa__keys.html . Conflicting keys, invalid card
   numbers, missing identities and non-USB transports cannot manufacture a match.
   Use a parameterized sysfs root for fake-card/USB tests. Keep reads bounded.
3. If one compatible current sink belongs to the headset, select it automatically.
   Unsupported layouts retain their diagnostic and do not force a picker when a
   usable stereo output exists. If more
   than one belongs to it, offer only those outputs. Missing/ambiguous ownership
   is explicit and cannot silently fall back to another device. Revalidate at
   service Start, not only in the dropdown. Preserve active-session Stop and
   pinned output identity when navigating to another headset.
4. Hardware Apply reports only hardware results. Point users to the existing
   Microphone Start flow for software effects; retain the explicit unfinished
   spatial-audio status. Do not suppress failed onboard-EQ readback.

## Alternatives considered

Parsing AUX as canonical MONO/FL/FR loses the actual graph labels and cannot fix
the native route proof. Guessing by PRO suffix, product name or default output
can select another device. Arbitrary multichannel mixing would change the
processing contract beyond the bounded layouts established by the private probe.

## Version/data boundary

Finish 0.13.1 publication and actual-byte acceptance before changing its fixture
version or IPC. The next increment can use 0.14.0 / IPC14 because OutputTarget and
audio inventory cross the public wire boundary. Keep database/profile schema
unchanged when only transient audio identity/layout is added. No development
compatibility migration is required.

## Acceptance

Semantic RED/GREEN tests cover exact ordered maps, malformed/count-conflicting
inventory, changed maps on a pinned serial, source/sink replacement, unexpected
ports and readiness gates. Actual generated PCM tests cover aux mono/stereo
capture, aux stereo playback, per-channel ordering, bounded buffering, no early
PCM, disconnect/Stop cleanup and unchanged unrelated routes/defaults.

Ownership tests cover two identical units at different USB paths, misleading
names, missing/conflicting card metadata, card-index reuse, unplug/reconnect,
multiple outputs and an active session owned by another device. Native X11 and
Wayland fixtures cover automatic selection, ambiguity and Start/Stop ownership.
No host audio, USB, camera, service, package or policy access is part of QA.
Update README/parity/desktop design/progress and release/acceptance notes in the
same change. One fresh review covers this new audio scope; do not reopen the
already reviewed runtime/footer scope.


## Review correction decisions

USB HID IDs use serial plus root-relative USB port, so duplicate serials cannot
collapse or transfer identity after unplug. No profile migration or implicit
rebinding is introduced before 1.0; old entries remain exportable and require
re-entry under the new key. Moving USB ports changes that key. The same bounded
uevent read supplies both the discovered identity and transient HID/USB directory
evidence; revalidate this evidence after pactl, before accepting ownership.
Preflight receives the Start entry deadline and preserves the worker's existing
rollback/delivery reserves. The compiled two-stack gate requires its named
functional cases and exact successful execution counts, and verifies identical
app/helper/test hashes before the second run. Running/Stopping UI labels retain
the pinned target and mark it unavailable instead of displaying a replacement.
