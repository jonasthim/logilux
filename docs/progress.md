## Edit enabled and active onboard profiles

REA confirmed that G HUB's active-profile setter uses its normal sector write
path. Logilux now allows explicit edits of enabled and currently selected user
slots on existing eligible wired models after a verified onboard-mode read.
The selection and mode must match before and after writing, input ownership
blocks enabled-slot settings changes, and a verified active write refreshes
device controls. [Reference and verification](research/2026-12-21-onboard-active-write-reference.md).

## Extend stored onboard settings to wired G502 LIGHTSPEED

The five-slot format-3 profile geometry captured from direct USB product
`046d:c08d` is now supported by the same guarded name, G-SHIFT, directory and
scalar sensitivity editor. The existing connection fence requires a direct
USB endpoint, and the complete 255-byte sector and directory are verified.
[Layout and verification](research/2026-12-21-onboard-g502-lightspeed.md).

## Edit stored scalar G502 sensitivity

The format-2 G502 Core, Spectrum and HERO editor now uses live legacy DPI and
report-rate advertisements to validate and edit the stored five-slot scalar
DPI table, default/shift indexes and USB polling interval. The service
rechecks those capabilities during a confirmed write. Recognized settings
share the existing inactive-sector transaction and preserve unrelated bytes.
[Layout and verification](research/2026-12-21-onboard-g502-scalar-sensitivity.md).

## Extend stored onboard settings to G502 Spectrum

The exact product `046d:c332` from the independent three-slot format-2
sector capture is now included in the guarded name, G-SHIFT and directory
workflows. [Model evidence](research/2026-12-21-onboard-g502-spectrum.md).

## Resolve onboard profile review findings

Connection-bound approvals survive unrelated device reads, stage values
survive temporary disablement, and the sensitivity editor exposes named
accessible controls and exact DPI steps. Recognized settings remain
exportable when button metadata is unavailable. Whole-sector replay verifies
sensitivity-only changes and restoration, and format-7 wireless name export
retains its existing behavior.
[Review verification](research/2026-12-21-onboard-review.md).

## Public 0.74.0 delivery

The released packages passed six isolated distribution/install checks and
all nine public files matched the independent byte verification. The public
AppImage ran four generated camera desktop workflows with 131 commands and
73 service requests across X11 and Wayland.
[Public release acceptance](research/2026-12-21-0.74.0-release-acceptance.md).

## Extend stored profile writes to wired G502 models

Independent format-2 captures establish different three-slot and five-slot
geometries for the G502 family and G502 HERO. Both use a 256-byte sector
and eleven button slots. The three-slot sector dumps are from G502 Spectrum;
Logilux Core support requires the same header on the connected device. The existing guarded name, G-SHIFT and
directory workflows now accept those exact identities and headers, with the
sector length and button bound derived from the verified geometry.
[Layout and verification](research/2026-12-21-onboard-g502-format2.md).

## Enable or disable a verified stored user profile

The G HUB native enable and disable paths share a routine that updates the third
byte of a four-byte directory record. Logilux now offers the corresponding
confirmed directory operation on the verified wired format-7 PRO X Superlight 2.
The selected profile remains enabled, unknown directory flags block mutation,
and a complete directory/target readback precedes refreshed selection choices.
[REA evidence and verification](research/2026-12-21-onboard-profile-enable.md).

## Rename a verified stored profile

The format-7 PRO X Superlight 2 editor recognizes the independently recovered
48-byte name region. A valid name is encoded with its terminator and zeroed
padding. Unnamed slots can be named and unknown original layouts are retained.
The name shares the existing verified inactive-sector transaction. An erased
bunny-hopping byte is now distinguished from an unrecognized value, so an
unconfigured profile can enable the setting and unrelated edits preserve it.
[Layout and verification](research/2026-12-21-onboard-profile-name.md).

## Edit the stored bunny-hopping timeout

The format-7 PRO X Superlight 2 editor now includes the captured bunny-hopping
setting alongside the stored DPI table and polling rates. It can be turned off
or set from 100 to 1000 ms in steps of 10. An unrecognized original byte remains
unchanged when editing other settings. The existing guarded one-sector write
applies the combined draft and verifies the entire sector.
[Layout and verification](research/2026-12-21-onboard-bunny-hopping.md).

## Add the camera preview mirror and grid controls

The recovered video preview definitions expose mirror and grid preferences.
Logilux now offers both controls in the preview card, persists the choices
for each camera in the existing private interface preferences and uses the
same camera session. The mirror is a texture-coordinate change. The grid
follows the fitted image, including letterboxing at minimum window size.
Generated native X11 and Wayland fixtures verify the actual rendered pixels,
independent preferences for two cameras and the previous preview and
compact-control workflows.
[Reference and verification](research/2026-12-21-camera-preview-appearance.md).

## Keep active Show Mode framing synchronized

The visible Image page uses a one-second automatic read cadence while Show
Mode is enabled, preserving the existing single-flight, connection and retry
guards. External framing updates appear while preview remains active. A user
draft retains its intended setting and displays a differing observed angle.
The ordinary Discard path rejects stale restoration and preserves the
external framing. Two native desktops verified automatic updates, conflict
feedback and the return to normal polling after leaving Image. Two generated
USB guests verified the automatic service read following a separate delayed
orientation change while the preview continued.
[Reference and verification](research/2026-12-21-camera-show-mode.md).

## BRIO Show Mode and reversible framing

Added the measured Show Mode switch on MX Brio and Brio 500. The live
control and foreground profile group record dependent framing and restore
mode before its manual values. Three generated UVC kernel trials verified
delayed framing readback, stale request rejection and restoration while
preview remained active. Both MX Brio compound saved-profile trials verified
nine settings within the owned helper deadline. Native X11 and Weston
Wayland desktop fixtures verified Discard with no physical writes. Physical
tilt and optical acceptance are pending.
[Reference and verification](research/2026-12-21-camera-show-mode.md).

## Keep virtual playback running through repeated slow server inventories

The 0.73.0 Ubuntu 26 package preview exposed a false playback stop during
the saved 7.1 surround test. A controlled responsive 650 ms inventory delay
reproduced the timeout on the old virtual monitor. The fix separates its
500 ms polling interval from a one-second full inventory deadline, retaining
the consecutive timeout, target identity and cleanup checks. All nine route
and eleven service tests passed with optimized local clients on an isolated
Ubuntu 26.04 stack, including both saved surround cases and the five-second
startup ownership deadline.
[Failure and recovery evidence](research/2026-12-21-0.73.0-playback-monitor-recovery.md).

## Integrate the 0.73.0 candidate

Integrated the selected-model receiver pairing and removal-event handling,
hardware CI parallelization, camera control coverage and microphone startup
verification on the stable 0.72.0 source. The candidate uses service protocol
61. The integrated workspace passed 1,343 tests (73 ignored integration
contracts), strict Clippy and the native build. Four disposable kernel runs
verified modern and legacy pairing through the unprivileged service and CLI
on CachyOS and Ubuntu 22.04. Four desktop workflows completed 104 commands
and 91 requests without physical writes or retained private state.
[Candidate acceptance](research/2026-12-21-0.73.0-candidate-acceptance.md).
Hosted review, Rust CI and package verification still need to complete.

## Publish and verify 0.72.0

All six release package targets, staging, publication and hosted public-download
verification passed. Independently downloaded all nine assets and validated the
eight checksum payloads, byte-compared all nine public downloads and verified
the tag source commit. The public product page resolves all four package links
to the new stable version. The released AppImage completed four isolated
native desktop flows covering receiver removal, G-SHIFT, Catalogue and HDR,
with 82 commands and 53 requests. Physical acceptance remains open.
[Public release acceptance](research/2026-12-21-0.72.0-release-acceptance.md).

## Extend camera firmware inventory to MX Brio

REA confirmed the four-byte native getter's field order, while a measured
MX Brio snapshot identifies the Device Information selector and length. The
ordinary camera firmware helper now serves MX Brio and StreamCam. Seven
private UVC guests on two CachyOS kernels verified valid firmware versions,
non-symmetric version fields, preview continuity and rejection of unreadable
or incompatible values. No control writes were observed in the guest checks.
The MX Brio X11 and Wayland Device pages and the existing receiver/StreamCam
regression completed 53 commands and 33 requests. The workspace passed 1,343
tests (73 ignored integration contracts), strict Clippy and both native and
headless builds.
[Camera firmware evidence](research/2026-12-11-firmware-inventory.md#mx-brio-application-firmware).

## Complete MX Brio image sliders with measured protocol evidence

REA confirmed eight native registered-control wrappers for tint, exposure
compensation, vibrance and white balance compensation. The independent
physical register snapshot supplies each selector, one-byte layout and range.
The MX Brio helper now discovers and verifies all four controls alongside the
field-of-view menu. The extension descriptor parser checks the full selector
bitmap; missing or incompatible controls cannot fall through to a standard
V4L2 write. Both disposable CachyOS kernels verified all eight image writes
and restoration while preview remained active, including stale-value and
out-of-range rejection; incompatible-layout cases made zero image writes.
X11 and Wayland flows verified all four sliders, Save and Discard in 70
commands and 68 requests. All 1,342 workspace tests (73 ignored integration
contracts), strict Clippy and both builds passed.
[Reference and verification](research/2026-12-21-mx-brio-image-controls.md).

## Extend existing HDR and BRIO framing controls

Recovered G HUB camera definitions and independently reported model mappings
identify HDR on BRIO 4K Stream Edition, BRIO, Brio 501 and 505, MX Brio 705
and Reach, and field-of-view options on the MX Brio 705. The camera helper
uses the same binary standard HDR and validated extension pathways as the
existing models. Nine disposable kernel runs verified the additional HDR
models, C920 backlight label, stale writes and live preview. MX Brio 705
also verified both extension writes and restoration through UVC. The four
X11 and Wayland BRIO/StreamCam HDR scenarios completed 96 commands and 62
requests. The full workspace passed 1,340 tests (73 ignored integration
contracts), strict Clippy and both native and headless builds. No physical
camera was attached. [Camera coverage](research/2026-12-12-camera-image-processing.md#additional-brio-and-reach-model-coverage).

## Verify steady-noise differences and speech after startup

Replayed the earlier guarded stereo room-noise stimulus with Warm and Vintage
and AM, holding all factory parameters except maximum noise attenuation at
0 dB. The native reference completed 2,880 guarded calls. With zero attenuation,
the aligned Rust plugin matched all four preset/channel results within 0.025%
RMS. With the original attenuation, Logilux suppresses those backgrounds more
strongly. The startup regression now covers six digital-silence lengths up to
three seconds before generated fan noise and soft speech, requiring background
attenuation and sufficient onset projection. No processing parameters changed.
[Noise isolation evidence](research/2026-12-21-noise-preroll-isolation.md).

## Parallelize the native hardware verification

A hosted 0.72 candidate recorded 38 wheel workflows in one sequential block
from 11:34:55 to 11:53:42 UTC. Its later application-profile check failed while
locating a visible keyboard option. The pipeline now verifies racing, headset
and receiver scenarios on six independent suite/backend jobs, using the same
pinned executable and source-revision receipt as the other desktop jobs.
All 105 previously scheduled native commands retain their exact fixture files,
output identities and mode flags, including the X11-only missing battery-saver
case and the wired G522 variants. The matrix keeps both backend results when
a case fails, retains separate failure diagnostics, and is required by the
existing `linux` aggregate check. The remaining job steps preserve their
previous commands. Twelve representative invocations across every matrix
combination passed 311 UI commands and 196 requests on the built executable
with clean receipts.
The aggregate check also rejected simulated hardware failure, cancellation and
skipped results. The integration branch includes the current 0.72 candidate's
Catalogue readability, focused G-SHIFT text and G915 selector verification fixes.
The combined tree passed 1,339 workspace tests (73 ignored), strict Clippy and
the native build. Ten focused X11 and Wayland flows completed 226 commands and
119 requests, including the corrected Catalogue, G-SHIFT and Lua selectors.
[Hosted Rust CI](https://github.com/jonasthim/logilux/actions/runs/50804229798)
passed all six hardware jobs and the aggregate `linux` check. The racing
fixture steps took 606 seconds on X11 and 547 seconds on Wayland, compared
with the earlier sequential wheel block of 1,127 seconds. The X11 racing
job also spent 837 seconds installing dependencies, so the complete job
elapsed time was longer. [Hosted package checks](https://github.com/jonasthim/logilux/actions/runs/50804229654)
also passed.

## Keep sleeping receiver pairings and retire explicit removals

REA decoded the native receiver event branch that calls the accessory
removal handler for disconnection type 2. The current inventory keeps an
ordinary departure eligible for stored identity reads and lets a later
explicit removal supersede a previous ping or arrival. A new arrival on
that slot can establish its observed identity again. Automatic receiver
reads also retire the explicitly removed Gear child. The workspace passed
1,339 tests (73 ignored), strict Clippy and the native build. Four native
X11 and Wayland receiver inventory/removal flows passed 76 commands and
58 requests with clean receipts and no physical writes. The UHID fixture
models a slot removed during discovery, a sleeping device announced
before an ordinary disconnection, and a newly paired G305 that stops
responding to child pings. The exact modern fixture passed on CachyOS 7.3,
Debian 6.12, Ubuntu 6.8 and Ubuntu 5.15. Complete stored enumeration and
physical receiver acceptance remain open.
[Disconnection evidence](research/2026-12-21-modern-lightspeed-receiver-info.md#distinguish-accessory-removal-from-disconnection).

## Share the receiver pairing service with the terminal

The existing `pairing-start` command now obtains a model-bound approval
through the user-session service and follows the exact pairing job. Both
modern and legacy receivers use the existing capability selection, connection
checks and independent result verification. The terminal prints the available
model IDs before a required selection, displays its activation instruction
when the window opens, and waits for cancellation or the verified result.
It returns the new slot JSON after success and an error after wrong-device
or uncertain results. The direct register mutation entry point was removed.
The workspace passed 1,339 tests (73 ignored), strict Clippy and the native
build. The headless check passes without the previous unused desktop
sleep-control warning. Both legacy and modern UHID fixtures passed on
CachyOS 7.3, Debian 6.12, Ubuntu 6.8 and Ubuntu 5.15. The terminal starts the
service from an idle state, verifies signal cancellation and matching or
wrong-device results, and rejects unavailable models and repeated attempts
on an occupied receiver. Physical receiver acceptance remains open. Wire
protocol 61 carries these existing service operations.
[Pairing command evidence](research/2026-12-12-lightspeed-pairing-reference.md#pairing-command-through-the-service).

## Selected-model pairing on legacy receivers

The receiver device page uses the recovered model compatibility filter on
verified empty legacy LIGHTSPEED receivers as well as modern receivers.
The confirmation shows the selected model and activation steps, and the
service requires the exact one-use choice before opening the window. It
checks the stored wireless PID and device type after pairing. A mismatch
leaves the actual stored device available through Refresh pairings.
The restricted G305 receiver and wrong-device fixtures passed alongside
existing guarded removal and modern pairing on CachyOS 7.3, Debian 6.12,
Ubuntu 6.8 and Ubuntu 5.15. The workspace passed 1,339 tests (73 ignored),
strict Clippy and the native build. The new selected-model X11 and Wayland
flows completed 50 commands and 48 requests with clean receipts. IPC 61
carries the extended approval semantics. Physical acceptance remains open.
[Legacy pairing evidence](research/2026-12-12-lightspeed-pairing-reference.md#selected-model-legacy-pairing).

## Complete available pairing descriptors and POWERPLAY compatibility

Reading the plaintext model definitions alongside the decoded capsules adds
16 exact pairing descriptors to the previous 21, including the original
G915, G305, G613, G703 and PRO wireless models. The Catalogue now shows the
required receiver USB ID and declared POWERPLAY compatibility where present.
REA corroborates the hybrid-family, restricted receiver PID and chargepad
capability filters. The modern pairing service offers only the G305 on c53f,
only the G613 on c53d, fifteen matching mice on eligible LS2 keyboards and
seventeen declared compatible models on a modern POWERPLAY receiver. The
standard c54d 2 kHz candidate list remains six. Both modern and legacy
POWERPLAY confirmation show the original-receiver disconnection step.
Four disposable Linux kernel guests verified the exact candidate sets and
rejected incompatible choices before the open command. The workspace passed
1,338 tests (73 ignored), strict Clippy and the native build. Eight X11 and
Wayland flows completed 170 commands and 101 requests with clean receipts.
Physical verification and complete stored enumeration remain open.
[Pairing descriptor evidence](research/2026-12-21-modern-lightspeed-receiver-info.md#complete-plaintext-and-decoded-pairing-descriptors).

## Recover modern receiver compatibility filtering

The REA native receiver-to-model query and protobuf serialization trace show
how the standard compatibility filter uses the receiver's 2 kHz requirement
and the model's wireless capability. The Catalogue now records the two
receiver requirements and seven model declarations. c54d offers six
matching LS2 mice and c54f offers the LSX PRO X3 SUPERSTRIKE. Eligible LS2
keyboard receivers offer thirteen matching mice using the native family and
role checks. Four disposable kernel guests verified the exact choices and
rejected an incompatible c54d request before opening. The emulated G305 X
was observed after pairing. The workspace passed 1,337 tests (73 ignored),
strict Clippy and the native build. Native X11 and Wayland flows completed 40
commands and 35 requests with clean receipts. Physical pairing, additional
receiver families and complete stored inventory remain open.
[Compatibility evidence](research/2026-12-21-modern-lightspeed-receiver-info.md#native-receiver-target-filter).

## Open guarded modern LIGHTSPEED pairing windows

The Device page offers candidate mouse or keyboard models on eligible LS2 and
LSX receivers and supported second-device targets on eligible LS2 keyboards.
It displays the exact model activation action, checks the observed receiver
and identities, opens the corresponding native function 2 command and
requests a confirmed close. Selected-device success requires a matching
wireless PID and device type in the follow-up observed inventory and matching
previously observed identities. The durable journal retires ambiguous command
IDs and separates the cleanup close from the missing open acknowledgement.
The workspace passed 1,337 tests (73 ignored), formatting, strict Clippy and
the native build. Four emulated receiver kernel guests verified both methods,
cancellation, lost acknowledgements, explicit close and wrong-target rejection.
Four native desktop flows on X11 and Wayland completed 102 commands and 92
requests without fixture errors or physical writes. A later guest fixture
reproduced premature closure when a delayed closed event followed the new
open acknowledgement but preceded the new open notification. The closed
event now requires an observed open notification, while missing notifications
retain the bounded wait and cancellation. The full vendor
compatibility query, complete stored inventory and physical pairing remain
open. [Modern pairing evidence](research/2026-12-21-modern-lightspeed-receiver-info.md#guarded-standard-and-dual-pairing-windows).

## Improve Catalogue result-count readability

The hosted native settings workflow captured all ten receiver entries and the
correct result count, but its OCR read the small uppercase number incorrectly.
The Catalogue now renders result counts as high-contrast proportional body
text, including singular counts. The hosted G-SHIFT recovery fixture on the
pairing-target stack also captured the correct two-line notice while full-frame
OCR interleaved adjacent table text. The assertion now reads both message
lines in focused regions and retains its exact recovery and RPC checks.
The OCR harness joins the focused text with normalized whitespace, including
when a phrase crosses two lines.
The hosted gaming-key fixture also captured the visible G915 option in its
open selector while full-frame text recognition missed the model. The two
Lua profile fixtures now locate the menu option within its rendered bounds
and retain the exact keyboard identity and save-count assertions. The
checksum-verified hosted executable from the 0.72 candidate tree passed both
fixtures on X11 and Wayland (88 commands, 58 requests).
The 1,334-test workspace (73 ignored), strict Clippy and native build passed.
The Catalogue, window sizing, keyboard navigation and G-SHIFT recovery
fixtures passed on the supported desktop backends. Screenshots use the
synthetic fixture state.

## Preserve the live de-popper and de-esser history

Repeated guarded mono and stereo reference runs verified all twelve scalar
controls individually and both bands together. The measured 50 ms center and
width transition updates the Rust filters on a fixed internal 256-frame
cadence, retaining their channel histories, shared gain and delayed PCM.
The aligned Rust LADSPA replay measured initial 128-frame RMS errors below
2.40e-7 for the low band, 1.88e-9 for the high band and 1.18e-7 for the combined
edit. The largest low-band error over six later intervals was 6.71e-5.
Changes to the enabled bands continue to use verified graph replacement.
The workspace passed 1,276 tests (73 ignored), formatting and strict Clippy.
Private native helper and explicit graph receipt tests passed on PipeWire
1.6.12 and 1.6.2. Each scalar change advanced the active receipt on the same
input and recorder. The full regular-input service fixture measured
37% and 50% of the previous broadband RMS with continuous PCM at 44.1 kHz
mono and 48 kHz stereo, respectively. The version 8 policy passed late loading and the 0.68.0 service
replacement. Seven private sessions retained defaults and disabled hardware
monitors.
[Live band cleanup evidence](research/2026-12-20-live-band-cleanup.md).

## Preserve the live microphone gate and compressor history

Repeated guarded mono and stereo reference runs verified all eleven scalar
controls individually and in combined edits. The independent Rust stages
retain the held gate gain, hold counter, peak history, gain envelopes and
buffered PCM across compatible updates. The aligned Rust LADSPA replay
measured RMS errors below 7.06e-9 for isolated gate, 6.05e-9 for isolated
compressor and 1.51e-9 for the combined-stage edit. Changes to stage enable
flags continue to use verified graph replacement.
The workspace passed 1,274 tests (73 ignored), formatting and strict Clippy.
Private native helper and explicit graph receipt tests passed on PipeWire
1.6.12 and 1.6.2. Each scalar change advanced the active receipt without
reactivation on the same input and recorder. The regular-input service
fixture measured the expected gain increase with continuous PCM at 44.1 kHz
mono and 48 kHz stereo. The version 7 policy passed late loading and the
0.68.0 service replacement. All seven private sessions retained system
defaults and disabled hardware monitors.
[Live gate and compressor evidence](research/2026-12-20-live-gating.md).

## Preserve the live microphone limiter history

Repeated guarded mono and stereo reference runs verified attack, release,
and boost edits while retaining the delayed signal. The independent Rust
limiter updates its envelope coefficients and gain target without discarding
peak history, gain state, the delay ring or a partially buffered stream
block. The aligned Rust LADSPA replay measured errors below 1.39e-8
normalized PCM RMS across the bounded reference edits, compared with up to
0.1022 when resetting the Rust processor at the same edit. Enabled-stage
updates retain the original graph and linked-profile processor; enabling
or disabling the limiter continues to use verified graph replacement.
The workspace passed 1,273 tests (73 ignored), formatting and strict Clippy.
Private native helper and explicit graph receipt tests passed on PipeWire
1.6.12 and 1.6.2. The same source and recorder remained connected, and each
scalar change advanced the active receipt without reactivation. The version
6 microphone policy also passed late loading and 0.68.0 service replacement. The
full regular-input service fixture measured a twofold RMS increase from the
saved +6 dB limiter boost at 44.1 kHz mono and 48 kHz stereo, with continuous
PCM and the same lease across the edit.
[Live limiter evidence](research/2026-12-20-live-limiter.md).

## Preserve the remaining live microphone noise controls

Two independently repeated guarded native runs completed 3,840 calls per
mono and stereo layout. Sensitivity and bias edits changed the output while
preserving buffered audio. Aligned Rust LADSPA replay measured errors below
2.46e-8 normalized PCM RMS in the isolated sensitivity and bias cases. The
live release edit left the measured capture
unchanged despite successful readback. The independent Linux reducer keeps
its existing gain-recovery release setting and now updates all four scalar
controls without discarding its estimator, envelopes, overlap or PCM.
Enabling or disabling the noise stage continues to use graph replacement.
The workspace passed 1,271 tests (73 ignored), formatting and strict Clippy.
The native helper and explicit DSP graph fixtures passed on both PipeWire
1.6.12 and 1.6.2. Each scalar change advanced the active receipt without
reactivating the processor, and the same recorder and source remained.
Late policy loading verified markers through version 5 and duplicate-owner
rejection. The full regular-input service regression and the published
0.68.0-to-candidate upgrade also passed. All seven private sessions retained
their defaults and ran without hardware monitors.
[Live noise controls evidence](research/2026-12-20-live-noise-controls.md).

## Preserve the microphone high-pass history and wet/dry transitions

Two independently repeated guarded native runs completed 384 calls per mono
and stereo layout, plus repeated 192-call dry-cycle probes. The measurements
confirm 256-frame cutoff interpolation, a 50 ms default wet/dry transition,
and cleared filter history after a fully dry interval. The actual Rust
LADSPA replay with the isolated high-pass matched the measured native
cutoff edit exactly, with maximum enable/disable error of 2.40e-6 normalized
PCM in the stereo disable case. The regular 48 kHz input and native-rate
fallback can transition through the fully dry boundary. Resampled direct
graphs retain verified replacement at that boundary, preserving dry PCM.

The full workspace passed 1,269 tests (73 ignored), formatting and strict
Clippy. The direct full-service fixture checked saved high-pass settings on
44.1 kHz mono and 48 kHz stereo along with the prior noise and EQ edits.
The retained recorder verified high-pass low-band attenuation and restoration
of dry broadband and low-band RMS at both rates.
Separate receipt and native helper fixtures passed on PipeWire 1.6.12 and
1.6.2, with a single receipt reader per live high-pass change, no extra DSP
activation, and the same recorder and source. Late policy loading passed.
All six private sessions used zero hardware devices and unchanged
defaults. The microphone policy marker is version 4. Physical speech and
complete vendor cleanup-chain equivalence remain open.
[Live high-pass evidence](research/2026-12-20-live-highpass.md).

## Preserve the microphone EQ history during live edits

Two independent standalone native measurements produced matching 192-call
receipts for mono and stereo. A no-op edit was byte-identical throughout.
The Rust EQ reconstructs its transposed filter state from the previous input
and output samples using the new coefficients. The offline Rust LADSPA replay
reduced the first 256 frames’ RMS error against the native live edit to
approximately 5–13% of the reset error for gain-only and combined frequency,
gain and Q changes. Compatible edits keep the other cleanup stages and
resampler state, including combined EQ and attenuation changes.

The integrated workspace passed 1,264 tests (73 ignored), formatting and strict
Clippy, including the stereo overload regression. Regular-input service recordings at 44.1 kHz mono and 48 kHz stereo
showed the saved EQ changes without a silent interval across the update.
Five further private sessions verified live receipt controls, the native
helper without graph reactivation on PipeWire 1.6.2 and 1.6.12, and late
policy loading. All successful sessions preserved the original source and
system defaults with zero hardware devices. The policy advertises microphone
version 3. Physical speech and complete live-parameter equivalence remain open.
[Live microphone EQ evidence](research/2026-12-20-live-voice-eq.md).

## Preserve the live microphone noise-reduction history

Two independent guarded native runs produced matching 3,584-call receipts.
An attenuation-only update retained the buffered signal, while reconstructing
the processor produced an approximately 27 ms history difference. Logilux
now changes the reduction depth in the running processor and reports the
accepted controls through the existing graph receipt. The regular-input
helper verifies the scalar update and retains the graph-replacement and
rollback path for incompatible or unconfirmed updates. Compatible linked
profile switches also retain the existing processor.

The workspace passed 1,261 tests (73 ignored), formatting and strict Clippy.
Private service recordings at 44.1 kHz mono and 48 kHz stereo showed reduced
noise without a silent interval across the edit, and retained the setting
when the same input was reopened. A private DSP receipt fixture confirmed a
live edit after its mapping server closed and rejected ownerless reactivation.
The late-loading policy fixture retained the recorder, source and defaults
and rejected duplicate owners. The DSP receipt and native helper also
verified a live update on Ubuntu PipeWire 1.6.2 through the existing input
with no additional processor activation. Native audio policy now advertises microphone
version 2 so older loaded components are detected. The updated component
also advertises version 1 for the published helper during a package upgrade. The
private 0.68.0-to-candidate service replacement and late-loading policy
checks passed with the original synthetic source, recorder and defaults. Full live equivalence for
other effects and physical speech remain open.
[Live attenuation evidence](research/2026-12-20-live-noise-attenuation.md).

## Implement measured stereo presentation modes

Stereo profiles store Off, Super Stereo Front, Super Stereo Wide and Traditional. Two independent 80-case tone measurements established steady-state reference balances. Front and Wide use SADIE-II speaker-position convolution with near/far gain fits, and Traditional uses independent octave EQ voicing without cross-channel mixing. The regular headset output has a two-channel LADSPA graph with mode readback; the fallback route uses the same Rust renderer. Mode changes fade smoothly and preserve the running output. The renderer bounds finite overloads in convolution history and during active presentation, including transitions from sample-transparent Off. The private direct fixture reads PCM from an associated pipe sink after the output filter, and the fallback fixture verifies PCM through an associated null-sink monitor. A hosted Ubuntu 22.04 check exposed the legacy pipe sink’s missing association properties. An isolated Ubuntu 22.04 probe confirmed the pipe sink drops those properties while the null sink retains them, and the corrected fallback fixture passed on PipeWire 1.6.12. The final workspace passed 1,259 tests (73 ignored), formatting and strict Clippy. Five private sessions verified live stereo selection, stereo policy recovery with the last acknowledged mode, and unchanged 5.1/7.1 live surround controls and 5.1 policy recovery. The multichannel helper retains its surround-only control frame. Every session passed with unchanged defaults and zero hardware devices. X11 and Wayland workflows completed 76 commands and 43 requests with no errors, physical writes or retained fixture state. Physical listening and complete vendor processing equivalence remain open.
[Stereo mode evidence](research/2026-12-20-pro-x2-room-and-stereo-modes.md#stereo-presentation-frequency-measurements).

## Implement measured surround room balances

The full integrated workspace passed 1,254 tests (71 ignored), formatting and Clippy. Four additional private audio sessions measured linked Gaming → Sports → Gaming with identical EQ and speaker levels on the same export, and verified the applied Sports center level after 5.1 and 7.1 policy restarts and all six supported graph rates on the regular output. The schema-16 fixture explicitly omits the room field. All four sessions retained system defaults and used zero hardware devices.

Profiles store Gaming, Entertainment and Sports room choices. Gaming
preserves the existing renderer and the other choices apply symmetric
input-balance ratios from the measured PRO X 2 room matrix. The direct
headset graph and exported multichannel route use the same Rust
renderer. The workspace passed 1,251 tests (71 ignored), formatting and strict Clippy. Six private audio sessions measured saved startup, Sports center emphasis, live room transitions, independent levels and policy recovery. Four native X11 and Wayland workflows completed 164 commands and 93 requests with no errors, physical writes or retained state. Stereo presentation and complete vendor processing equivalence remain open.
[Room and stereo evidence](research/2026-12-20-pro-x2-room-and-stereo-modes.md).

## Measure PRO X 2 room and stereo presets

REA resolved the name table and the integer Windows setting reader for
the three HX2E rooms and four stereo modes. Two private all-slot,
two-amplitude impulse runs produced matching 100-case receipts. The
Entertainment mode reduces the front pair relative to Gaming and raises
the surround pair; Sports adds center emphasis. Stereo Front, Wide and
Traditional also have distinct cross-ear responses. The measurements
establish a comparative target for the independent renderer.
[Room and stereo evidence](research/2026-12-20-pro-x2-room-and-stereo-modes.md).

## Add independent surround speaker levels

Profiles now carry separate speaker levels alongside the playback EQ.
Both the multichannel export and direct headset graph implement the mixer,
and the desktop edits and saves the levels using the running profile's
revision flow. The SADIE renderer impulse fixture and LADSPA live-change
fixture verify the independent channel scale. The full workspace passed 1,248 tests (71 ignored), the added profile regression passed separately, and formatting and strict Clippy passed. Six private audio sessions verified startup and live speaker levels, independent channel amplitudes, side-channel 5.1, rate changes and recovery over a WirePlumber restart. Six X11 and Wayland workflows completed 210 commands and 114 requests without errors, physical writes or retained state. The integrated workspace with the later wheel review fixes passed 1,250 tests (71 ignored), formatting and Clippy. Physical surround listening
and vendor processing equivalence remain open.
[Speaker-level evidence](research/2026-12-20-surround-speaker-levels.md).

## Show direct-drive wheel firmware versions

Firmware availability and reads now share the same unique-attribute discovery across currently bound interfaces. Regression fixtures cover a competing firmware interface without steering range and desktop report retirement on attribute replacement or removal while the device epoch stays unchanged. Both targeted Rust regressions passed. After integrating the pedal and accessory review changes, the workspace passed 1,251 tests (71 ignored), formatting and Clippy.

The firmware parser also accepts the driver's numeric version when the component name is empty, while retaining validation of trailing spaces and malformed output. Complete reports must also contain the driver's fixed hexadecimal component-version pattern. The integrated workspace passed 1,248 tests (71 ignored), formatting and Clippy. The integrated workspace passed 1,247 tests (71 ignored), formatting and Clippy.

The bound RS50 and G PRO driver exposes main and motor firmware versions on a read-only identity attribute. The Device panel and CLI share a connection-bound read, preserve the driver’s exact version text, reject ambiguous and malformed reports, and report a missing motor or base independently. Existing raw HID++ reporting remains available when the driver attribute is absent. The workspace passed 1,245 tests (71 ignored), formatting and Clippy. X11 and Wayland fixtures completed 28 commands and 12 requests, exercising initial reads, refresh and a partial second wheel response without errors or physical writes. The integrated 0.69.0 development build passed 1,247 tests (71 ignored), formatting and Clippy. Four further native firmware flows completed 86 commands and 44 requests, including the existing headset/camera failure and refresh scenarios, without errors, physical writes or retained fixture state. Physical wheel firmware acceptance and installation remain open. [Wheel firmware evidence](research/2026-12-20-wheel-tuning.md#direct-drive-wheel-firmware-versions).

## Adjust driver-supported racing accessory mode controls

The hosted X11 screenshot confirmed the restored 50% handbrake sensitivity and successful driver receipt. OCR omitted the space after the colon. The fixture accepts both observed spellings while preserving the exact percentage, curve and edit assertions. The corrected X11 and Wayland workflows completed 118 commands and 55 requests without errors, physical writes or retained fixture state.

Periodic wheel input and combined-pedal mode polling now defer to the pending accessory read, keeping other foreground actions available. The 1,247 workspace tests and an additional visible-input regression passed, together with formatting and Clippy. X11 and Wayland accessory workflows passed without errors, physical writes or retained fixture state.

Compatible direct-drive wheels report attached accessories and the RS Shifter
& Handbrake's physical switch mode. The Device page reads the active mode
automatically, refreshes visible idle settings and exposes sequential or
digital actuation and analog sensitivity through the documented driver
attributes. Apply checks the exact mode and returns driver-reported actuation
or curve count. The workspace passed 1,242 tests (71 ignored), formatting
and Clippy. Four native accessory and pedal-curve workflows completed 164
commands and 79 requests without errors, physical writes or retained fixture
state. After disabling value edits during pending Apply and integrating the asynchronous pedal-read fixes, the workspace passed 1,243 tests (71 ignored), formatting and Clippy. Two further native accessory workflows completed 98 commands and 48 requests, including a held write that rejects a second edit before the driver reply. A further review deferred accessory reads through the shared wheel worker, preserved unrelated actions during an automatic read and verified the retry sequence before other axis reads. The integrated workspace passed 1,245 tests (71 ignored), formatting and Clippy. X11 and Wayland fixtures completed 118 commands and 54 requests, including a held accessory poll with a queued steering-range adjustment and a busy reply; both confirmed normal operation without errors or physical writes. Physical motion, both sequential bands and persistent curve content remain open. [Accessory evidence](research/2026-12-20-wheel-tuning.md#racing-accessory-mode-and-actuation).

The shared accessory and pedal read worker now retains expired reads until driver completion. Accessory reads also back off when inventory invalidates a reply. The integrated workspace passed 1,245 tests (71 ignored), formatting and Clippy.

Accessory timeouts now carry the same explicit possible-write outcome and refresh guidance as pedal timeouts. The controller restores independent application settings before waiting for a shared wheel read. The integrated workspace passed 1,246 tests (71 ignored), formatting and Clippy.

## Publish 0.69.0 and verify the delivered AppImage

All six hosted package targets, staging, publication and public download
verification passed. Independently downloaded all nine public files and
checked their bytes and eight payload hashes. The product page links select
0.69.0. Its exact AppImage completed six private native desktop workflows
(250 commands and 158 requests) for wheel RGB, onboard and combined pedal
controls. Physical wheel acceptance remains open.
[0.69.0 release acceptance](research/2026-12-20-0.69.0-release-acceptance.md).

## Adjust direct-drive pedal response curves

The controller leaves steering-range work due while the shared wheel worker is busy and processes independent settings immediately. The desktop pauses periodic wheel-input polling during automatic pedal reads and clears a matching write warning on refresh. Apply feedback describes the observed point count without implying generator identity. The corrected workspace passed 1,243 tests (71 ignored), formatting and Clippy. X11 and Wayland fixtures passed 96 commands and 33 requests without errors, physical writes or retained state.

Compatible desktop-mode wheels read each available pedal axis automatically.
The sensitivity and deadzone generators are alternative actions on the same
reported device curve. Apply validates the exact axis, attribute and baseline,
replaces that curve even if its requested slider matches the driver's cache,
and verifies the reported slider and live point count. The tests cover the
built-in reset, invalid bounds, stale selection and per-axis isolation. Review
fixes preserve selected-tab drafts and individual read-only values, clear old
confirmations before Apply, report topology-invalidated writes and retry busy
automatic reads with capped backoff. The controls have accessible labels. The
full workspace passed 1,238 tests (71 ignored), formatting and Clippy. The
initial four native workflows completed 118 commands and 103 requests. The
reviewed X11 and Wayland pedal-curve fixtures additionally completed 80
commands and 33 requests, including a busy-axis retry, unchanged selected-tab
drafts and a held write without a stale confirmation. All completed without
errors, physical writes or retained fixture state. A subsequent review separated automatic reads from foreground actions, deferred socket replies while the shared wheel worker executes, distinguished pre-dispatch topology rejection from uncertain writes, and scoped the pedal widgets by connection and axis. The socket fixture verifies that a snapshot can be served and another axis receives a busy reply while the initial read awaits delivery. The subsequent workspace passed 1,239 tests (71 ignored), and two native fixtures completed 80 commands and 33 requests without errors. Final Clippy passed after explicitly naming the accessible Apply actions. A further review now retains read ownership through result delivery, releases it before the socket reply, waits for pending reads before restoring application-controlled steering ranges, retries topology-invalidated reads and prevents refresh from repopulating a cleared cache with an older reply. RGB color-only edits skip the redundant direction setter, and both RGB actions have fresh confirmations and labelled controls. The exact workspace passed 1,241 tests (71 ignored), including a shutdown restoration fixture and stale topology reply regression, formatting and Clippy. Four further native pedal and RGB workflows completed 178 commands and 68 requests, including a held automatic read with Refresh wheel disabled and a held RGB Apply without a previous confirmation. All completed without errors, physical writes or retained fixture state. Physical travel and stored-curve equivalence remain open. [Pedal response evidence](research/2026-12-20-wheel-tuning.md#desktop-pedal-response-curves).

The later review retains expired read ownership until driver completion, waits within the steering-range restoration budget when necessary, and releases script-owned input before restoring profiles. The desktop backs off topology-invalidated reads and explains when the driver cannot expose pedal curves. The regression fixture holds a read past its client deadline and confirms that a subsequent driver completion permits the range restoration. The revised workspace passed all 1,241 tests (71 ignored), formatting and Clippy.

The controller now restores independent device settings before attempting a steering-range recovery that may wait for a busy wheel worker. The pedal curve write timeout explicitly reports possible changes and names Refresh wheel. A regression test with a wheel ordered before a mouse confirms that the mouse restoration runs first. The revised workspace passed 1,242 tests (71 ignored), formatting and Clippy.

Automatic wheel input sampling now yields to a pending pedal read so foreground Apply stays available. A successful observed read clears only its associated pedal warning. Profile-linked range actions remain due while the shared wheel worker is busy, allowing other controls to run and the range to apply as soon as the worker returns; receipts describe the cached values and point count.

## Merge the verified wheel and CI improvements for 0.69.0

The native onboard filter, steering centre calibration, combined pedal mode,
wheel lighting selection, custom RGB slot editor and both CI reliability
changes (#435–#441) merged after their exact hosted Rust, desktop and all six
package checks passed. The paced microphone fixture also passed the hosted
Arch package check. Version 0.69.0 contains the merged Lua scripting, racing
wheel and CI work and uses IPC 51 with profile schema 15. The following pedal
curve and accessory controls are being validated in separate changes.
Physical wheel, keyboard and mouse acceptance remains open.

## Edit the RS50 custom RGB slot configuration

The active desktop RS50 custom slot exposes its name, direction and ten LED
colors. Name and pattern edits use separate guarded Apply actions. Pattern
Apply writes an explicit direction, checks the intermediate cache and writes
all ten explicit colors. Slot changes or an interrupted write stop the
operation and require a refresh. The editor supports swatches and exact RGB
hexadecimal values. The workspace passed 1,232 tests (71 ignored), formatting
and Clippy. The updated stale-attribute unit case passed. Four native RGB and
lighting regression workflows completed 192 commands and 76 requests on X11
and Wayland without errors, physical writes or retained fixture state.
Physical LED response and persistent firmware readback remain open. [Custom RGB slot evidence](research/2026-12-20-wheel-tuning.md#custom-rgb-slot-configuration).

## Select direct-drive wheel lighting brightness and effects

The Device page exposes global LED brightness for the documented direct-drive
control and stored effects for recognized RS50 LIGHTSYNC wheels. Desktop mode
can choose a built-in animation or a custom RGB slot; native RS50 onboard
profiles have explicit slot-bound brightness and animation changes. The
custom selector resolves the effect-5 alias, uses the driver slot action for
Custom 1 and direct effect selection for Custom 2–5, and checks matching driver
readback. The full workspace passed 1,229 tests (71 ignored), formatting and
Clippy. Six native lighting, combined-pedal and onboard-tuning workflows
passed on X11 and Wayland with 290 commands and 172 requests, no errors or
physical writes, and no retained fixture state. Physical light response and
persistent firmware acceptance remain open. [Wheel lighting evidence](research/2026-12-20-wheel-tuning.md#wheel-lighting-brightness-and-effects).

## Merge wheel slot naming and onboard adjustments

Pull requests #432, #433 and #434 completed the hosted Rust, native desktop and
all six package target checks. They merged in that order. The wheel profile
selector and naming, native RS50 brake force and independent onboard tuning
are now on main. Physical RS50 and G PRO acceptance remains open.

## Edit the direct-drive combined-pedal setting

Supported RS50 and G PRO drivers expose a desktop-mode accelerator/brake
Boolean read from live hardware. The Device page automatically reads it and
uses explicit Apply with a live baseline and readback. Input sampling uses a
short-lived observed mode, refreshed periodically while the panel is visible,
to avoid presenting a combined axis as an independent pedal. Read-only refreshes retry a transient failed mode read while the input panel is visible. Six native workflows on X11 and Wayland passed 162 commands and 171 requests. The workspace passed 1,226 tests (71 ignored), formatting and Clippy. The updated retry fixtures additionally passed 52 commands and 81 requests, and the full workspace passed again. Physical pedal
acceptance remains open. [Combined pedal evidence](research/2026-12-20-wheel-tuning.md#direct-drive-combined-pedals).

## Calibrate a supported direct-drive wheel centre

The Device page offers a separately confirmed, connection-bound calibration
for the documented `wheel_calibrate_here` driver action. The service rejects
ambiguous, stale or expired requests and an active application range owner. It
reports driver acceptance without claiming independent stored-centre readback.
The input panel supports steering and buttons in reported onboard slots, checks
slot continuity during sampling, and withholds unknown onboard pedal modes.
The workspace passed 1,220 tests (71 ignored), formatting and Clippy; the additional hotplug regression passed separately. Six native calibration, wheel-input and onboard-tuning workflows passed 220 commands and 147 requests without errors, physical writes or retained fixture state. Physical calibration remains open. [Centre calibration evidence](research/2026-12-20-wheel-tuning.md#steering-centre-calibration).

## Edit both native RS50 onboard filter values

The paired editor binds the reported slot and both cached level and automatic
mode readings. The service explicitly selects the slot, sets automatic mode,
checks its cached value, then sets the explicit level and verifies the pair.
The pinned Linux driver exposes two non-atomic commands. A failed operation may
have applied part of the change and prompts a refresh. Physical acceptance and
firmware persistence remain open. The full workspace passed 1,215 tests (71 ignored), formatting and Clippy. Focused regressions confirm paired editing is withheld for identical or contradictory interface readings and check ordered writes, automatic-cache mismatch, slot change and partial level-write failure. Both native backends completed 122 commands and 45 requests without errors or physical writes. [Onboard filter evidence](research/2026-12-20-wheel-tuning.md#native-onboard-filter-pair).

The wheel desktop strength, filter and mode-selection changes were merged in
#428, #429 and #430. The exact #428 package run initially failed the Arch audio
ratio check, then passed all six package targets on its second attempt without
changing the audio assertion. The #432 slot-rename native fixture now uses the
stable field label to open the existing selector after the hosted OCR printed
`Slot 1-` instead of `Slot 1`. The private X11 and Wayland runs both confirmed
the exact slot name request.

## Adjust independent native RS50 onboard wheel settings

The Device page supports native RS50 steering range, force feedback strength,
damping and TRUEFORCE on the selected onboard slot. Each Apply explicitly selects
the intended slot, applies the absolute setting, and checks the reported driver
state. Both range and tuning edit widgets are scoped to their observed slot,
attribute and baseline. Application-linked range control remains desktop-only;
returning the wheel to desktop mode can recover an application range owner after
an external mode change. Independent onboard filter writes were withheld until
the paired editor was implemented. The workspace
passed 1,215 tests (71 ignored), formatting and Clippy. Eight native fixture
runs completed 326 commands and 115 service requests without errors, physical
writes or retained fixture state. Physical acceptance,
firmware persistence and onboard lighting remain open.
[Native onboard tuning verification](research/2026-12-20-wheel-tuning.md#native-onboard-range-and-tuning).

## Bound hosted Ubuntu dependency acquisition

A hosted wheel-filter CI job remained in dependency installation for over 29
minutes without available live logs. The Rust and release workflows now share
the Ubuntu package acquisition helper, with a 15-minute APT step limit,
30-second HTTP/HTTPS timeouts and bounded retries. The helper refreshes signed
indexes when acquisition fails and performs final installation once. The
original job eventually completed the Rust build and tests after 40 minutes;
the precise reason for the dependency delay remains unconfirmed. The packaging suite
passed 15 tests (one skipped), including simulated hosted download failure and
recovery. All seven hosted dependency steps passed YAML and shell syntax checks.

## Pace the private microphone fixture at its advertised rate

An Arch package check reported a microphone effect ratio of 2.171, exceeding
its 1.85–2.10 bounds. Five unpaced local runs produced 3,032 FIFO overrun or
resynchronization warnings and one separate clock-switch failure. Pacing the
synthetic source at 48 kHz eliminated those warnings in five repeat policy runs,
all of which passed the original tolerances. The measured microphone baseline
was 5656.40 RMS in each run, and the gain ratios were 1.99516–1.99519. The
private direct-graph test also passed. All sessions preserved host defaults and
removed their owned servers. This verifies improved fixture behavior; the
original hosted failure's exact cause remains unconfirmed.

## Adjust native RS50 onboard brake force

The Device page displays the last driver-reported brake threshold in desktop
mode and edits the active onboard slot when supported by the native RS50
firmware. Each adjustment binds the writable attribute, reported slot and cached value,
explicitly reselects the requested slot, and confirms the driver cache. The
driver cannot guarantee atomic targeting after a concurrent hardware-menu change. A slot switch invalidates an existing draft even
when the new slot reports the same value. Compatibility firmware does not expose
a functional setter. The workspace passed 1,214 tests (71 ignored), formatting
and Clippy. Eight native fixture runs completed 248 commands and 98 requests
without errors, physical writes or retained fixture state. Physical pedal-force
verification and additional onboard controls remain open.
[Brake force verification](research/2026-12-20-wheel-tuning.md#onboard-brake-force).

## Rename direct-drive onboard wheel slots

The direct-drive Device page can rename any onboard slot with a known driver
name and observed write access. Name writes target the explicit slot and keep
the operating mode independent. The guarded worker confirms the resulting
name, refuses stale baselines and replaced attributes, and honors the request
deadline. The RS50 path uses the documented uppercase nine-character format.
The profile selector also preserves its other drafts on a definite rejection.
The workspace passed 1,213 Rust tests (71 ignored), formatting and Clippy.
Six native X11 and Wayland flows completed 122 commands and 110 requests
without errors, physical writes or retained fixture state. Physical acceptance
and onboard tuning values remain open.
[Wheel name verification](research/2026-12-20-wheel-tuning.md#onboard-slot-naming).

## Select the direct-drive wheel profile

The Device page displays the driver's desktop mode or selected onboard slot,
reads available slot names through the serialized wheel worker, and supports
explicit slot selection with connection-bound readback of slot and mode.
Automatic application-range ownership prevents manual slot changes. Desktop
range and tuning become read-only in onboard mode; mode changes retire the
associated edit drafts. A definite pre-write rejection preserves unrelated
drafts; a desktop regression verifies both rejection and confirmation. Both native backends completed 19 commands with two
verified slot changes and two name reads per run. Previous tuning and filter
fixtures also passed, for 196 total commands across six runs. The workspace
passed 1,195 tests (71 ignored), formatting and Clippy. Physical acceptance
and onboard name editing remain open.
[Wheel profile verification](research/2026-12-20-wheel-tuning.md#onboard-profile-selection).

## Direct-drive force feedback filter

The wheel Device page adds the driver's 1–15 force feedback filter level and
an independent automatic filter toggle on the native RS50 path. Both use the
existing connection-bound adjustment worker and verify the corresponding driver
readback. The level remains editable while automatic mode is enabled because
the driver preserves the automatic flag during an explicit level change.
Compatibility firmware exposes only the level. Generated sysfs tests cover
invalid values, independent edits, model scoping and desktop-mode restrictions.
Both native backends completed 37 commands and four tuning requests with zero
physical writes. The workspace passed 1,193 tests (71 ignored), formatting
and Clippy.
[Filter verification](research/2026-12-20-wheel-tuning.md#force-feedback-filter).

## Driver-advertised wheel tuning controls

Compatible wheel drivers expose force feedback strength, damping, TRUEFORCE and
native RS50 steering sensitivity through verified driver attributes. Each adjustment
retains its own observed connection and baseline. The service checks the driver
and exact file before writing, confirms readback, and refuses percentage writes
outside the wheel's verified desktop mode. Generated fixtures verify raw and
percentage gain, alias preference, unsupported and ambiguous interfaces,
replaced attributes and the service response. Both native backends completed
42 commands with four tuning requests, zero profile saves or physical writes,
and preserved the separate damping draft through a queued Apply. Existing
range, pedal and centering fixtures passed on both backends. The final
workspace passed 1,192 tests (71 ignored), formatting and Clippy. Physical
acceptance remains open.
[Wheel tuning verification](research/2026-12-20-wheel-tuning.md).

## Publish and verify Logilux 0.68.0

The stable release workflow completed all six package checks, staging,
publication and public-download verification. Independent downloads matched all
checksums and receipt bytes. The live product page resolved every package link
to the new stable release. Ten generated native AppImage flows completed 268
commands and 145 service requests on X11 and Wayland without errors or leftover
fixture state. The AUR recipe is downloadable; registry publication remains
pending.
[0.68.0 release acceptance](research/2026-12-20-0.68.0-release-acceptance.md).

## Query live mouse-button state in Lua

The interpreter now implements `IsMouseButtonPressed` for buttons 1 through 5.
State frames reach the helper while an event callback is running and update the
selected mouse’s physical bitmap independently of primary callback suppression.
Queries also include the script’s held virtual mouse buttons. Both CachyOS
kernel guests verified primary press/release and side-button release in a running
callback, followed by ordered delivery of the queued release event. Direct-input
and G/M regression guest flows passed. The full combined workspace passed 1,206
tests (71 ignored), formatting and Clippy. X11 and Wayland each passed 23 mouse
editor commands, 21 keyboard commands and 18 script commands with no errors
or physical writes. The existing callback deadline and route cleanup remain
enforced. [Mouse-state verification](research/2026-12-20-mouse-button-events.md#live-button-state-queries).

## Route selected mouse buttons to profile Lua

The mouse selector and `EnablePrimaryMouseButtonEvents` support physical HID++
button callbacks in active profiles. Mouse and keyboard subscriptions have
separate persistent recovery journals using common identity checks and guarded
setup and cleanup. Both CachyOS kernel guests verified ten ordered callbacks,
primary-button opt-in with matched release, profile switching, abrupt daemon
exit, independent recovery after a lost mouse acknowledgement, and preservation
of a replacement receiver slot's external state. Both kernels also verified
release of held mouse and keyboard output during receiver command-lock
contention and original-unit restoration after leaving the script. Both
subscriptions stop on profile exit. Native X11 and Wayland each passed 23 mouse editor commands,
three saves and zero physical writes, plus keyboard and script editor regression
fixtures. The final combined workspace passed 1,205 tests (71 ignored) and Clippy. Physical hardware and vendor-specific button ordering still need
acceptance. Profile schema 15 and service protocol 40 carry mouse selection and
status. [Mouse-button verification](research/2026-12-20-mouse-button-events.md).

## Route selected keyboard G/M events to profile Lua

The profile editor can explicitly select a compatible keyboard for G/M-key
callbacks. The daemon owns temporary HID++ routing and persists an intent
before the setter. The passive reader verifies the keyboard connection and
paired endpoint, deduplicates held masks and supplies numbered Lua events
through a bounded, single-flight callback exchange. Profile changes and
service shutdown release routing. A disposable CachyOS kernel guest verified
four ordered callbacks and the matching evdev key press/release, unchanged
mask suppression, abrupt daemon exit and same-connection journal recovery,
and a setter whose reply was lost after the device changed. Both kernels also
verified callback-timeout release, receiver-slot replacement protection and
rearming the original keyboard. Both kernels additionally verified bounded receiver-lock deferral and restoration of the original keyboard after profile exit. The X11 and Wayland editor fixtures each
completed 21 commands and three saves with zero errors. The full workspace
passed 1,201 tests (71 ignored), as did Clippy. Keyboard hardware
and receiver acceptance remain open. Profile schema 14 and service protocol
39 carry the selected keyboard and runtime status.
[Gaming-key verification](research/2026-12-20-gaming-key-events.md).

## Extend profile Lua with keyboard and mouse input

The profile script helper now supports documented keyboard names and scan
codes, mouse buttons, relative pointer movement and scrolling. Script-owned
virtual input devices are created lazily and retired on profile exit, including
partial-write failure cleanup. Synthetic interpreter tests cover exact event
ordering and mappings, invalid arguments and callback limits. The private
CachyOS kernel guest verified 21 raw keyboard and mouse reports via an enabled
saved profile and both devices retired on profile switch. Both native editor
fixtures completed all 18 commands, and all 1,198 workspace tests passed
(71 ignored), as did Clippy.
[Lua verification](research/2026-12-20-profile-lua.md#direct-keyboard-and-mouse-input).

## Add profile Lua lifecycle and saved macro playback

Named script playback queries only exact-name matches (up to two) and checks queued revisions by ID. Eight repeats can queue behind a running macro. Changed saved revisions invalidate queued copies.

A profile can save and explicitly enable Lua source. The isolated Rust-hosted
Lua 5.4 helper follows active profiles, preserves state for the activation and
deactivation callbacks, and integrates with the existing named macro player.
The helper and output queues are bounded. Imported and copied profile scripts
start disabled. The private daemon test verifies script-owned cancellation and
manual macro independence with delay-only macros. Private X11 verifies real
foreground and persistent-profile transitions. Both native desktop backends
verify the edited source, saved script status and removal. The combined
workspace passed 1,194 tests (71 ignored), Clippy and the dedicated daemon
timeout test. Additional review checks verified all three output allowances,
80-character Unicode macro names, separate phase deadlines and skipping a queued repeat when an abort
is pending. The helper remains available while the profile is active.
A hosted profile-switch run found the added Lua action could wrap the title
row when a profile name grew. The link now sits beside the name field, and
the revised native profile-switch fixture locates the actual name label and
passed all 101 commands with zero errors. Both 18-command script editor flows
also passed again. Hardware button events and other SDK APIs remain open.
[Lua verification](research/2026-12-20-profile-lua.md).

## Follow application profiles on compatible Litra lights

A linked profile can now apply saved white light power, brightness and color
temperature after focus settles and restore the validated desktop fallback.
The shared HID++ setter preflights both saved settings and keeps the safe power
ordering. The automatic controller checks the final state and connection,
retains ownership of confirmed partial changes after lost acknowledgments,
and leaves externally changed or replaced lights alone. Review extended the
fixture to twelve foreground cases covering matching preset state and guarded
retry ownership; all passed, as did 1,189 workspace tests (71 ignored), Clippy
and both native profile and manual light flows on X11 and Weston Wayland. Physical light testing remains open.
[Litra verification](research/2026-12-20-litra-light.md#foreground-profile-switching).

## Add individual LIGHTSYNC zone settings

The Lighting editor now saves independent effects, colours, brightness and
periods for discovered zones, with shared settings for the remainder. The
profile retains each overridden zone's reported index and location. The
HID++ adapter validates the entire saved RGB plan before sending a setter,
uses the advertised per-zone effect slot, verifies readable hardware at the
end, and retains RAM-only acknowledgement semantics for the other transport.
The foreground profile controller applies and restores the same saved plan.
Ten generated desktop flows passed 256 commands on X11 and Wayland,
including independent effects, changed locations, explicit reversion to
shared settings and the earlier lighting workflows. Profile
schema 12 and service protocol 37 carry the zone settings. Physical LED
acceptance remains open.
[Zone verification](research/2026-12-20-lighting-zones.md).

The hosted minimum-window Wayland screenshot showed the Off menu entry, but
whole-window OCR missed it. The fixture now targets the visible popup region.
The corrected 21-command lighting flow passed on X11 and Wayland using the
checksummed hosted native executable, with two saves, no Apply and zero errors.

The hosted zone fixture also exposed a race when an automatic read began
after the saved Apply button was painted. The hardware Apply action now queues
behind one read-only automatic refresh using the existing topology fence.
The generated 61-command zone flow held a read, clicked Apply twice and
confirmed exactly three saved revisions and three Applies across the entire
flow. X11 and Wayland passed with zero fixture errors, as did all four
hardware-Apply library cases.

## Extend USB microphone gain and capture mute

The existing Linux mixer adapter now accepts uniquely associated catalogue
USB microphone, earbud and headset capture cards. It reads mono or stereo
control IDs and values, supports independent gain and mute availability, and
rechecks the connection, range and individual channel values for an edit.
Protocol 36 carries the full observed mixer state. Twelve generated desktop
flows passed on X11 and Wayland, including same-average stereo equalization,
independent Yeti and G FITS fixtures and the existing receiver workflow. The physical PRO X 2 read agreed
with ALSA; no writes or capture were requested. Physical acceptance of other
models remains open.
[USB mixer verification](research/2026-12-20-usb-microphone-levels.md).

The hosted microphone settings workflow exceeded its 15-second held-response
window while reading full screenshots. The duplicate-Stop check now reads
the pending controls from small screenshot regions and checks the exact
request count before releasing the held response. The original full-flow
checks still verify the final stopped state.
Both corrected flows passed using the exact hosted desktop executable, with
75 requests on X11 and 82 on Wayland, one Stop each and zero fixture errors.

## Publish and verify the stable 0.67.0 release

All six GitHub package checks passed. The hosted publishing step received
HTTP 403, so the exact staged artifact was published using the authenticated
maintainer session and the checked release script. All nine unauthenticated
public downloads matched the staged files, and the product page resolver
selected all four package links. Ten generated desktop runs using the public
AppImage passed with 256 commands, zero fixture errors and state cleanup.
[Public release acceptance](research/2026-12-20-0.67.0-release-acceptance.md).

## Correct standalone audio navigation and Overview click targets

The generated Yeti Overview showed headset controls and its corrected voice
shortcut initially ignored a click on the text. Overview now paints its
shortcut labels inside the button so the full rectangle can activate the
workspace. A speaker has a stereo EQ shortcut and Speakers workspace without
onboard EQ. Category-specific schematics replace the headset image for both
standalone device classes. X11 and Wayland each passed 21 generated desktop
commands, including one G560 EQ Start and Stop on its associated output and
direct navigation to the existing StreamCam Image workspace.
[Audio navigation verification](research/2026-12-20-audio-overview.md).

## Add Litra white illumination controls

The existing Lighting workspace now uses the discovered HID++ illumination
feature on catalogue Litra devices. It reads power and the brightness and
temperature ranges, keeps values in the profile, and applies the saved
changes with separate readbacks. Eleven generated wire fixtures and two native
22-action desktop runs verify the adapter and saved revision workflow. A
version-1 effective brightness maximum now limits the draft and Apply, with a
correction for a stored level above the current limit. Two more native runs
verify this correction. Combined white/RGB fixtures cover both RGB transports
with a single discovery pass.
Physical Litra acceptance remains open.
[Protocol and desktop verification](research/2026-12-20-litra-light.md).

## Connect G FITS to the stereo and microphone workspaces

The catalogue's earbuds classification now participates in USB ALSA
recognition and the shared playback and capture eligibility checks. G FITS
has its existing software audio pages, with matching route selection and
stereo-only playback. Two generated desktop flows verify the precise device
association for both audio workflows. A private service graph confirms direct
stereo EQ Start and Stop on the original output, without creating an audio
device, and rejects surround. Physical G FITS acceptance remains open.
[G FITS verification](research/2026-12-20-g-fits-audio.md).

## Verify the public 0.66.0 packages and private display input

All nine downloads matched the public digests and the product page resolver
selected the four current package links. The public AppImage read both
physical devices automatically on X11 and Wayland. On newer Xvfb the larger
framebuffer left a smaller active display output, clipping the camera
visibility fixture's Close click onto Minimize. The native fixture sets
matching output geometry where supported and checks the actual pointer before
clicking. Eleven generated-camera flows and 200 commands passed using the
public AppImage. The Arch publication job retained an active recorder and its
regular input through the 0.65.0 upgrade.
[0.66.0 release acceptance](research/2026-12-20-0.66.0-release-acceptance.md).

## Keep G-SHIFT drafting available during a background read

The public 0.66.0 AppImage dropped a click on Edit G-SHIFT while a synthetic
camera read was held. The onboard Device workspace now shares the existing
foreground-idle rule. Its loaded backup remains editable and exportable
during one automatic read, while explicit reads and connection changes retain
the existing draft invalidation. The correction passed two 44-command desktop
flows with generated format-5 and format-7 profile sectors.
[Onboard background read verification](research/2026-12-20-onboard-background-read.md).

## Keep camera Discard available during a live write

The camera dock now uses the same Discard readiness check as the restoration
handler. A private test held a contrast write, clicked Discard once and
verified that the dialog waited for readback. The app restored contrast and
an earlier brightness edit before clearing the draft. The 0.65.0 preview
AppImage dropped the same click. The candidate passed on X11 and Wayland.
[Trace and screenshot](research/2026-12-16-camera-discard-during-write.md).

## Report which device-access activation step failed

The development installer reports whether systemd could not reload its
configuration, start the HID++ ownership socket, or restart the running
ownership service. Setup reports with deferred activation appear as a
warning in the desktop app. Setup refreshes the inventory after
authorization so users can try their connected devices.
[CachyOS traces and forced-step tests](research/2026-12-16-device-access-activation-stage.md).

## Release camera capture when KDE minimizes Logilux

A private KWin Wayland session showed that an external minimize could leave
preview capturing after the compositor stopped requesting redraws. Preview now
uses a three-second redraw deadline. The generated camera stopped after 3.39
seconds and stayed off when the window returned. A visible preview kept running
while another window had focus. GNOME Shell 46.0 and 50.1 confirmed the same
failure and the new capture release. Start and Stop worked again after
restoring on KDE and GNOME.
[Verification](research/2026-12-16-camera-preview-external-minimize.md).

The rebuilt 0.66.0 AppImage preview passed 11 synthetic camera flows on
X11 and Wayland. Its executable stopped preview 3.04 seconds after an
external minimize on GNOME Shell 46.0 and 50.1. Both restored windows
required an explicit Start before capturing again.
[Packaged preview evidence](research/2026-12-16-camera-preview-external-minimize.md#logilux-0660-packaged-preview).

## Check the AppImage after actual Arch package removal

Arch release CI now tests the packed AppImage before and after removing its
matching AUR-built package. The 0.66.0 preview kept the generated profile,
replaced the old daemon after removal and released its socket on Stop. The
same test caught the old daemon reuse in 0.64.0.
[Package handoff verification](research/2026-12-16-unlinked-service-handoff.md#packed-appimage-after-actual-arch-package-removal).

## Switch to the AppImage after removing a native install

The development client replaces an idle service whose executable was removed,
even when its build version and protocol match. An isolated transition from
the public 0.64.0 archive to a rebuilt test AppImage kept its saved profile.
A private service fixture
verified that an active microphone session requires confirmation and
firmware installation prevents replacement.
[Handoff verification](research/2026-12-16-unlinked-service-handoff.md).

## Keep receiver queue checks within the held-read deadline

A CI pairing test spent the fixture's held-read interval locating the
confirmation button and recognizing its queued label. The simulated read
timed out before the request-count check. The pairing and unpairing fixtures
now locate both buttons before holding a read. They capture the queued state
and check for zero requests before releasing the read, then recognize the
saved frame. The final request counts and verified results remain checked.
[Receiver fixture evidence](research/2026-12-12-lightspeed-pairing-reference.md#verify-queued-pairing-under-slow-screen-recognition).

## Verify microphone restart after returning to the active profile

The hosted Wayland fixture detected the Restart microphone button, sent a
press and release in the same compositor millisecond, and observed no restart
request. The fixture now holds the located button for 80 ms and verifies one
restart on the original input and the applied Robot effect.
[Trace and reruns](research/2026-12-16-microphone-profile-restart-test.md).

## Queue a firmware version refresh during an automatic read

**Refresh versions** accepts one click while Logilux is reading device
settings in the background. The version read waits for that work, and
the existing connection check still guards the reply. The earlier build
dropped the click. A 29-action desktop fixture holds a generated camera
read and verifies one headset version retry after two clicks, followed by
the normal error display, manual retry and StreamCam version checks. It
passed on X11 and Weston Wayland with no device-control writes.

## Read the installed StreamCam firmware version

The Device tab and `logilux firmware DEVICE_ID` show the StreamCam
application version using a read-only UVC extension query in the
owned camera helper. Two CLI reads on the physical camera reported
1.0.214 with the existing capture format and rate intact.
[StreamCam firmware evidence](research/2026-12-11-firmware-inventory.md#streamcam-application-firmware).

## Preserve the service when displaying CLI help

The published CLI treated `stop --help` as a shutdown command. The new
CLI recognizes help before opening state, validates the arguments to Stop,
profiles and macros, and builds the request before it starts or upgrades
the service. A private active-service fixture reproduced the original
shutdown request and verifies that help and invalid commands send no
requests. The existing CLI tests cover explicit Stop and ordinary profile
creation, export and reload.

## Verify wheel draft edits within the held-read deadline

The hosted X11 wheel profile scenario exceeded its read deadline while
recognizing the draft labels. It now locates each control before the
corresponding automatic read is held, captures the changed draft, releases
the read, then recognizes the captured text. The copy, clear and second copy
are each verified while their read is held, with no save or hardware write
until the explicit actions. With two seconds added to each recognition
call, the old scenario expired on X11. The revised 42-command fixture
passed on X11 and Weston Wayland within the existing deadlines.

## Keep wheel controls available during automatic reads

The Device page accepts range, pedal mode and centering spring Apply while
an automatic device read is in progress. The worker sends the connection-bound
adjustment after the read finishes. Copying or clearing a profile range
edits the draft locally and can complete immediately. The native regression holds a generated
camera read and verifies one request and the corresponding driver readback
for each hardware adjustment. The old build lost the range Apply click.

## Restore independent camera settings after an outside edit

On the physical StreamCam, the 0.64.0 package preview preserved a V4L2
brightness edit but left the linked profile's contrast behind. The
candidate retains the new brightness and restores contrast on the same
connection when the app loses focus. It takes the new brightness as the
baseline on the next activation. X11 also verified manual focus, exposure
and white-balance restoration after automatic and manual profile changes.
Test cleanup checked all original values. No video capture was opened.
[Restore verification](research/2026-12-11-foreground-camera.md#restore-settings-independently-after-an-outside-edit).

## Restore readable camera settings while another reading is pending

A private X11 service received test-injected contrast read errors on a
physical StreamCam. The candidate restored brightness before contrast
reads recovered. It then restored contrast and kept a brightness edit
made after the earlier restoration. The controller regression covers
keeping an unreadable exposure value and its mode pending together.
[Restore verification](research/2026-12-11-foreground-camera.md#restore-readable-settings-during-a-control-read-failure).

## Rehearse the 0.64.0 service upgrade

The public 0.63.0 service kept a physical StreamCam preview and, in a
separate private audio session, a generated recording on its regular
microphone while the candidate declined active takeover. Explicit Stop let
the new service load the saved profiles. The camera restored its capture
format and frame interval, and the same recorder recovered its saved effect.
Eight simultaneous callers shared one service at each tested custom socket
address length, including paths beyond the usual 107-byte limit.
The firmware, camera Apply and wheel profile fixtures passed on X11 and
Wayland. [0.64.0 rehearsal](research/2026-12-16-0.64.0-local-rehearsal.md).

## Publish and verify 0.63.0

All six package targets passed. The nine public downloads match the tested
artifact, and the product page points to the four versioned packages. The
downloaded AppImage released its owned FUSE mount and passed the Pair and
Unpair fixtures on X11 and Wayland. The public Arch recipe passed its
separate source and checksum check.
[Release acceptance](research/2026-12-16-0.63.0-release-acceptance.md).

## Publish and verify 0.62.0

All six package targets passed. The nine public downloads match the tested
artifact, and the product page points to the four versioned packages. The
AppImage passed FUSE cleanup and seven resize checks on each desktop
backend. The stable Debian package preserved the recorder, regular input
and saved profile through a 0.61.0 upgrade. The stable executable passed
physical StreamCam stabilization and brightness checks.
[Release acceptance](research/2026-12-16-0.62.0-release-acceptance.md).

## Publish and verify the 0.65.0 packages

The stable release passed six package targets and hosted comparisons of all
nine public files, repeated locally against the tested artifact. Its tag
points to the built commit, and the product page resolves the four new
versioned downloads. The public Debian package confirmed that Dilla kept
its regular microphone and playback routes while the character effects
changed and after a private WirePlumber restart.
[0.65.0 release acceptance](research/2026-12-16-0.65.0-release-acceptance.md).

## Verify the public 0.64.0 packages and regular microphone

The public downloads matched the tested GitHub Actions artifact and the
product page served all four versioned package links. The public AppImage
verified automatic Gear reads and physical StreamCam firmware. The public
Debian package passed Dilla's four character effects and Off, plus private
WirePlumber recovery with the regular capture and playback routes intact.
[0.64.0 release acceptance](research/2026-12-16-0.64.0-release-acceptance.md).

## Read connected gear automatically on a fresh desktop launch

The 0.64.0 AppImage preview opened Gear on private X11 and native Weston
Wayland. Its automatic reads returned 18 physical StreamCam controls and
PRO X 2 battery, sidetone, sleep timer and five onboard EQ bands. Both
cards showed verified readings without input. The test requested no
settings changes or capture and shut down the private service.
[Physical startup check](research/2026-12-16-physical-automatic-gear.md).

## Queue manual device refreshes during automatic reads

The 0.64.0 package preview dropped **Refresh controls** when the fixture
held another camera's automatic read. The updated Overview, Image,
Headphones and HID++ device controls share the existing foreground-request
queue. The native regression holds a generated read, clicks the camera and
headset refresh buttons twice each and checks the requested device IDs.
X11 and Weston Wayland each passed 25 actions with one camera read, one
headset read and no hardware setting writes.

## Queue saved camera settings during an automatic read

The Device page accepts one **Apply saved settings** click while an automatic
read is in flight, including a refresh of the selected camera. The queued
request retains the profile revision and camera connection captured at the
click. An unsuccessful read retires the camera values and requires a fresh
read before a new Apply. A generated reconnect before dispatch
returns the connection error and performs no write. The new read and retry
then apply the saved value. The older build dropped the click during the same
held-read fixture.

## Verify physical StreamCam contention and frame-rate restoration

The checksum-verified 0.63.0 package preview reported a busy camera while
an independent V4L2 client completed all 168 frames. Once that client
closed, two 720p previews succeeded. Stop and a client disconnect both
restored the client's 640 × 360 YUYV format and configured 24 fps.
The bench check also restored the session's initial 640 × 480 format and
30 fps. No frame files were written.
[Physical verification](research/2026-12-13-busy-camera-preview.md#physical-streamcam-contention-and-24-fps-restoration).

The two public AppImages also kept a running physical preview through an
attempted 0.62.0 to 0.63.0 upgrade. Explicit Stop restored the original
camera format. The successor loaded the saved profile and reopened preview.
[Upgrade check](research/2026-12-13-busy-camera-preview.md#keep-an-active-physical-preview-during-a-service-upgrade).

## Verify StreamCam controls during a physical preview

The checksum-verified 0.62.0 package preview switched stabilization on and
back off on one physical StreamCam. A separate brightness edit raised mean
luma from 139.06 to 162.03. Restoring brightness returned it to 139.41.
Both 720p previews stayed live during the edits and restored the original
format and rate on Stop. The checks saved no frames.
[Physical control evidence](research/2026-12-16-streamcam-live-physical.md).

## Rehearse the combined 0.62.0 build

Ten synthetic X11 and Wayland runs exercised startup, update and Discard
while a device read was held. On private PipeWire, stereo and surround EQ
used the selected output. The public 0.61.0 Debian service kept its active
recorder on the original input during an upgrade rehearsal and the local
successor applied the saved effect. This build combines the release branch
with the camera Discard candidate.
[0.62.0 combined rehearsal](research/2026-12-16-0.62.0-combined-rehearsal.md).

## Verify KDE application profiles in the installed Arch package

A disposable Arch container checked the local 0.63.0 recipe metadata, installed
the package and ran the private KWin application-profile fixture through
`/usr/bin/logilux` as an ordinary user. Generated windows selected both
executable and Steam profiles and verified recovery after restart. Package
removal removed the program and device-access rules. The release workflow
now includes that installed-package fixture.
[Arch release verification](releases/README.md#creating-a-release).

## Publish and verify 0.61.0

The stable workflow passed six package targets and verified all nine public
files. An upgrade from the previous stable Debian package kept the same
recording, regular microphone and saved profile on stock PipeWire 1.6.2.
The public AppImage passed FUSE cleanup and seven resize checks each on X11
and Wayland. All four product page download buttons resolve to 0.61.0.
[Release acceptance](research/2026-12-16-0.61.0-release-acceptance.md).
## Publish and verify 0.60.0

All six package jobs and the public download check passed. The stable Debian
package kept an active recording on its regular input through the 0.59.0
upgrade, and the same recorder picked up the new service's effects. The
product page resolved all four download buttons to 0.60.0.
[0.60.0 release acceptance](research/2026-12-16-0.60.0-release-acceptance.md).

## Rehearse the 0.60.0 package upgrade

On Ubuntu 26.04, the active 0.59.0 service kept Robot on the same regular
microphone through a native package upgrade. Stop restored dry audio, and
the replacement service reapplied the saved effect to the same recorder.
A private PipeWire 1.6.12 session verified both playback EQ and microphone
effects through the same executable handoff and stopped EQ independently.
On CachyOS, the Arch package replaced the idle service, preserved the
profile and read two generated wheels on the active seat.
[0.60.0 candidate acceptance](research/2026-12-16-0.60.0-candidate-acceptance.md).

## Make Catalogue types and product names searchable

Catalogue results, details and filters use readable names such as Racing
wheel and Charging pad. The BRIO 4K Stream Edition's documented product name
finds its existing `046d:086b` entry. Search and keyboard navigation passed
on private X11 and Weston Wayland displays. Both shared USB identity fixtures
selected the Camera filter and followed the ambiguous controller's Catalogue
link without sending any hardware writes. The Openbox fixture also verified
the type filter and independent detail scrolling at 940 × 640.
[Catalogue screenshots](images/catalogue-viewport/catalogue-tall.png).

## Publish and verify 0.56.0

All five package targets passed. The nine public downloads matched their
published digests and the AppImage passed normal FUSE launch and cleanup.
The stable executables retained an active recording through a 0.55.0
service upgrade and recovered 720p preview after incomplete MJPEG frames on
two disposable CachyOS guests.
[0.56.0 release acceptance](research/2026-12-15-0.56.0-release-acceptance.md).

## Publish and verify 0.59.0

All six package jobs passed, including Ubuntu 26.04. The nine public downloads
matched the tested workflow artifact. The public AppImage passed FUSE cleanup
and seven pointer-driven resize checks each on X11 and Wayland. The product
page resolved all four download buttons to 0.59.0.
[0.59.0 release acceptance](research/2026-12-16-0.59.0-release-acceptance.md).

## Publish and verify 0.58.0

All five package jobs passed. The nine public downloads matched the tested
workflow artifact. The public AppImage passed normal FUSE launch and cleanup
and seven native resize checks on each desktop. The live product page
resolved all four download buttons to 0.58.0.
[0.58.0 release acceptance](research/2026-12-16-0.58.0-release-acceptance.md).

## Publish and verify 0.57.0

All five package jobs passed against the original build after retrying Arch
and AppImage administrator setup. All nine public downloads matched their
published digests and the tested artifact. The AppImage passed normal FUSE
launch and cleanup, plus seven pointer-driven resize checks on each desktop.
The GitHub Pages product site through Pangolin resolved its four download
buttons to the public 0.57.0 assets.
[0.57.0 release acceptance](research/2026-12-16-0.57.0-release-acceptance.md).

## Retry confirmed offline PRO X 2 headsets automatically

A physical PRO X 2 receiver reported its disconnected headset through the
private service. The desktop uses that confirmed status to retire current
readings and try again after 30 seconds, without waiting for USB
re-enumeration. Generated receiver replies verify how offline is detected.
Desktop tests restore live settings on the same receiver connection. A
confirmed disconnect during sidetone, sleep or EQ reads clears the partial
result. A manual refresh that confirms the headset is offline rearms polling
after ordinary errors have exhausted the retry schedule. A disposable CachyOS
guest also verified offline, mid-read disconnect and recovery through Linux
hidraw with an emulated receiver and the installed device access policy.
[Receiver transaction scope](research/2026-12-11-pro-x2-eq-transactions.md).

## Recheck profile hardware after the last reply

Automatic DPI, polling rate and lighting changes now recheck the selected
mouse or keyboard after the last reply. Generated HID++ tests replace the
paired unit after successful device replies and verify that leaving the
linked application schedules no fallback write for the displaced unit.
[Automatic HID++ acceptance](research/2026-12-11-hidpp-profile-apply.md#dpi-and-polling-rate-release-verification).

## Check native package files against the release AppImage

Package checks now extract the checksummed AppImage inside each disposable
container that needs its files. The validation bundle omits the unpacked build
directory. Rebundling the hosted 0.65.0 preview kept every release checksum and
reduced the validation archive by 56 MB before compression and 21 MB with gzip.
The private extraction initially prevented the Ubuntu test account from
running the portable device-access check. The package check now grants
traversal to the reference directories only. The public 0.65.0 image
then ran the status command as the test user on Ubuntu 22.04 and 24.04.
Both containers matched the installed executable and DSP byte-for-byte
against the staged AppImage files.
[Package verification](releases/README.md#creating-a-release).

## Check release downloads from the public URLs

The release workflow can retry download verification independently after
publishing. It compares all nine public files with the tested artifact and
checks the source tag at both ends of the run. The optional AUR publish
starts after the public checks pass. The verifier compared every public
0.57.0 download with the original workflow artifact without GitHub credentials.
[Release download verification](releases/README.md#recover-publication-from-a-verified-build).

## Confirm microphone Stop after delayed WirePlumber retirement

The direct microphone helper waits longer for the original graph's verified
retirement. The service gives it time to finish and retains its separate
recovery check. On Arch, delaying the private WirePlumber process for 1.85
seconds made the previous service report Failed. The development build
reported Stopped and returned the same recorder and input to dry capture.
[Delayed retirement verification](research/2026-12-16-microphone-delayed-retirement.md).

## Keep microphone Stop pending until the service replies

The title bar and Microphone page now share one pending Stop request. A
late Restart reply leaves the Stop feedback visible. Cleanup failure makes
Stop available again. The earlier build queued a second Stop during a
pending Restart. Private X11 and Wayland runs held the Stop response,
clicked both controls again and verified exactly one request per run.
[Pending Stop screenshot](images/microphone-stop-pending.png).

## Verify microphone Stop after a lost PipeWire notification

On stock Ubuntu 26.04, the helper can reread WirePlumber's retirement receipt
when PipeWire 1.6.2 misses the update. The original core, lease and DSP checks
still apply. Package validation now surfaces a failed Stop before attempting
another Start.
[Missed retirement notification verification](research/2026-12-16-pipewire-microphone-readback.md#recover-a-missed-retirement-notification).

## Verify microphone meter samples and onboard profile refreshes

The private microphone fixture now generates its next sample in response to a
meter poll and carries it into subsequent full snapshots. The desktop reply
test checks the displayed meter data and verifies that a meter reply leaves
unrelated requests pending. The G-SHIFT draft fixture confirms that each read
reaches the service before checking the draft reset. The tests still compare
the entire edited backup and require zero hardware writes. The session-cleanup
test also accepts a reaped child when it disappears during the status read.

The combined 0.56.0 development build passed 53 microphone commands and 32
G-SHIFT commands on each of X11 and Wayland with the updated fixtures.
[Microphone CI failure](https://github.com/jonasthim/logilux/actions/runs/49635726068/job/152875178175) ·
[G-SHIFT CI failure](https://github.com/jonasthim/logilux/actions/runs/49630763495/job/152856930050).

## Stabilize the DSP retirement test after a process fork

One parallel test run found the graph socket address still reserved after
dropping the final plugin. A controlled fork held a close-on-exec socket
until the child executed its program. The test now checks the receipt
immediately and gives the address a bounded time to clear. The live audio
cleanup path continues to require confirmed retirement and graph release.

## Recover direct microphone effects after an unsupported graph rate

The development helper checks the running rate before starting or restoring
direct microphone effects. The 0.57.0 binary reopened a lease while a private
capture was still at 12 kHz. The patched build kept the lease closed and
restored effects when the recorder switched to 48 kHz. Forced and unforced
rate changes, WirePlumber restart and dry capture on Stop passed.
[Automatic rate verification](research/2026-12-13-microphone-graph-recovery.md#wait-for-a-supported-running-rate).

## Explain camera contention across preview startup

The preview gives the same retry instruction if the selected camera refuses
to open, rejects a format change, refuses to allocate buffers or refuses to
start streaming. Scripted driver checks verify that a denied allocation
leaves no buffers for Logilux to release, while a denied stream start
releases its own buffers before restoring the original format and interval.
The preview button also keeps keyboard focus through startup, failure and
retry, so Enter can retry or stop without another pointer click.
[Busy preview verification](research/2026-12-13-busy-camera-preview.md#busy-before-the-first-frame).

## Start the macro countdown during an automatic device read

**Run saved macro** starts the usual three-second countdown while a read is
in progress. Playback still requires the saved revision and a focus change.
If the device read is still pending when the countdown ends, the start
cancels. A later reply cannot trigger that start.
[Countdown verification](research/2026-12-12-macro-playback-focus.md#an-automatic-read-already-in-progress).

## Restore camera edits after an automatic device read

The public 0.61.0 package dropped the Discard click while an automatic
read for a second camera was held. On private X11 and Wayland the candidate
accepts the click, waits for the read, and verifies restoration on the
original connection. The linked-camera fixture records one preview write,
one restore, and no profile save or Apply request. The camera and profile
tests also verify that a pending save keeps Discard from replacing the draft.

## Bind saved camera Apply to the preceding controls read

The desktop sends the verified camera connection with the saved profile
revision. The helper rejects a replacement camera before writing, including
one at the same port. In the native X11 and Wayland fixture, the stale request
leaves brightness at 128 and the next request after a controls read applies
175 to the new connection. The 0.61.0 package wrote through a USB replacement
in a CachyOS guest. The candidate kept the same replacement at brightness 0
on two guest kernels, then verified 32 and restored 0 after a fresh read. A
physical StreamCam rejected a deliberately mismatched connection and stayed
at 128. This changes service protocol 32 to 33. Saved profiles keep schema
11. [Native camera checks](research/2026-12-15-camera-kernel-uvc.md#saved-camera-apply-after-re-enumeration).

## Verify automatic webcam reconnect in the installed desktop

Gear explains automatic discovery and uses a singular count for one device.
The installed Arch build discovered and read a generated BRIO without Refresh.
Unplug cleared the live preview, and reconnect read brightness while leaving
capture off until Start. Stop released the restarted preview. X11 and Wayland
also passed the new wording and count checks with generated fixtures.
[Installed camera reconnect](research/2026-12-16-camera-package-reconnect.md).

## Keep microphone effects usable on older PipeWire servers

Ubuntu 26.04's PipeWire 1.6.2 applied Robot to the original microphone but
omitted the controls Logilux needed to verify Start. The development build
uses the virtual microphone below PipeWire 1.6.9. An Ubuntu package rehearsal
verified the processed signal, unchanged defaults and removal on Stop. The
private PipeWire 1.6.12 test verified direct processing and recovery through
a WirePlumber restart while retaining the original recorder.
[Microphone readback verification](research/2026-12-16-pipewire-microphone-readback.md).

## Verify the combined microphone startup and Stop changes

The combined build passed the retained-recorder graph suite on CachyOS and
Ubuntu 26.04, including WirePlumber restart. With repeated recorder changes
under CPU contention, Ubuntu passed all 24 candidate runs. The public
0.60.0 package reported three Stop failures in 24 runs with the same
fixture.
[Combined microphone verification](research/2026-12-16-combined-microphone-recovery.md).

## Start the microphone during a background read

The public 0.61.0 AppImage dropped a Start click during a held automatic
camera read. The development desktop queues Start through the same gate
as Restart. Private X11 and Wayland runs verify that one Start reaches the
service with the selected input and that switching to another microphone
still uses its saved device association.

## Keep microphone processing after a verified rejection

If a restart request reaches the helper while the WirePlumber policy is
away, the helper reports that it rejected the settings before writing.
The worker keeps the session and lets it restore the last applied effects
on the same input. A verified rollback also preserves the session.
An unconfirmed write still retires the graph.
[Microphone update checks](research/2026-12-16-microphone-update-outcomes.md).

## Verify Dilla on the regular microphone with stock PipeWire 1.6.2

Dilla's local microphone test kept its original capture and playback streams
while the exact 0.59.0 preview package applied all four character effects and
Off. A second run recovered Robot after restarting WirePlumber. Stop restored
dry audio on the original input. The private run used generated audio.
[Dilla on PipeWire 1.6.2](research/2026-12-16-dilla-stock-pipewire.md).

## Restore automatic discovery after the device-event socket stops

The desktop retries the udev subscription and keeps periodic discovery
available between attempts. A kernel event queue overflow invalidates the
cached readings and requires a fresh inventory. The worker fixture exercises
both startup failure and runtime recovery. It also checks that a second USB
event invalidates an in-flight recovery snapshot and that Stop still works.
[Device-event recovery evidence](research/2026-12-13-device-action-hotplug.md#restore-the-device-event-subscription).

## Measure character voices in an open Firefox recording

Firefox 162.0 kept the original default microphone and the same recording
open while Logilux restarted its processing with all four character voices
and Off. The measured PCM confirmed each effect. The isolated test used
generated audio and the checksum-verified AppImage from the exact 0.54.0
package preview. The DEB, RPM, portable archive and AppImage also carried the
same app, helper and DSP binaries. Physical speech remains open.
[Firefox microphone verification](research/2026-12-15-firefox-microphone-recording.md).

## Keep more of the microphone's upper passband on fast graphs

The converter now retains roughly 92–100% of a 20 kHz test tone on 88.2,
96, 176.4 and 192 kHz graphs. A first design changed the timing of the
input to the cleanup stages and increased waveform error in both 176.4 kHz
full-preset comparisons. The revised design keeps the input filter delay
at 176.4 and 192 kHz. The isolated 30 kHz tone produced less than 0.09%
alias at 18 kHz on each of the four graphs.
[Conversion and full-preset measurements](research/2026-12-15-microphone-source-rates.md#upper-passband-on-fast-graphs).

## Keep direct surround on the regular output at 176.4 and 192 kHz

The development module accepts 176.4 and 192 kHz and converts the same
binaural filters during setup. In private PipeWire, a generated 7.1 stream
kept its original output and last applied EQ curve while switching through
both rates. Generated 5.1 and 7.1 streams also measured directional playback
and EQ changes at each fixed rate. The four earlier rates produced
byte-identical PCM in the module replay.
[High-rate surround measurements](research/2026-12-11-spatial-playback-integration.md#direct-surround-at-1764-and-192-khz).

## Keep 5.1 side-channel playback on the regular output

A 5.1 WASAPI stream through Wine remained downmixed on its original output
while Logilux started a separate export. Direct surround now accepts both
standard 5.1 pairs and maps the side-labelled pair to the 5.1 renderer.
A second run kept the explicitly opened Wine stream on the original stereo
output and measured directional audio there. A client using the endpoint's
advertised mix format still discovers six or eight channels through
**Logilux Headphones**.
[WASAPI and generated playback checks](research/2026-12-11-spatial-playback-integration.md#windows-audio-client-under-wine).

## Start direct surround before opening a player

The desktop now holds a verified direct surround lease on an idle headset.
Headphones shows **Waiting for a matching surround stream** until a player
arrives. Private 5.1 and 7.1 sessions confirmed directional PCM through the
same headset, an applied EQ change and cleanup with the player still running.
A stereo player kept its link while Logilux waited, attached the surround
player and stopped surround. A headset disconnect now verifies release
before returning to Start, both while waiting and during playback.
**Use Logilux Headphones** explicitly starts the existing multichannel
export for an application that needs to discover a surround endpoint.
[Idle-start and export checks](research/2026-12-11-spatial-playback-integration.md#start-before-opening-a-player).

## Apply StreamCam image stabilization during preview

The development Image page shows stabilization on a StreamCam with the
matching Video Pipe extension. Two CachyOS kernels verified live changes,
readback, restoration and stale-write rejection with an emulated camera.
Discard restores an observed zoom change after restoring the switch.
[StreamCam stabilization verification](research/2026-12-12-camera-image-processing.md#streamcam-stabilization-extension).

## Verify exact DSP activation on stock PipeWire 1.6.2

In private 1.6.2 and 1.6.12 sessions, the same recorder heard Robot, the
verified gain update and dry audio after removal. The prototype DSP reported
all 67 settings exactly after each activation and withdrew its report on
removal. PipeWire `PropInfo` kept the names after removal on both versions.
The new helper also verifies the activation report during service use on
newer PipeWire. It preserves the original level transport with an older DSP.
The strict receipt format stays dry when a new activation cannot reach its
meter server.
[Microphone activation verification](research/2026-12-16-pipewire-microphone-readback.md#dsp-activation-and-removal-on-stock-pipewire-162).

## Keep the regular microphone on stock PipeWire 1.6.2

The development service can use the DSP activation report when the loaded
WirePlumber component advertises support for it. The isolated 1.6.2 helper
test retained the same recorder and source through Start, a verified 6 dB
update and Stop. The full service also kept the recorder live during a
WirePlumber restart and graph-rate changes. A run with the released 0.57.0 DSP
confirmed that a missing activation retires the trial before the virtual input
starts. The original source stayed dry during fallback.
The Ubuntu 26.04 package check runs the graph fixture with the installed
Debian package and requires the lease to use DSP activation readback.
If PipeWire 1.6 supports direct effects and the loaded policy lacks the
activation marker, the virtual microphone status shows how to load the
updated component.
[Native lease verification](research/2026-12-16-pipewire-microphone-readback.md#selecting-the-regular-input-on-older-servers).

## Confirm Discard after an unconfirmed camera mode write

A state regression demonstrated that Discard stayed incomplete even after
native readback confirmed the original mode and all stable writable values.
The helper's validated pre-write snapshot now supplies the comparison after
mode restoration. Missing or different values retain the incomplete state
and prompt the user to keep editing or leave the camera changes explicitly.
[Camera mode recovery verification](research/2026-12-10-camera-live-controls-acceptance.md#confirm-discard-after-an-unconfirmed-mode-write).

## Verify an open browser call and live camera edits

A local Chrome WebRTC call stayed open as Logilux started microphone
processing on the original input, changed all four character voices
and stopped. The receiver measured each effect and restored dry levels.
Two CachyOS kernels kept a generated UVC preview streaming through a
brightness change and restore. Both rejected a write held for the
previous USB connection.
[Browser call rehearsal](research/2026-12-15-firefox-microphone-recording.md#change-effects-while-browsers-are-already-recording) ·
[Camera control verification](research/2026-12-15-camera-kernel-controls.md).

## Restore direct microphone effects after WirePlumber restarts

Two mpv players kept their surround EQ after a private WirePlumber restart,
but the 0.56.0 microphone helper exited and left the original recording dry.
The development helper now reports the policy interruption through the
activity query. The worker retires the old graph and verifies the last
applied effects on the original input. The Arch package check restarts
WirePlumber during an active recording and verifies that a saved, unapplied
change stays pending.
[Microphone policy restart checks](research/2026-12-13-microphone-graph-recovery.md#recover-after-a-wireplumber-restart).

## Resume the microphone when WirePlumber's replacement policy appears

The service begins recovery when the helper sees the required metadata after
losing the previous policy. Unknown activity still uses the recovery grace
period. In three 48 kHz Chrome calls, the interval with weak Robot sidebands
fell from 700–750 ms to 50–150 ms. The PipeWire source and received tracks
stayed the same. The unit test verifies that the worker retires the old
lease after the confirmed replacement reply and restores the same settings.
[Recovery timing](research/2026-12-13-microphone-graph-recovery.md#resume-when-the-replacement-policy-appears).

## Keep checking when only some audio devices return

When virtual endpoints were the defaults, the 0.64.0 restart check reported
success after just one of the previous inputs and one output returned.
The development check waits for each regular device it recorded in those
directions. A private X11 fixture reproduced the false success and verified
the sound settings notice from the fixed app. A separate Weston Wayland
fixture verified success after the full generated inventory returned.
[Partial audio device recovery](research/2026-12-15-audio-restart-device-recovery.md#when-virtual-endpoints-were-the-defaults).

## Verify the default input and output after an audio restart

When the previous devices reappear, Logilux checks whether they are still
the default input and output. A changed selection points the user to sound
settings. If the last inventory query times out, Logilux keeps the result
of its last complete check.
[Default recovery evidence](research/2026-12-15-audio-restart-device-recovery.md#verify-the-default-selection-after-the-devices-return).

## Preserve noise calibration through near-silent mute intervals

The guarded reference and 0.63.0 Rust processed recorded speech following
a midstream mute on each channel. Changing only the mute samples from
zero to a trace residual let the previous Rust noise estimate drift.
The candidate holds its estimate below half a 24-bit PCM step. All 12
digital-zero renders remain byte-identical. The residual and digital-zero
outputs now differ by less than 0.002% RMS across the measured recovery
windows. [Recorded mute comparison](research/2026-12-16-microphone-mute-calibration.md).

## Compare factory microphone cleanup on recorded speech

All 12 factory presets processed four LibriSpeech clips in stereo. The
comparison reproduced a mismatch after leading digital silence and
measured a prototype that reduced it. The prototype failed the existing
startup noise-learning test, so the shipping processing stays on the
verified implementation.
[Recorded speech comparison](research/2026-12-16-recorded-speech-cleanup.md).

## Verify stereo microphone noise reduction against the native reference

More than 10,000 guarded 48 kHz calls verified channel independence with
unequal inputs and separate silence intervals. The public 0.59.0 DSP agreed
to within 4.51 × 10⁻⁷ sample amplitude without the silence intervals. Its
retained noise estimate changed the measured recovery after silence.
An automated Rust regression checks both channels against the corresponding
mono runs across irregular reads.
[Stereo noise measurements](research/2026-12-13-native-noise-band-model.md#stereo-isolation-and-recovery-from-digital-silence).

## Test cleanup after leading digital silence

The startup noise estimate improves the recorded-speech comparisons in
three private PipeWire recordings and passes the steady noise-learning
and calibrated-mute regressions. Quiet white noise and a filtered fan
move closer to the native processor in the first 0.20–0.40 seconds after
sound begins for all 12 presets. Six isolated-stage room fixtures show
greater early output than 0.61.0. Listening on a physical microphone
still needs verification.
The estimate handover counts its decision frame once. A review variant
that kept the gain open during initial silence increased first-speech
error against the guarded reference, so the startup gain ramp remains.
[Startup noise measurements](research/2026-12-16-startup-noise-estimate.md).

## Link stereo de-popping and de-essing across channels

Guarded 48 kHz reference captures showed that changing either input
changes attenuation on the other. The Rust processor now shares each
band's gain across channels and retains separate filter histories. The
measured Classic Radio right-channel RMS error fell from 0.022207 to
0.000233. All 12 factory presets improved on the two recorded channels.
[Full stereo reference comparison](research/2026-12-15-linked-stereo-band-cleanup.md).

## Keep the upgrade action when a service becomes busy

The client rechecks the verified older service when it declines an automatic
idle shutdown. A late camera adjustment now produces the regular upgrade
notice with an explicit restart action and keeps the original service
running. A private socket test reproduces the transition after both idle
inspections and verifies that a separate refusal from an idle service still
reports its original error. Synthetic X11 and Weston Wayland flows showed the
camera adjustment and returned to Gear after the explicit restart.

## Publish and verify 0.52.0

All nine downloads matched their published digests. The public AppImage passed
the private upgrade test against the 0.53.0 candidate, with the original
recorder and sound defaults preserved.
[0.52.0 release acceptance](research/2026-12-15-0.52.0-release-acceptance.md).

## Keep screenshot recognition outside held service replies

Firmware and camera tests save the pending screen and read its text after
releasing the simulated reply. Tests for saving profiles and macros,
restoring a button and applying headset microphone gain locate the action
before holding an automatic device read. Each still checks request counts
and verifies the expected saved or device state. All six scenarios passed on
both X11 and Wayland, with 408 fixture commands across both backends.
[Native fixture procedure](../CONTRIBUTING.md#test-a-change).

## Identify the wheel in driver confirmations

Wheel Apply confirmations name the device whose setting changed. The hosted
centering spring test mistook the previous wheel's confirmation for a spring
control on the G920. The test now checks the confirmed wheel name and the
absence of the spring settings and Apply control on the G920.
[Centering spring evidence](research/2026-12-15-wheel-centering-spring.md) ·
[Hosted failure](https://github.com/jonasthim/logilux/actions/runs/49538293213/job/152525580225).

## Keep camera read errors with the controls

The Image page displays the last failed read in the camera controls pane.
Retry can recover controls during an active preview. Connection changes retire
the old error, including failures before the first successful read.
Private X11 and Wayland tests verified retry while the same generated preview
remained active, and Rust tests covered both inventory and hot-plug reconnects.
[Image page and generated example](desktop-design.md#camera-preview-0100-development).

## Test all 12 factory microphone presets against the captured signal

Each preset now runs through the production Rust microphone stream with the
bundled 48 kHz mono reference and 157-frame reads. The largest RMS error was
0.00017429 for Bass Boost and the largest peak error was 0.00239056 for High
Voice - Soft. The focused AM recovery windows and the existing tighter Warm
and Vintage and Broadcaster 1 limits are retained. The captures use generated
input. Physical speech remains open.
[Factory preset fixtures and tolerances](../tests/fixtures/native-cleanup-presets/README.md).

## Refresh device access after external installation

Gear and Settings recheck device policy on entry and refocus. Gear Refresh
also reads the installed policy. The setup action checks the files again
before asking for administrator authentication. Private X11 and Wayland
sessions exercised a staged policy update, a later administrator override and
read-only recovery through Settings.

## Keep wheel inputs live without a game running

The service holds each verified read-only wheel input between polls. A test
through the stock CachyOS kernel read two generated G29s independently,
rechecked access on a seat switch and released input after idle or unplug.
The X11 and Wayland wheel panel fixtures each passed 24 commands.
[Live wheel reader verification](research/2026-12-15-live-wheel-inputs.md#keep-the-linux-input-open-while-sampling).

## Check wheel buttons and D-pad directions

The Wheel inputs panel shows held game-controller buttons and D-pad
directions on the selected wheel. The check uses the driver’s current
state and keeps the existing read-only connection checks.
[Wheel button verification](research/2026-12-15-live-wheel-inputs.md#wheel-buttons-and-d-pad).

## Preserve the automatic microphone binding on restart

The service reports the selected source serial for automatically associated
inputs. The desktop resolves the same USB device before Restart or Retry.
A same-name source from another device is unavailable for automatic restart.
X11 and Wayland fixtures exercise the rejected reused name and a valid
replacement of the original source.
[Microphone picker](desktop-design.md#microphone-routing).

## Adjust wheel centering spring strength

The Device page reads the centering spring strength from the bound
Linux driver. Explicit Apply verifies the selected wheel, unchanged
starting value, and the driver's readback. The app preserves any
steering range and pedal-mode drafts.
[Centering spring support](research/2026-12-15-wheel-centering-spring.md).

## Confirm audio devices after a session restart

Logilux checks for the previous microphone and output after systemd
reports the new process. A session with a dummy output or missing
microphone shows a recovery notice instead of prompting the user to
start effects. [Audio restart recovery](research/2026-12-15-audio-restart-device-recovery.md).

## Test package replacement during an active recording

The upgrade fixture replaces the app and audio helper at the same installed
path while the old daemon processes audio. The public 0.52.0 AppImage and
0.53.0 build passed against the combined 0.54.0 candidate with the same
synthetic recorder, profile and audio defaults.
[Upgrade test evidence](research/2026-12-15-release-upgrade-ci.md#replace-the-installed-executable-during-an-active-recording).

## Publish and verify 0.51.0

All nine downloads matched their published digests. A private upgrade
rehearsal used the downloaded AppImage and the local 0.52.0 candidate.
It kept the recorder and audio defaults through the handoff. The Arch
recipe is available from the release.
[0.51.0 acceptance](research/2026-12-15-0.51.0-release-acceptance.md).

## Queue playback EQ behind an automatic read

Start and Update can wait behind a background device read in the serial
worker. The saved profile and target output still apply. The private
surround fixture holds a camera read during a switch from 5.1 to 7.1.
The public 0.61.0 AppImage dropped the start click in that overlap.
The corrected application sends the 7.1 start after the read returns.

## Wait for the new playback output in the desktop fixture

The output identity check now waits for the replacement inventory after
Stop EQ. A controlled delay reproduced the hosted X11 failure with the
public 0.65.0 AppImage. The updated assertion passed all 37 commands on
X11 and Wayland. Both runs verified two Start and two Stop requests. Each
Start still named the expected output and carried its exact PipeWire index
and serial. [Hosted failure](https://github.com/jonasthim/logilux/actions/runs/49843977962/job/153591810088).

## Bind playback EQ to the observed output

Start checks the PipeWire output identity shown in Headphones before
allocating playback. If a replacement uses the same name, the running
session shows its original output as unavailable. A private PipeWire
test replaced the actual output under the same name, verified the stale
Start was refused and started EQ on the fresh identity.
The private cleanup test queues Start with the identity it observed before
pausing WirePlumber. It verifies the service's cleanup refusal while the
microphone stays active.
[Headphones reconnect behavior](desktop-design.md#headphones-09-candidate).

## Verify App ID profiles with Proton Windows windows

The published 0.59.0 service matched two copies of one generated Windows
executable to different App IDs on private X11 and native KWin Wayland
desktops. KWin also followed the executable-linked profile when a native
terminal took focus. The persistent profile remained in control when set. Restart recovered the focused
profile, and closing the last Proton window restored the manual selection.
[Proton process acceptance](research/2026-12-11-steam-profile-links.md#proton-windows-processes-on-private-x11-and-wayland-desktops).

## Keep receiver pairing usable during automatic device reads

Pairing and unpairing can queue behind one ongoing automatic read. The
Device page names the queued action until the service responds. Initial
pairing inventory waits for an idle worker. New automatic reads wait
during confirmation and active pairing. The X11 and Wayland fixtures
hold a simulated camera read while confirming each action, then verify
that the request reaches the service once after the read finishes.
[Pairing verification](research/2026-12-12-lightspeed-pairing-reference.md#pairing-confirmation-during-automatic-device-reads).

## Keep KWin focus profiles tied to the observed process

The foreground monitor keeps the process directory from KWin's focus
event. A generated process replacement verified that a reused ID cannot
change the executable or Steam profile associated with an older focus
observation. Private KWin and X11 profile checks passed.
[Process identity verification](research/2026-12-11-steam-profile-links.md#keeping-a-kwin-focus-observation-tied-to-one-process).

## Read KDE foreground profiles from the Wayland compositor

Published 0.62.0 lost detection when KWin reused a script ID. The
development daemon now reads KDE window events from a dedicated Wayland
connection. The private KWin test kept the other script loaded, selected
executable and Steam profiles, fell back while the compositor stopped
responding and recovered after resume and restart.
[KDE Wayland verification](research/2026-12-11-steam-profile-links.md#reading-kde-foreground-state-from-wayland).

## Preserve the other wheel setting after Apply

The Device page keeps a pending pedal mode when a range change completes,
and keeps a pending range after a pedal-mode change. Both controls still
require a matching connection and original driver value. Generated X11
and Wayland desktop checks exercise both Apply orders.
[Wheel draft verification](research/2026-12-11-wheel-pedal-modes.md#keeping-edits-to-both-wheel-controls).

## Read the physical PRO X 2 with the public 0.62.0 AppImage

A temporary service read battery, sidetone, sleep timer, five onboard EQ
bands and the receiver and headset firmware inventory. The check used the
checksum-verified 0.62.0 release executable and did not write settings.
[Physical hardware reads](research/2026-12-11-firmware-inventory.md#physical-pro-x-2-reads-with-the-public-0620-appimage).

## Release camera preview buffers after device removal

A simulated V4L2 disconnect reproduced a preview cleanup failure with
`ENODEV`. The capture owner now stops issuing ioctls to the removed device
and still unmaps its local buffers. The preview clears the image and offers
Retry. The driver fixture and generated desktop checks verify cleanup and
the next preview. [Disconnect verification](research/2026-12-15-camera-preview-disconnect.md).

A generated controls read changed the camera connection while the old
preview kept delivering frames under the same Gear ID. The desktop now
clears the stale image, closes that stream and waits for an explicit retry.
X11 and Wayland also verify that refreshing controls on the same connection
keeps its preview open. A reconnect during an in-flight live adjustment
leaves the replacement camera untouched until a fresh control read. Native
X11 and Wayland tests verify that later edits can be restored while preview
is stopped, then manually reopen and close the new stream.
[Desktop preview behavior](desktop-design.md#camera-preview-0100-development).

The preview worker retains the USB path and instance from its reservation
and rechecks them once per second when it forwards frames. A generated
producer previously kept streaming after that USB instance changed if the
desktop never read the camera controls. The worker now stops and reaps that
producer after it confirms a replacement. The test verifies that missing
inventory alone leaves capture active and that retry opens the new instance.
The kernel UVC guest also verified capture, disconnect, retry, and
restoring 15 fps after a 30 fps preview. It independently reproduced
the worker change while the V4L2 driver continued delivering frames.
[Kernel UVC verification](research/2026-12-15-camera-kernel-uvc.md).

## Verify microphone polling through inventory changes

The desktop regression checks the meter's own requests while the worker
test verifies that device events can refresh inventory independently. The
package job now has a 60-minute limit after the first 0.51.0 attempt timed
out downloading Ubuntu QA dependencies.
[Meter polling verification](research/2026-12-15-direct-microphone-level.md#desktop-refresh) ·
[Release job limit](releases/README.md).

## Verify the 0.52.0 candidate with Dilla at 192 kHz

Dilla 0.2.0alpha39 kept its original capture and playback streams while
its mic test played Giant, Chipmunk, Robot, Radio and Off. The private
PipeWire graph ran at 192 kHz and used a generated source.
[Dilla signal and routing verification](research/2026-12-15-microphone-source-rates.md#dilla-on-a-192-khz-graph).

A private upgrade from the downloaded 0.50.0 AppImage to the 0.52.0
candidate replaced the idle service automatically. A separate busy service
kept processing through the initial upgrade refusal. The original recorder
stayed connected through Stop and service replacement. The saved profile,
device and defaults were preserved across protocol 29 to 30. Robot resumed
on the original input and returned to dry audio after Stop.

The 0.51.0 package preview AppImage passed the same rehearsal after its
downloaded checksums were verified. The artifact records the pull request's
test merge commit. The stable publication retry builds from `main`.
[0.51.0 package preview](https://github.com/jonasthim/logilux/actions/runs/49512951417).

## Verify firmware confirmation during a pending device read

The hosted X11 fixture reached its held-reply timeout while locating the
firmware controls. The revised test locates both buttons on the rendered UI
before it holds the reply. It opens the confirmation and presses Confirm while
the read is pending, then verifies that no install request was sent. The
revised 76-command fixture passed on X11 and Wayland with generated device
and firmware data. [Hosted failure](https://github.com/jonasthim/logilux/actions/runs/49538114664/job/152524682508).

The profile switch fixture now locates **Save and switch** before holding
the background read. It captures the pending dialog during the hold and
checks the captured text after releasing the read. The duplicate click and
single-save assertion still run. [Hosted failure](https://github.com/jonasthim/logilux/actions/runs/49542028326/job/152538815331).

## Keep microphone capture links valid during startup

Retired capture-link proxies now wait for PipeWire's removal event. A late
reply about an observation link no longer reports a failure for the selected
microphone. Private Ubuntu 26.04 checks covered starting and stopping the
original stream, rapid recorder turnover and a WirePlumber restart.
[Capture-link lifetime verification](research/2026-12-13-microphone-graph-recovery.md#keep-capture-link-proxies-until-server-removal).

## Keep microphone setup buffers moving during control checks

The temporary input setup stream now returns buffers on PipeWire's audio
thread. Isolated 176.4 and 192 kHz runs verified zero setup-stream errors
with the helper's control poll delayed. The 192 kHz recorder stayed
connected through handoff, processing and Stop.
[Setup-stream verification](research/2026-12-13-direct-microphone-activity.md#setup-buffers-during-a-slow-control-check).

The ALSA measurement generates its stimulus at the PipeWire graph clock.
The original assertions passed at 32, 44.1, 48, 88.2, 176.4 and 192 kHz.
[Stimulus diagnosis and verification](research/2026-12-15-microphone-source-rates.md#alsa-measurement-stimulus).

## Reduce CPU use during stereo microphone conversion

The stereo converter reads each filter coefficient once for the frame. The
channel histories and accumulation order are independent. Generated mono and
stereo PCM matched word for word against the previous plugin. The high-rate
CPU benchmark measures the complete microphone callback as well as the
converter. [Callback measurements](research/2026-12-15-microphone-source-rates.md#stereo-conversion-callback-cost).

## Keep microphone effects on more PipeWire graph rates

The direct microphone supports 22.05, 88.2, 176.4 and 192 kHz through its
48 kHz voice chain. The private graph test keeps the original recorder
through live rate changes. REA and guarded native captures establish
reference support for these rates. The 88.2 kHz measurements also isolate
routing, conversion and combined preset behavior.
[Graph rate and reference evidence](research/2026-12-15-microphone-source-rates.md#882-khz-graphs).

## Refresh the live microphone level

The Microphone page requests activity and level about four times a second
while processing is running. Active polls share the desktop's serial
service worker with profile and device actions. Page changes and Stop
end the fast polling. The desktop and daemon use IPC 30 for the new request.
[Microphone meter verification](research/2026-12-15-direct-microphone-level.md#desktop-refresh).

## Publish and verify 0.50.0

The stable workflow published the tested release commit after the audio and
clean-distribution package checks. All nine public assets matched their
published digests. The AppImage mounted through FUSE, cleaned up its mount,
and passed Dilla’s private character voice checks at 96 kHz on the original
microphone and output. The AUR recipe is available as a release download.
[Public release acceptance](research/2026-12-15-0.50.0-release-acceptance.md).

## Rehearse the 0.50.0 upgrade

The local 0.50.0 build replaced the downloaded 0.49.0 AppImage’s idle
daemon. An explicit handoff kept the original recorder, input, saved
profile and audio defaults, and restored the measured Robot effect on
the new service. Dilla's generated 96 kHz microphone test verified all four
voices and Off on its original input and output with the 0.50.0 candidate.
[Candidate checks](research/2026-12-15-0.50.0-candidate-acceptance.md).

## Keep microphone input choices on their device page

The Yeti page used to inherit the explicit microphone input chosen for a
running headset session. The picker now uses the Yeti’s own automatic or
manual choice and leaves the headset session active until Restart. X11 and
Wayland verify the switch and restore the headset’s manual choice on return.
[Microphone routing verification](research/2026-12-11-associated-microphone-input.md#separate-selections-for-each-gear-device).

## Show the PRO X 2 hardware revision code

The Device page and CLI include the raw hardware revision code alongside
the firmware inventory. The attached receiver reported `0xFF` and
Bootloader 0.02. Its board-revision mapping and the powered headset read
remain open. [Readback and fixtures](research/2026-12-11-firmware-inventory.md#hardware-revision-code).

## Support both advertised LIGHTSYNC Cycle variants

The public 0.48.0 app hid Cycle when a zone advertised only `0x15`.
The development build resolves `0x03` or `0x15` per zone and uses the
matching period and brightness layout. Generated wire tests cover
both layouts in one RAM-only RGB apply and verify readback when
available. The X11 and Wayland fixtures also save the same Cycle
profile across both variants. [Sources and verification](research/device-families.md#lighting-effect-availability).

## Keep the focused Catalogue model visible

The published 0.48.0 AppImage let Tab move focus below the Catalogue list
at 940 × 640. The development build scrolls the focused row into view.
X11 and Weston fixtures tab forward to BRIO 505 and backward to BRIO 4K
STREAM. Both activate the focused row with Enter, and the details change
only on activation. [Catalogue screenshot](images/catalogue-keyboard-focus.png).

## Show the applied character voice while editing a profile

The Character tab shows the effect accepted by the running microphone
service. Edits and saves keep the previous status until a restart or
linked-profile update commits. Bypass reports Off. Stop and uncertain
connection status hide the label. The Character and direct-microphone
fixtures passed 118 commands on X11 and 118 on Weston Wayland. Private
PipeWire service tests verified accepted and rejected changes on the regular
and virtual routes. [Character tab and synthetic screenshot](desktop-design.md#character-voice-control-design).

## Identify the virtual microphone in the title bar

The microphone stop control shows **Virtual mic** while processing goes
through **Logilux Microphone**. The private X11 and Wayland fixtures checked
the label and the native missing-component recovery. An isolated AppImage
fixture exercised the same title bar alongside its direct audio setup.
[Microphone status and screenshots](desktop-design.md#microphone-routing).

## Verify the published 0.48.0 release

All nine public downloads matched their digests. A downloaded AppImage
replaced the idle 0.47.0 daemon and kept an active synthetic recording on
its regular input in a separate handoff. The matching preview verified all
four character voices and Off in Dilla at 48 and 96 kHz using the original
source and output. The release includes the AUR recipe archive.
[Release verification](research/2026-12-15-0.48.0-release-acceptance.md).

## Verify the published 0.47.0 release

All nine downloads matched their published digests. The public AppImage
replaced the old 0.46.0 daemon and kept the generated profile and recording.
The published audio files match the preview that passed Dilla on the
original input and output at 32 and 96 kHz. The public app passed the macro
text editor fixture on X11 and Wayland. The AUR recipe staged from the
published archive. [Release verification](research/2026-12-15-0.47.0-release-acceptance.md).

## Retry playback EQ after the old route closes

Playback EQ keeps the failure visible after cleanup and offers Start on a
compatible output. Direct and virtual PipeWire tests replace the output
with another object of the same name and verify a deliberate restart on
the new object. A failed cleanup still needs Stop.
[Verification](research/2026-12-15-playback-eq-retry.md).

## Keep discard available when switching profiles or closing

The public 0.61.0 package dropped both confirmation clicks during a held
automatic device read. In the native X11 and Wayland fixtures,
**Discard and switch** opens the destination without writing the draft.
**Discard and close** waits for the read, restores the generated camera
to its previous brightness, and closes cleanly. The existing profile
tests still cover a pending foreground save and a removed destination.

## Keep profile and macro saves available during automatic reads

The published 0.48.0 app dropped Save profile clicks while a newly connected
camera's settings read was in progress. The dock and Ctrl+S now share the same
save guard. An in-flight automatic read permits one queued save, and its reply
must still confirm the expected profile revision and content. Synthetic X11
and Wayland fixtures hold the named camera's read for the dock, Ctrl+S and
the disconnected-device card. Other due polls complete normally. The tests
send each input twice and verify three
successive revisions with the requested Playback EQ values.

Save and switch accepts one save during the same kind of read. The profile
switch fixture verifies that the dialog waits for confirmation and opens the
destination after the service has saved the source draft.

The published build also dropped Save macro during the same overlap. Native
fixtures verify that Save macro and Ctrl+S each save one revision and preserve
the recorded steps while changing the repeat mode. The Save macro fixture
reads the label in the footer during the held camera request. A hosted run's
full-window OCR exceeded the fixture's reply deadline.

## Save an edited profile copy during an automatic read

The public 0.61.0 package dropped the Save edited copy click during a
held automatic camera read. The candidate sends one copy after the read
even when clicked twice. Private X11 and Wayland runs preserve the
original profile and open the copy after the service confirms it.
If the copy contains the exact previewed camera values, the source editor
stays open and can still restore the camera. The matching-value regression
exercises the original editor, the saved copy, and the hardware restore.

## Report the linked microphone capture when package validation fails

The generated microphone profile test reports recent capture levels and
quiet runs when the expected gain fails to converge. Sixteen private
Ubuntu 22.04 repeats with the released helper passed, including eight
under CPU contention. The first 0.54.0 release attempt's intermittent
failure remains unexplained. [Release fixture evidence](research/2026-12-15-linked-microphone-release-diagnostics.md).

## Keep the package EQ test streams active through clock changes

The Arch package check timed out while waiting for the selected sink to
return to 48 kHz. A delayed local run reproduced the missing clock after
the fixture's finite tones ended. The fixture now feeds both sinks until
the test finishes. The delayed run measured the same selected stream
after returning to 48 kHz and still checked that the other sink's signal
was unchanged.

## Queue receiver gain changes during device refresh

A hosted Wayland run lost an Apply input gain click when an automatic device
read started. A fixture reproduced the overlap by holding a camera read.
The receiver controls now queue one adjustment behind the read and check the
connection before writing. X11 and Wayland verify the resulting gain and
reject a second click while the adjustment is queued.

## Exercise the 0.49.0 candidate locally

The published 0.48.0 AppImage binary handed off to the local 0.49.0 build
in an isolated PipeWire session. The idle service was replaced, and a
separate active upgrade retained the original recorder and direct input.
An ALSA PipeWire client measured Giant, Chipmunk, Robot and Radio at 48 and
96 kHz on a generated microphone. The native X11 and Wayland fixtures also
exercised Playback EQ retry and the virtual microphone status. A separate
private check verified the direct EQ cleanup guard on a suspended output.
[Release upgrade verification](research/2026-12-15-release-upgrade-ci.md).

## Verify the published 0.49.0 release

All nine downloads matched their GitHub digests. The stable workflow passed
the native package, portable archive, AppImage and AUR recipe checks. The
downloaded AppImage passed all four character voices and Off in Dilla on its
original input and output at 96 kHz with generated audio.
[Release verification](research/2026-12-15-0.49.0-release-acceptance.md).

## Verify the combined 0.47.0 candidate locally

## Exercise the 0.48.0 candidate upgrade

A private upgrade from the downloaded 0.47.0 AppImage to the local 0.48.0
build retained the profile and replaced the idle daemon automatically. An
explicit active restart retained the recorder and original microphone with
the same audio defaults and measured Robot processing on both builds.
[Candidate acceptance](research/2026-12-15-0.48.0-candidate-acceptance.md).

Private X11 and KDE Wayland clients verified text playback. KDE stopped a
macro during its delay when keyboard access ended. A private upgrade from
0.46.0 preserved the profile and a retained recording. The combined fixture
also checks the fallback reason before and after Stop when audio policy is
missing or the graph rate is unsupported.
[Candidate acceptance](research/2026-12-15-0.47.0-candidate-acceptance.md).

## Keep the original service socket identifiable during startup

The client holds the original socket's inode through each connection and
launcher cleanup check. Recreating the pathname cannot reuse that inode
while the client is deciding whether a replacement launched.
[Socket replacement verification](research/2026-12-15-service-socket-replacement.md).

## Restart the audio session after upgrading the direct component

Added a confirmed WirePlumber restart to the in-app recovery for native
installations. Logilux checks the current user service before and after the
restart. Start the effect again to verify routing on the usual device.
[Implementation and verification](research/2026-12-15-restart-audio-session.md).

The AppImage Settings card now offers the same confirmation once the staged
files match and there is no conflicting native policy. In an isolated Arch
guest, restarting WirePlumber alone exposed the policy but left the running
PipeWire process without the portable DSP path. Restarting both services and
PipeWire’s active PulseAudio service let Robot process the regular emulated
ALSA input. The original post-restart recorder received the processed signal
until Stop returned it to dry audio.
[AppImage reload verification](research/2026-12-15-restart-audio-session.md#reload-the-appimage-setup).

## Return microphone Stop before refreshing the device inventory

Stop now returns microphone status directly through service protocol 35.
A private five-second WirePlumber delay previously held the Stop response
until the audio inventory returned. The candidate reported unconfirmed
cleanup in 2.448 seconds and kept the lease journal. A retry verified
retirement and restored dry capture on the same recorder. The public 0.65.0
service handed off the same recorder and profile from protocol 34 to 35.
[Stop response and upgrade verification](research/2026-12-16-microphone-stop-response.md).

## Keep direct microphone recovery visible after Stop

The Microphone page remembers when its last start needed the virtual input
because WirePlumber had yet to load the Logilux policy. After Stop, native
packages keep the sign-out instructions visible and the AppImage keeps its
direct audio setup shortcut. X11 and Wayland verified the stopped state. The
installed 0.45.0 package also passed Dilla’s generated microphone test at 48
and 96 kHz on the original input and output in a fresh private audio session.
[Direct audio retry verification](research/2026-12-15-microphone-direct-audio-retry.md).

## Retry Ubuntu audio-builder package acquisition

The release package preview failed while Ubuntu's mirror served an index
whose size differed from the signed metadata. The Ubuntu audio builders
now use the existing bounded index and package-download retry helper.
A controlled APT status-100 check verified that each acquisition phase
retried and final installation ran once.
[Hosted build failure](https://github.com/jonasthim/logilux/actions/runs/49846689911/job/153594609751).

## Give each package validation target its own release job

The package workflow archives the exact candidate and compiled test fixtures
once. Separate Ubuntu 22.04, Ubuntu 24.04, Fedora, Arch and AppImage
administrator jobs verify the archive and release file digests before running
their existing checks. A failure leaves the other jobs running for diagnosis.
All five must pass before the workflow stages the public release artifact.
The local archive rehearsal preserved all nine 0.53.0 files and fixture
permissions, and both unpack steps rejected a damaged archive. The Fedora
target installed the published RPM, ran the GUI fixture and removed the
package in a disposable container.
The first hosted matrix passed Fedora, Arch and AppImage administrator
checks. Both Ubuntu runners reached the runtime tests and found the fixture
manifest missing. The build now includes the entire fixture directory.
The repaired archive passed all 12 runtime fixture checks locally using the
verified 0.53.0 AppImage runtime.
[Release procedure](releases/README.md).

## Verify the published 0.53.0 downloads and active upgrade

All nine downloads match their published digests. The released AppImage passed
idle and active same-path upgrades to the local 0.54.0 candidate, keeping a
generated recorder connected while the old processor stopped and the new
processor started. [Release acceptance](research/2026-12-15-0.53.0-release-acceptance.md).

## Gate release upgrades against the preceding public build

Release QA now verifies the preceding portable archive before using its app
and audio helper. The Arch check replaces an idle daemon after unlinking its
executable and verifies an active microphone handoff with the same retained
recorder. Local verification passed from public 0.46.0 to the 0.47.0 preview.
[Package upgrade verification](research/2026-12-15-release-upgrade-ci.md).

## Wait for service cleanup before relaunching

The stable 0.46.0 candidate failed during the Arch microphone verification
when its CLI tried to relaunch the service between test phases. Holding the
old service lock without a socket reproduced the same startup failure. The
startup path now waits for the lock or connects to an instance that becomes
available during that wait. A private CLI test verifies the restart window.

## Verify the published 0.46.0 release

All nine downloads matched their published digests. The public AppImage
replaced the old 0.45.0 service and preserved the generated profile. Private
verification confirmed the microphone handoff and signed firmware installation,
including recovery when the firmware reply is lost. Dilla passed on its
original input and output at 48 and 96 kHz. The public AUR recipe passed
staging. [Release verification](research/2026-12-15-0.46.0-release-acceptance.md).

## Verify the published 0.45.0 release

All nine downloads matched their published digests. The public AppImage
replaced the idle 0.44.0 service and preserved the generated profile. The
shipped app, audio helper and DSP match the hosted preview tested against
emulated LIGHTSPEED pairing and unpairing. The public AppImage also passed
Dilla’s generated microphone test at 48 and 96 kHz on the original input and
output. The AUR recipe staged from its public archive. The hosted AUR registry upload was skipped.
[Release verification](research/2026-12-14-0.45.0-release-acceptance.md).

## Rehearse the combined 0.54.0 upgrade and Dilla microphone

The public 0.53.0 AppImage passed idle and active installed-path upgrades to
the combined local 0.54.0 candidate. Dilla kept its original capture stream
and playback route through Start, all four character voices and Off on a
generated 192 kHz PipeWire graph.
[Private rehearsal](research/2026-12-15-0.54.0-private-rehearsal.md).

## Verify the published 0.44.0 packages and Arch audio upgrade

All nine public downloads matched their recorded digests. The public
application, audio helper, DSP and WirePlumber policy matched the hosted
preview tested in Dilla at 48 and 96 kHz. A native upgrade from 0.27.0
replaced the idle daemon and kept the saved profile. With Robot active,
the old daemon kept processing until explicit Stop. After WirePlumber
loaded the new policy, the new daemon processed the original source while
the retained recorder and audio defaults stayed the same.
[Release verification](research/2026-12-14-0.44.0-release-acceptance.md).

## Verify the published 0.43.0 packages and microphone handoff

All nine downloads matched their published digests. The AppImage runtime
matched its provenance record. The native packages, portable archive and
AppImage carry the same application, audio helper and WirePlumber policy.
The public 0.43.0 binaries passed the Dilla check on the regular input and
output at 48 and 96 kHz, and a private upgrade from 0.42.0 kept the recorder
connected during the replacement.
[Release verification](research/2026-12-14-0.43.0-release-acceptance.md).

## Retry AUR publication from a stable GitHub release

A missed AUR upload can be retried after the GitHub release has finished.
The checkout reads the published recipe and verifies the download digest and
the portable archive's source URL and checksum. The published 0.42.0 recipe
passed read-only staging. Generated negative cases reject altered assets,
prereleases, drafts and unexpected archive members. An isolated Git remote
verified the first upload, an update and an identical retry. Retrying an older
upstream version, a recipe changed by an AUR maintainer at the same version,
or a recipe that would drop the AUR epoch leaves the remote commit intact.
Live AUR publication requires the repository's configured
AUR account. [Release workflow](releases/README.md#optional-aur-publication).

## Install runtime dependencies for prebuilt desktop CI fixtures

The build job still installs the compiler toolchain and development headers.
The desktop, device, audio and camera jobs use the verified artifacts from
that build and install their runtime libraries and fixture tools. A hosted
audio workflow previously spent nearly 29 minutes downloading 137 MB of
packages, including CMake and the Clang development headers.
[Hosted dependency log](https://github.com/jonasthim/logilux/actions/runs/49289327367/job/151656476798).

## Show why playback EQ is stopping

A paused private Pulse server reproduced a stopping state with no cause
until route cleanup finished. The development service publishes the monitor
error with the stopping state and still records the final cleanup result.
Headphones shows that error beside **Stopping EQ** and uses the running
revision for start and update feedback. All eight playback-route tests and
fourteen desktop state tests passed. The playback-route suite also passed on
Ubuntu 22.04 using the published 0.45.0 helper. Native X11 and Weston Wayland exercised
the updated status with fixture data.
[Desktop status](desktop-design.md#headphones-09-candidate).

## Keep large service replies from delaying other clients

The service sends replies in short, nonblocking passes and resumes each reply
at the last byte sent. Pending reads, replies and the outstanding firmware
check share a bounded connection limit. The service expires replies that
stay blocked for two seconds and sends the shutdown acknowledgement before teardown.
The private-socket regression pauses a large profile snapshot, reads the
service status from a second connection and resumes the original snapshot.
Both replies retain their original request IDs and complete content.

## Keep the local service responsive while clients send requests

The service reads incomplete socket requests in short passes and dispatches
one complete request at a time. The 500 ms window starts when a frame needs
more bytes and expires even if the remaining bytes arrive before the next
read. The peer check, request size limit and dispatch deadlines still apply. A live private-socket regression verified that one client receives
a reply while a second client's earlier request is incomplete, then both clients
receive their own results when the earlier request finishes.

## Measure fractional alignment at 44.1 kHz

A conversion impulse comparison predicted the fractional correction used
for each isolated Blue VO!CE stage and for Broadcaster 1. Applying those
corrections to the packaged Logilux replay reduced the measured difference
on both synthetic stereo inputs. The existing EQ position had the lowest
or tied RMS error among six positions at both 44.1 and 48 kHz. Full-chain
waveform agreement and physical speech remain open.
[Alignment and EQ-order measurements](research/2026-12-13-microphone-capture-formats.md#conversion-delay-and-eq-order).

## Compare Wayland text macro delivery on KDE and GNOME

The isolated KDE keyboard portal granted one session and delivered text, a
euro sign, an emoji and Return to a focused GTK field. Dismissing a later
prompt left the field intact. GNOME 50.1 granted keyboard access and accepted
the keysym calls. Two runs dropped the initial letter and emoji. A complete
Shift press and release restored the initial letter, while the emoji still
produced zero events. These were isolated keyboard probes. Physical desktop
acceptance remains open.
[Wayland portal verification](research/2026-12-14-wayland-text-portal.md).

A follow-up on GNOME Shell 46.2 and 50.1 delivered the complete Unicode
string and line break to a focused GTK 4 editor using its default input
method. The same editor's buffer stayed empty with GTK's simple input
method on both versions. These isolated probes left released GNOME macro
playback support unchanged.
[GNOME input-method follow-up](research/2026-12-14-wayland-text-portal.md#gnome-input-method-follow-up).

## Keep the direct microphone dry when all effects are off

At graph rates that need conversion, the old direct plugin still reshaped
samples with every Blue VO!CE stage off and Character set to Off. The
service now reports this configuration as **Bypassed** and the direct
plugin forwards the original graph samples. Mono and stereo tests check
sample words at 32, 44.1, 48 and 96 kHz. The private service retained the
selected input at 44.1 and 48 kHz, and native X11 and Wayland verified the
bypass status with the Processing switch enabled. Separate guarded native captures
record the remaining difference in active processing at 44.1 kHz.
[Capture comparison](research/2026-12-13-microphone-capture-formats.md#stereo-waveform-and-dry-path-follow-up).

## Verify the published 0.41.0 packages and Dilla microphone

All nine public downloads matched the published digests. The AppImage
passed Dilla's generated-audio microphone check at 48 and 96 kHz on the
existing input and output. A read-only candidate check read mixer gain and
mute on the physical PRO X 2 receiver while the headset was disconnected.
[Release verification](research/2026-12-14-0.41.0-release-acceptance.md).

## Verify the published 0.42.0 downloads and audio handoff

The nine downloads matched their public digests, including the AppImage,
native packages and AUR recipe. The public AppImage passed Dilla tests at
48 and 96 kHz. A private upgrade from the public 0.41.0 AppImage retained
the same recorder and regular microphone through the service handoff.
[Release verification](research/2026-12-14-0.42.0-release-acceptance.md).

## Release the service instance lock after shutdown

Hosted headless CI reported that a replacement service could not open the same
state directory after its predecessor stopped. Keeping a duplicate of the
predecessor's lock descriptor reproduced the failure. The daemon now explicitly
unlocks after the socket, store and service-owned workers have been released,
including when a concurrently started helper still shares the old descriptor.
The microphone recovery check keeps the duplicate open while it starts the
replacement and verifies that the replacement sees the pending cleanup.

## Published 0.22.0 and 0.25.0 package records

The archived releases each still serve all nine named files. A fresh download
matched all nine published digests and all eight entries in each release's
checksum manifest. The notes preserve the desktop and kernel tests run at
publication. [0.22.0 public downloads](research/2026-12-11-0.22.0-release-acceptance.md) · [0.25.0 public downloads](research/2026-12-12-0.25.0-release-acceptance.md).

## Verify the published 0.40.0 packages and Dilla microphone

All nine public downloads matched the release digests. The AppImage
recognized an older staged policy, updated the three audio files and then
removed the portable setup in a private home. The published build switched
among the character voices and Off in Dilla at 48 and 96 kHz on the regular
audio input and output.
[Release verification](research/2026-12-13-0.40.0-release-acceptance.md).

## Verify cleanup when direct microphone startup fails

A direct microphone helper can attach effects before sending readiness.
Start and automatic recovery now verify an unfinished graph has detached.
The service keeps unresolved cleanup available under Stop microphone.
The service verifies a retained graph on its original PipeWire socket after
restarting, including when PipeWire reaches it through an ordered list of
sockets. When the original PipeWire daemon has exited, the recorded process
identity can confirm retirement. WirePlumber cancels pending attachment before
it acknowledges retirement. Legacy export recovery tracks its own cleanup
failures independently of microphone processing errors.
[Microphone startup and recovery checks](research/2026-12-13-direct-microphone-input-handoff.md#cleanup-when-the-helper-fails-before-readiness).

## Keep microphone endpoint recovery in release verification

A private dual-server test now runs in the Arch release rehearsal. It
retains the startup recording and finds Robot in that capture. The check
keeps the processed window even when timeout cleanup restores the dry input
before the recording is analyzed.
The service connects through an ordered fallback, retains the original
socket record while that server is alive and detach is unconfirmed, and
clears it after the server and socket disappear. The local rehearsal used generated audio and the
default test server stayed up.
[Running the audio check](../CONTRIBUTING.md#microphone-endpoint-recovery).

## Keep a ready direct microphone during input handoff

Restart timed out after starting the new input when the previous helper
stalled while closing. The worker now keeps the verified new input after it
reaps the old helper and checks that the replacement is still live. A private
PipeWire session confirmed Robot moved to the new input while both recording
clients and the default audio routes stayed in place.
Development IPC 25 returns the verified microphone status before the next
audio inventory refresh. The service upgrade check catches a client or
daemon using the earlier reply format.
[Input handoff checks](research/2026-12-13-direct-microphone-input-handoff.md).

## Calibrate the AM factory preset

The native AM capture was identical with Release at 130 and 270 ms. The
factory preset now loads 270 ms in Logilux to use the measured recovery.
The generated full-chain RMS error fell from 0.004089 to 0.0000523.
A three-window regression covers the normal microphone pipeline with
small reads. The other factory outputs matched the earlier measurements.
[AM comparison](research/2026-12-13-native-voice-multiband.md#am-factory-noise-recovery).

## Keep the AppImage audio warning after updating the files

On a host with Logilux 0.27.0 installed, the 0.41.0 AppImage reported a
mismatched native WirePlumber policy. Settings now tells users to match the
native package to the AppImage before signing out. After the staged files
match, the update notification still reports native policy precedence.
Isolated X11 and Wayland flows verified the warning with a synthetic older
policy. The ordinary update and removal flow passed with a matching policy.
[Settings screenshot](images/appimage-audio-setup/settings-direct-audio.png).

## Verify late audio policy loading and detect duplicate owners

A separate WirePlumber profile loaded the existing Logilux policy while a
private recording was open. The recorder measured Robot on the same input
and returned to dry audio after Stop. Loading a second copy reproduced
ambiguous policy metadata. The audio helper now reports the conflict instead
of accepting the last marker it saw.
[Policy ownership verification](research/2026-12-15-wireplumber-policy-ownership.md).

## Detect stale AppImage audio setup

The 0.38.0 AppImage reported audio setup as installed after the staged
module and policy were replaced with the older native files in an isolated
home. Settings now identifies missing or different staged payloads and
offers an update. It also identifies a different native policy in standard
system locations. [Portable setup checks](research/2026-12-13-portable-audio-setup.md).

## Keep the last verified surround curve if a stream moves during Update

A generated 5.1 player moved after the service checked its attachment but
before the active helper received the saved update. The helper used to stop
when it could no longer verify the new curve. It now restores the previous
curve after WirePlumber confirms that the graph has detached. The same player
resumes that curve when it returns to the selected output. The saved update
can then be applied and verified on the existing session.
[Surround update verification](research/2026-12-11-spatial-playback-integration.md#moving-during-an-eq-update).

## Keep direct surround on more PipeWire graph rates

The released DSP refused 44.1 and 96 kHz graph rates, so a matching
player on the selected headset fell back to the virtual output. The
development DSP converts the measured filters at setup and runs on
44.1, 48, 88.2 or 96 kHz graphs. Private service tests measure both
surround layouts on the original output. Changing the clock during a
7.1 recording now verifies the same player's reattached graph and last
applied curve.
[Graph rate verification](research/2026-12-11-spatial-playback-integration.md#surround-on-other-graph-rates).

## Verify direct surround when WirePlumber restarts

Private 5.1 and 7.1 sessions replace WirePlumber while the original player
and PipeWire server stay open. The release checks verify that the same
player and output retain the applied 6 dB curve while a saved 9 dB draft
remains pending. [Surround policy recovery](research/2026-12-11-spatial-playback-integration.md#recover-after-a-wireplumber-restart).

## Show when the selected output loses its surround stream

The direct route now rechecks WirePlumber’s attachment receipt. Headphones
shows when a compatible stream is missing or the receipt cannot be checked.
The saved profile remains editable and Stop stays available. A private
service check moves the original 5.1 and 7.1 streams to another output and
back, verifying that the last applied gains return on the same stream.
[Direct surround activity checks](research/2026-12-11-spatial-playback-integration.md#surround-activity-after-a-stream-moves).

## Allow time for the direct surround receipt

The helper can acknowledge its lease while a separate PipeWire connection
still reports an inactive receipt. The service now waits within the same
attachment deadline. Direct surround starts after attachment is confirmed.
If the receipt stays inactive, the helper must release its lease before the
virtual output starts. Synthetic helper tests exercise both results.
[Surround startup checks](research/2026-12-11-spatial-playback-integration.md#recovering-from-a-late-surround-helper).

## Restore direct stereo EQ after WirePlumber restarts

A private service session reproduced direct stereo EQ failing after an
isolated WirePlumber restart. Logilux now reacquires the graph on the
original output and verifies the last applied curve. A newer saved curve
still requires Update EQ. Stop cancels recovery. The private service
fixture and desktop flow exercise the retained output and settings.
[Stereo EQ recovery](research/2026-12-11-in-place-audio-processor.md#recover-after-a-wireplumber-restart).

## Verify the public 0.39.0 AppImage audio routes

The published AppImage reacquired direct stereo EQ after the isolated
WirePlumber restart. It kept the original output and restored the applied
6 dB curve while the saved 9 dB edit remained pending. Dilla kept its
original input and output while measuring each character voice and Off.
All nine public downloads matched the published digests.
[Release verification](research/2026-12-13-0.39.0-release-acceptance.md).

## Keep the service responsive during firmware lookup

The firmware lookup now runs on a separate worker. A private service
test held fwupd's inventory response and confirmed that macro cancellation
still completed. A generated USB replacement invalidated the pending check.
The desktop command queue stays available too. X11 and Wayland verified the
pending label and results. The connected StreamCam and PRO X 2 returned the
same fwupd result in 0.40.0 and in the candidate.
[Firmware lookup verification](research/2026-12-13-firmware-check-responsiveness.md).

## Confirm the firmware device again before showing offers

Logilux checks that fwupd still reports the same device ID and installed
version after reading upgrades. It shows ambiguity if the inventory no longer
identifies exactly one entry. The 0.44.0 AppImage returned a stale offer when
a private fwupd fixture replaced the matching entry during a check.
[Lookup evidence](research/2026-12-11-firmware-inventory.md#linux-update-discovery).

## Install one selected firmware upgrade from the CLI

The development CLI checks the starting version, downloads the selected fwupd
upgrade over HTTPS and verifies its SHA-256 checksum. It reinspects the
cabinet and the USB and fwupd device before requesting system authorization.
The private CLI fixture exercises verified installation and a staged result,
and rejects unsigned details, a changed offer and a wrong checksum before it
requests installation. A separate real fwupd test upgraded its emulated camera
from 1.2.2 to 1.2.4. Physical installation acceptance is open.
[Firmware installation evidence](research/2026-12-11-firmware-inventory.md#install-one-fwupd-upgrade).

## Confirm and follow an update from the Device page

The Device page offers a confirmation for one eligible version. The service
binds approval to the checked USB connection, fwupd device ID and upgrade
checksum, then exposes progress without keeping the UI waiting for the update
reply. Private system-bus tests cover changed offers, re-enumeration, duplicate
requests, restart protection and verified readback. The desktop uses IPC 28
for firmware approval and progress. A separate end-to-end fixture uses real
fwupd and a private HTTPS remote. It reproduced a rejected cabinet whose
checksum record included the remote ID, then verified the update after the
parser accepted that matching record. When the fixture drops D-Bus during the
simulated write, Logilux holds its reservation until the original fwupd
process exits. The two shutdown requests and a second install stay blocked
while it waits. Peer tests cover the USB device changing during final readback
and instructions from a device that requires manual update mode.
[Firmware installation evidence](research/2026-12-11-firmware-inventory.md#install-one-fwupd-upgrade).

A Wayland check clicked **Confirm firmware update** as an automatic device
read began. The confirmation stayed open without sending the install
request. The desktop now defers automatic reads while the confirmation
is open on the selected device. The scheduler regression verifies that a
due read waits and resumes after dismissal.

A later Wayland run lost the **Install** click before the confirmation
opened. The version review opens during an automatic device read, and
the confirm button waits for that read to finish. The native fixtures
hold a camera read and verify that the review opens and the installation
only starts after the read finishes and the user confirms.

## Keep explicit service restart approval with the queued action

The desktop now queues each approved restart with its inspected service peer.
A startup status refresh and an earlier queued command run before the explicit
restart. The worker regression exercises those calls followed by the restart
and a later refresh. The upgrade fixture checks that clicking Restart still
sends one shutdown to the older service and opens Gear after the handoff.

## Report the executable build during upgrades

`logilux --version` reports the executable's package version before state
initialization. A CLI test passed with HOME and XDG_STATE_HOME unset and
confirmed the private runtime directory was left empty. All seven CLI tests
passed. The package checks exercise the flag and compare the AppImage output
with the intended release version.

## Verify microphone upgrades across service protocol versions

The shared upgrade fixture discovers each running service's build and protocol
from its bootstrap response. The public 0.35.0 and 0.36.0 AppImage pair passed
on protocol 24. The public 0.41.0 AppImage and the local 0.42.0 preview passed
across protocols 25 and 26. The [preview source](https://github.com/jonasthim/logilux/commit/4fa20231b510f124f38a9f86ec1b78eef26f28e4)
kept the same generated source, capture stream and defaults. Robot stayed
active when automatic replacement was refused. Explicit Stop returned the
recorder to dry audio, and the new service reopened the saved profile and
restored the effect. The preview also passed the separate retired-endpoint
check with two PipeWire servers. These tests used generated audio.

The published 0.27.0 and 0.43.0 AppImages also passed from IPC 21 to 26.
Only the profile's schema identifier changed. The current WirePlumber
policy kept the regular recorder connected through the handoff. The older
policy kept the regular recorder dry while the verified virtual input carried
Robot. Both routes preserved defaults and returned to their initial endpoints
on Stop. The desktop now explains how to reload the policy after an update.
[Older audio upgrade](research/2026-12-14-0.27-to-0.43-audio-upgrade.md).

## Report direct microphone activity on the selected input

A background-running PipeWire source can have no recorder. The direct audio
helper now checks for an outgoing capture link on the selected source. The
microphone page and title bar distinguish waiting from processing. Private
PulseAudio, ALSA and Dilla mic tests verify the transitions without changing
endpoints. X11 and Wayland both verified the updated controls.
Only active recording links count as live. The status becomes unknown if an
activity query expires, while saved updates and Stop remain available.
A direct input disconnect reports which endpoint was lost. A synthetic
replacement with the same name keeps its dry signal until explicit Start.
[Microphone activity checks](research/2026-12-13-direct-microphone-activity.md).

## Show the processed level on the regular microphone

The existing level readout takes its peak from the PipeWire effects graph.
Logilux shows the level while a recorder uses the regular input, including in
bypass. Each recovered graph receives a fresh meter, and Stop clears the
readout. The private graph test compares the reading with the original
recorder’s PCM and checks a live limiter change. Older DSP modules continue
processing with the readout hidden.
[Direct microphone level verification](research/2026-12-15-direct-microphone-level.md).

## Recover from a brief microphone graph interruption

A brief incompatible rate used to stop the microphone worker even if the
normal graph returned. The worker now retries within its existing recovery
window on the original input and replaces an unresponsive effects helper.
Stop cancels recovery. A private
retained-recording check switches through an unsupported rate, restores the
Robot effect automatically, then verifies that Stop cancels recovery. The
clock reader skips profiler samples from unrelated drivers. ALSA duplex and
Dilla loopback checks confirmed recovery with both streams still connected.
[Microphone graph evidence](research/2026-12-13-microphone-graph-recovery.md#transient-clock-recovery).

## Keep direct microphone effects on a 32 kHz graph

The direct effects processor now converts 32 kHz graphs to its 48 kHz
clock and back. Logilux can reopen the same microphone's effects during a
recording or between recordings when PipeWire selects 32 kHz. A 24 kHz graph
still reports that effects could not be restored. The tests cover the
retained recorder, automatic rate selection, and ALSA capture on the regular
input. [Microphone graph evidence](research/2026-12-13-microphone-graph-recovery.md#32-khz-graphs).

## Keep microphones with different source rates on the original input

The service previously sent a 32 or 96 kHz input to the virtual microphone
before asking PipeWire whether direct processing was available. Start now uses
the native helper’s live graph check. Restart still checks the requested input
and applies settings through the verified graph. The private service test
exercises four matching source and graph rates and a 96 kHz source on a 48 kHz
graph. [Source and graph rate checks](research/2026-12-15-microphone-source-rates.md).

## Keep direct microphone effects at 16 and 24 kHz

The Rust microphone filter now accepts 16 and 24 kHz PipeWire graphs through
its 48 kHz voice chain. Private tests kept the original input for generated
mono and stereo capture. Robot recovered while the same recorder stayed open
through graph rate changes, and Stop removed processing. Dilla measured all
four character voices and Off at both rates on its original input and output.
Initial Start on an unsupported 12 kHz graph still offers the virtual route.
[Source and graph rate checks](research/2026-12-15-microphone-source-rates.md#16-and-24-khz-graphs).

## Recover direct microphone processing after graph changes

The 0.37.0 build added 96 kHz PipeWire graphs through the 48 kHz
microphone processor. It checks the graph before reporting live processing
and restores the last applied settings on the same input if the graph is lost.
Private service and ALSA checks verified processed PCM, capture continuity,
a reported failure at 32 kHz during and between recordings, and recovery at
a supported rate. The audio helper matches each control reply to its request
so a delayed reply cannot affect the next graph check. The running source
clock is checked independently of the configured default. An unforced
48→96 kHz switch replaced the effects lease, and 32 kHz reported a failure.
Dilla's private loopback passed all four voices and Off at 96 kHz through
the original input and playback output.
[Microphone graph evidence](research/2026-12-13-microphone-graph-recovery.md).

## Probe an explicitly selected receiver from the CLI

`logilux probe RECEIVER_ID` now reaches the existing selected-device read.
The earlier command parser rejected the ID before contacting the service.
A private two-receiver fixture verifies that a missing or incomplete ID
queues no read and that the exact ID probes only the selected receiver.
A read-only check on a physical PRO X 2 USB receiver reached the headset
adapter and reported that the wireless headset was offline.

## Read receiver pairings when the Device page opens

The Device page reads stored pairings on supported legacy LIGHTSPEED
receivers on entry and after a reconnect. Read failure clears the rows
and leaves **Refresh pairings** available. Pairing and removal still require
confirmation. Refreshing another receiver preserves a current approval for
the first one. [Receiver inventory checks](research/2026-12-12-lightspeed-pairing-reference.md#legacy-receiver-inventory).

## Keep automatic hardware restoration on its original connection

A simulated wheel replacement kept the same saved device ID but received the
old profile's fallback range. The service now retires that restore and checks
the original HID++ connection or wheel driver attribute again before writing.
The tests cover periodic discovery, immediate focus loss, shutdown, and retry
after a temporary read failure on the same connection.
[Connection verification](research/2026-12-13-profile-restore-connection.md).

## Preserve outside DPI and polling rate changes

When a linked application profile releases a mouse, Logilux compares the
live DPI axes and polling rate with the values the profile could have
written before restoring the fallback. The verification fixture exercises
a clean restore and outside changes even when the saved fallback is
unsupported. Lost replies and failed readback preserve only the attempted
value and any previously owned value. The fixtures cover a Y-only change
and outside polling-rate changes. Paired-unit readback also verifies that a replacement receives no DPI,
polling-rate or lighting zone writes from the previous profile.
[Mouse profile verification](research/2026-12-11-hidpp-profile-apply.md#dpi-and-polling-rate-release-verification).

## Preserve outside wheel range changes

Leaving a linked game or stopping the service preserves a steering range
changed by another tool. The restoration checks both the connection and the
range the profile could have written before applying the fallback.
[Live range verification](research/2026-12-13-wheel-range-outside-change.md).

## Keep independent HID++ settings available after a timeout

Manual Apply keeps the outcome of each setting and can continue after a
transport error on the verified original device. It checks onboard mode
again and never repeats the uncertain command. Wire fixtures verify partial
success and refusal when the connection or control mode changes.
[Apply verification](research/device-families.md#user-flow).

## Wait for current devices before hardware actions

Apply and lighting mode controls wait for current inventory. The worker
rejects stale queued lighting changes and button-macro arming requests, and
retires their replies when a connection changes mid-operation. The lighting
service rechecks the selected HID++ connection before publishing readback.
[Device refresh checks](research/2026-12-13-device-action-hotplug.md).
## Keep verified PRO X 2 settings after a partial read

An invalid battery reply previously stopped the headset probe before it
could show sidetone. Protocol 34 can carry an unavailable battery alongside
verified settings, and the desktop clears the old battery percentage.
Synthetic headset and desktop tests cover the fault and the retained
settings. The public 0.64.0 service upgraded to protocol 34 with its private
saved profile intact.
[Partial headset acceptance](research/2026-12-16-pro-x2-partial-read.md).

## Clear the PRO X 2 charging indicator at charge completion

The headset state reader now distinguishes active charging from completed
charge. A synthetic transport covers all four documented protocol statuses.
A separate physical read across two private service instances matched the
battery response bytes to the reported percentage in eight requests. This
short run did not reproduce the variation seen across earlier Gear tests.
[Battery verification](research/2026-12-16-pro-x2-battery-state.md).

## Bind PRO X 2 commands and battery readings to the observed receiver

Battery, firmware and saved headset settings use the same command lock and
connection checks. A reused hidraw path cannot carry a previous observation
or battery value. Synthetic tests cover lock timeout, replacement before and after a receiver
command, and stale battery on same-ID reconnect.
Read-only checks on the connected receiver and headset verify normal access.
[Receiver connection checks](research/2026-12-13-pro-x2-connection-verification.md).

## Report a busy webcam without restoring an untouched format

A second preview opener could report pending cleanup after the driver had
already refused the initial format change. The helper now reports the busy
camera and skips restoration on that path. If an earlier negotiation
changed the format, the helper still restores it. Kernel-boundary fixtures
exercise both cases and retry.
[Busy StreamCam verification](research/2026-12-13-busy-camera-preview.md).

## Keep webcam preview running through a truncated payload

An unflagged truncated MJPEG image or YUYV row now consumes the same discard
budget as driver-flagged and empty buffers. The preview keeps the current
frame, requeues the buffer and waits within the original deadline. The
private camera helper fixture checks damaged JPEGs at startup, during live
capture and through exhaustion and cleanup.
[Preview recovery tests](research/2026-12-13-camera-payload-recovery.md).

## Keep webcam preview running when a camera returns an old frame size

Logilux 0.56.0 stopped a 720p preview when a generated UVC camera delivered a
complete frame at 320 × 240. The development helper requeues bounded MJPEG
frames with mismatched dimensions and waits for the next valid frame under
the existing deadline and discard limit.
[MJPEG resolution mismatch](research/2026-12-13-camera-payload-recovery.md#recover-after-an-mjpeg-resolution-mismatch).

## Use the measured de-popper and de-esser in microphone processing

The shared 4:1 multiband stage uses narrower detection filters, wider gain
filters and linked attack and release smoothers. The microphone adapter
adds one 32-frame block to the native 128-frame delay. All buffered cleanup
stages together add 34 ms. Mixed synthetic 48 kHz mono captures check both
bands and two timing changes. All 919 workspace tests passed. Private
PulseAudio and ALSA PipeWire PCM clients verified both bands on the same
synthetic microphone stream while preserving the other tone and audio
defaults. The Character page reported the new delay in both desktop
fixtures. Across 2,880 guarded native calls, the two full preset captures
matched the Rust chain at 0.000102 and 0.000088 RMS error after aligning the
extra 352 application frames. Physical speech and wider preset coverage remain
open. [Captured mixed transients](../tests/fixtures/native-cleanup-bands/README.md)
· [Full preset captures](../tests/fixtures/native-cleanup-presets/README.md).

## Share gate, compressor and limiter gain across stereo microphone channels

Guarded Windows captures localized shared stereo dynamics to the gate and
compressor and the limiter. The direct Rust stream now links those stages
while keeping separate audio on both channels. Private recording tests verified
shared limiter gain, channel separation and Stop on the same input at 44.1
and 48 kHz. A full-preset synthetic comparison shows lower stereo waveform
error. The existing mono reference fixtures pass. Distinct test tones check
for channel mixing, and the complete stereo voice chain matches the gate
and compressor block processor across irregular reads. The Arch package
check exercises all four voices and Off over the original ALSA PipeWire
input at both graph rates. A stale WirePlumber component no longer reports
that linked stereo is available. The mono route can still use that component.
[Stereo measurement and routing checks](research/2026-12-13-linked-stereo-microphone.md).

## Keep direct microphone effects on 44.1 kHz inputs

The direct PipeWire filter accepts 44.1 and 48 kHz. A 44.1 kHz graph converts
between its existing rate and the 48 kHz Rust voice stages without creating
another input. Unit tests verify stable pitch and gain, alias rejection and
sample order across different callback sizes. Private service and stereo
recording checks verify that the regular source stays selected. The native
reference also processed 44.1 kHz and showed linked stereo dynamics.
[Capture format and reference verification](research/2026-12-13-microphone-capture-formats.md).

## Wire the recovered noise bands into microphone processing

The development microphone path now uses the 32-band model. Falling-noise
and zero-attenuation captures pass through the normal stream, and native
tone and harmonic onsets match at their measured windows. The profile's
Release value adjusts gain recovery. Digital mute preserves calibration,
verified against the same amount of uninterrupted background noise with and
without high-pass filtering. Noise reduction adds 1,024 samples of buffering. The desktop reports about 31 ms
with gate/compression and limiting also enabled.
The full workspace passed 917 tests. Isolated PulseAudio and ALSA PipeWire
clients verified the routed signal without changing the device list or defaults.
[Native model research](https://github.com/jonasthim/logilux/pull/139).

## Reuse the microphone noise transform tables

Optimized builds processed the same generated 48 kHz input with
bit-identical mono and stereo output. The isolated noise stage took about
29% less time in mono and 30% less in stereo on the test host. The full
chain took about 13% less in mono and 19% less in stereo.
[Processing measurements](research/2026-12-13-noise-fft-performance.md).

## Recover the first X11 window when its map request is missed

A private X11 window manager ignores the initial map request for Logilux.
The previous build stayed hidden. The recovery checks actual X11 map and
minimize state, confirms the window belongs to Logilux and retries once.
The fixture also holds an iconic window unmapped through the recovery deadline.
The intermittent
Openbox startup in the hosted desktop check has no confirmed cause.

## Keep pending microphone changes with the running session

The service compares the microphone settings saved for the running profile
and device with the session’s settings. A new desktop window receives the
same pending status. An unrelated profile or device edit leaves the current
session alone. Restart clears the pending status when the service reports
that the session uses the saved settings.

Private PipeWire checks passed with the virtual microphone and with direct
AUX0 processing. The direct check used a new client and kept the same input
and device list. X11 and Weston Wayland fixtures passed for profile
switching, character presets, input selection and restart recovery.
[Microphone while editing another profile](images/microphone-restart/other-profile-no-restart.png)

The hosted 0.32.0 AppImage preview passed the four character voices and Off
in Dilla’s private mic test. A read-only check on the connected PRO X 2
confirmed that both its original input and output support direct processing.
[Direct audio retry](research/2026-12-13-0.32.0-candidate-acceptance.md#direct-audio-and-dilla-retry).

## Publish and verify Logilux 0.38.0

GitHub Actions published 0.38.0 after the clean distro checks. All nine
public downloads matched the release-page digests. The AppImage version
and runtime provenance passed, and the native packages, portable archive
and AppImage contain matching audio components. The release includes the
AUR recipe.
[Release verification](research/2026-12-13-0.38.0-candidate-acceptance.md#stable-publication-and-downloads).

## Publish and verify Logilux 0.37.0

The public release workflow passed clean-install checks on four Linux
distributions. Nine public downloads matched their digests and checksums.
The AppImage reported the expected version and carried matching audio
components across formats. The hosted preview preserved a private 0.27.0
profile and persistent selection through automatic service replacement.
[Release verification](research/2026-12-13-0.37.0-candidate-acceptance.md#stable-publication-and-downloads).

## Publish and verify Logilux 0.36.0

All nine downloads matched the stable release's asset digests and the
packaging checks passed on four clean distributions. The public AppImage
retained an active recorder through the 0.35.0 service handoff. It also
processed the character voices on the original stereo input at 44.1 kHz.
Physical speech and live calls remain open.
[Release verification](research/2026-12-13-0.36.0-candidate-acceptance.md#stable-publication-and-downloads).

## Publish and verify Logilux 0.35.0

The stable workflow passed its audio and clean-distribution tests.
All nine public downloads matched their digests, and the AppImage's binaries
matched those tested in Dilla 0.2.0-alpha.36. Two isolated Dilla mic tests
verified all four character voices and Off through the regular input and
output. The service saved each profile revision and restarted effects while
Dilla kept both running streams. Separate tests with the downloaded AppImage
verified the direct microphone route through PulseAudio and ALSA PipeWire PCM.
[Release and audio verification](research/2026-12-13-0.35.0-release-acceptance.md).
The synthetic camera reconnect check waits for the next desktop status and
readback before checking that the draft survived.

## Publish and verify Logilux 0.34.0

All nine release assets matched their public digests and the tagged source.
The AppImage matched the Dilla preview and repeated all four effects and Off
on the synthetic input with PulseAudio and ALSA. The extracted preview
replaced the old service when idle. During live audio it preserved the old
route until explicit Stop, then opened the new service with both profiles.
[Release verification](research/2026-12-13-0.34.0-release-acceptance.md).

## Publish and verify Logilux 0.33.0

The stable workflow published nine verified assets, including Debian, RPM,
AppImage, portable and AUR recipe downloads. The published AppImage’s audio
helper and DSP matched the preview used in Dilla’s private mic test. The
public files passed all four character voices and Off on the original input
with PulseAudio and ALSA PipeWire PCM recorders.
[Release verification](research/2026-12-13-0.33.0-candidate-acceptance.md#stable-publication-and-downloads).

## Keep manual Apply on the verified HID++ device

The service verifies the current HID++ connection immediately before each
DPI, rate and lighting write, and checks the paired unit before reporting a
setting as applied. A simulated receiver replaced the mouse during DPI and
rate reads, after a DPI write, and between lighting zones. Apply stopped
sending setters and kept the earlier confirmed settings in its report.

## Read the full range on extended DPI mice

Logilux now reads the complete advertised range stream for each supported
axis. A generated wire test covers a range word split between replies and a
DPI change that retains the High lift-off distance. The setter is withheld
when a reply identifies another axis or page, or the stream has no terminator.
[Verification and device reference](research/2026-12-13-extended-dpi-pages.md).

## Edit DPI using the mouse’s advertised steps

Sensitivity now uses the same discrete values for the slider and number field
after a hardware read. A saved stage outside those values stays visible until
the user accepts a replacement. On extended HID++ mice, stage values must
be valid on both axes. X11 and Wayland fixtures passed with uneven steps,
different per-axis lists, a normal profile save and no hardware commands
from editing.
[DPI verification](research/device-families.md#advertised-dpi-steps)

## Bind microphone Start and Restart to the saved profile revision

The development desktop submits the revision it displayed with each
microphone Start and Restart. The service rejects a stale revision before
opening a source or changing a running audio graph. Replies identify the
applied baseline profile, device and revision. The desktop checks those
fields before confirming a running session. This uses IPC 27 and retains
profile schema 11.

A private generated-audio test against the public 0.42.0 AppImage accepted
a Start from revision 2 after revision 3 had been saved. The development
build rejected that request and started only with revision 3. A separate
linked-microphone test kept the running export and its PipeWire identity
when a stale Restart was rejected. A private handoff from the published IPC
26 build to the development IPC 27 build kept the same recorder, source and
audio defaults across an explicit restart. The restart fixture also passed on
X11 and Weston Wayland.

## Confirm microphone Start and Restart on the requested input

The desktop now checks the reported input and active state before clearing
saved microphone changes. A different input gives an explicit error and
keeps Restart available. A failed or stopped worker cannot confirm a restart.
A Rust regression reproduced the previous confirmation with a different
input. The expanded 31-command fixture passed on X11 and Weston Wayland,
including a rejected restart, wrong-input reply, successful retry and Stop
while a restart was pending. The retry reaches the original source with
Automatic input selected, and a successful Start clears an earlier Start
error. The fixture used no physical microphone.
[Restart screenshot](images/microphone-restart/restart-input-mismatch.png)

## Verify AppImage startup timeout with an active helper

The launcher fixture publishes its process IDs after it starts the helper and
checks that the launcher returned a timeout. It gives the fake AppImage time
to start on a loaded runner before checking that the helper exited. The earlier
fixture could hit the deadline after opening an empty PID file.

## Keep paired HID++ reads and rollback usable under contention

A complete Busy reply during final lighting verification now starts recovery.
The service rechecks the original unit before restoring its settings. A confirmed
identity or connection change still stops the write. If the recovery journal
update fails, the notice retains the hardware result alongside the journal error.

The lighting deadline allows an in-progress USB output report to complete before
the recovery window begins. Later writes cannot start past their phase cutoff.
The synchronous Linux USB HID calls allow five seconds for each output report.
A generated slow-send case checks that a handle with an overdue send cannot
consume its response or issue another command.
[Linux USB HID output](https://github.com/torvalds/linux/blob/master/drivers/hid/usbhid/hid-core.c#L853-L920).

Cold profile discovery and optional paired readback after Apply return promptly
if another command holds the HID interface. A CachyOS guest held the kernel
lock during cold discovery. The service reported contention, then activated the
saved receiver mappings after the fixture released the lock. Optional readback
uses background command IDs, leaving the manual pool available. An automatic paired read that
fails leaves the previous values visible as stale and clears their write proof.
Retries can reach the background pool's paused response, and a fresh manual read
restores proof. Reconnect clears stale values for the previous connection.

## Verify readable lighting after the last zone write

The lighting adapter reads back the zones after every write has finished.
A generated two-zone device that changes the first zone during the second
write now returns a readback mismatch. A matching batch still verifies.
[Final lighting readback](research/device-families.md#final-lighting-readback).

## Restore hardware control after rejected lighting takeover

The control action reads the original onboard mode and RGB ownership before
writing. A failed change restores those controls with readback on the same
verified device. Generated replies cover rollback while holding the command
lock, a late RGB reply after reconnect, and a timed-out onboard setter that
resets RGB ownership. Device identity is checked before writes and after the
last rollback readback. Generated replies also cover a matched device rejection
while the command lock stays held and a later action skipping an ambiguous
recovery ID. A timed-out forward read can deliver a delayed read reply with
different ownership flags during the next action. The fixture verifies that
only the current reply sets those flags. Socket checks cover an expired save
waiting for dispatch and an Apply with too little time left to finish. A slow paired fixture uses
the longer forward budget, and a command that needs no setter succeeds
while the last usable software ID is reserved for its reads. When IDs run out,
the error directs users of paired gear to reconnect the receiver. The
reserve is written to the user's shared HID++ journal before a command sends.
The journal lives in the Linux account's home directory at
`.local/state/logilux/hidpp-lighting/<boot-id>`. Daemons with different
`HOME`, `XDG_STATE_HOME` or `--state-dir` values share that boot's
reservations. Hosts sharing the account home use separate boot directories.
An installed systemd socket at `/run/logilux-hidpp.sock` accepts ownership
requests for tracked HID++ commands. The unprivileged listener obtains the
Linux UID from the kernel and verifies a writable hidraw descriptor for
the observed live connection. It stores the UID for that boot and connection
in its private runtime directory. The session service sends HID++ commands
after ownership is confirmed. The reservation survives service restarts and logout. Another account can
use tracked commands after reconnecting the receiver or device. This keeps
an inactive account from reserving an endpoint through the Logilux service
or by creating an ownership file directly. The CachyOS UHID guest checks both
accounts with the real ownership listener running under a separate UID. The
first account applies lighting. After restarting the listener, another
account is refused on the existing connection and can apply after reconnecting. Native
package staging verifies the installed units and executable link. Portable
setup verifies offline registration, policy ownership and administrator masks.

Under the interface lock, the service rechecks the connection before accessing
the journal. Releasing the journal unlocks it even if a fork briefly holds an
inherited descriptor. A test keeps a duplicate descriptor open while it
reacquires the lock. Automatic paired reads and profile activation use their own
tracked IDs, leaving the manual read and lighting pool available even if a
sleeping device leaves the background IDs unanswered. The background IDs
avoid the documented assignments in [Solaar's registry](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/base.py#L900-L915)
and [libratbag's HID++ sender](https://github.com/libratbag/libratbag/blob/f77322f9c8fa3d6ef27685628a5bed8080954ac9/src/hidpp20.c#L118-L128).
Before activating a profile, the service checks the paired identity and
device type. A unit with no recognized type can still be identified as a
mouse through verified DPI data. A cold profile lookup has a separate bounded
read window before it starts the short mapping or macro-write deadline. If
background command IDs run out, the desktop keeps its last successful manual
read, clears its loading indicator and suspends the automatic queue for that
connection until reconnect. Lighting confirms the original device again after
the last readback. A timed-out confirmation uses the recovery window to restore
the old mode after rechecking the unit on the receiver. A confirmed replacement
receives no restore command. Both forms of the desktop reply require the
requested endpoint.
Generated HID++ replies and desktop events verify these boundaries. A CachyOS
guest tested macro and native mapping activation with an empty registry and
40 ms per background discovery reply. Both recovered on the saved units.
A test delivers a delayed onboard-mode reply during the next probe and
verifies that it uses the fresh reply. A matched identity failure and a
timeout before sending leave the ID available. A lighting refresh updates
the observed endpoint and preserves the other devices on the receiver.
An endpoint without onboard or lighting control reports an unavailable
operation. A supported mode already set to the requested value still
reports success. The CachyOS guest passed both
control-mode changes and verified recovery after an interrupted command and
restart under different launch environments. In a separate guest case,
the emulator sent SIGTERM through the daemon's process descriptor inside
the onboard setter, before posting the observer notification or replying.
The service restored the original mode before exiting. The replacement
service independently read back that mode on CachyOS 7.3.8, Debian 13
with kernel 6.12.117 and Ubuntu 22.04 with kernel 5.15.0-208.
Fixtures cover a stray RGB setter echo before the current
readback, contention before a recovery session sends, and a legacy deadline
expiring before its setter. On devices with a readable legacy lighting
owner, takeover preserves the sync-event setting and verifies both values
during restoration. A device without owner readback reports an unverified
acknowledgement. If an onboard change may have reset an unknown owner, the
rollback reports that uncertainty. Fixtures also cover a timed-out setter
and a busy getter. The allocator skips the firmware's wired enumeration ID.
[Legacy lighting control reference](https://openlogi.org/hidpp/features/x8070-color-led-effects#get_sw_control-fn-7).
IPC 26 requires deadlines on lighting control and Apply requests. After
discovery, the service checks the remaining caller time before opening the
lighting session or applying saved settings. The CLI service check allows
for the bounded lighting work already on the service thread. Private socket
checks cover missing deadlines and a healthy service that takes more than
eight seconds to answer while work is queued. A private Linux guest with
kernel 7.3.8 verified both lighting mode changes through the real service
socket and an emulated HID++ endpoint. It also killed the daemon while the
emulated device was paused. Afterward, both a replacement service and a
second service with a different state directory required a reconnect.
[Protocol coverage](research/device-families.md#implemented-contracts).

## Reduce lighting effect lookups during Apply

When applying a saved effect, each zone's lookup stops as soon as the
preferred variant is available. If only a fallback variant has been seen,
the lookup continues. Generated HID++ replies verify that Apply checks
all zones before writing. At 12 ms per reply, the two-zone fixture with
nine effects per zone finished both writes in about 253 ms. The full
descriptor scan previously reached its 300 ms limit.
[Lighting effect lookup](research/device-families.md#lighting-effect-availability).

## Match the Lighting menu to the connected zones

The Lighting page uses the same effect IDs as the RAM write path. After a
read, it offers only supported effects shared by every returned zone. The
editor retains unavailable saved effects with an explanation and keeps
unrelated settings when the effect changes. The compact layout keeps the
zone count and the active controls visible.
[Lighting verification](research/device-families.md#lighting-effect-availability)

## Apply the advertised LIGHTSYNC Wave variant

The Lighting menu can stage Wave with brightness and period when all returned
zones advertise effect `0x16`. The service checks each zone again and uses
its runtime index with a RAM-only destination. The mixed-zone test verifies
that a zone with `0x04` alone prevents the entire operation. The synthetic
desktop flows verify saving Wave and preserving an unavailable saved effect
on X11 and Wayland. Physical lighting acceptance remains open.
[Lighting verification](research/device-families.md#lighting-effect-availability).

## Preview draft lighting effects

The Lighting illustration now animates Breathing, Cycle and Wave from the
draft brightness and period. Static uses the chosen colour and Off leaves the
accents dark. The renderer caches the device shape and accent mask, and
only repaints the animation while the preview is visible and focused. The
preview runs in the desktop and sends no device commands.
[Synthetic Wave preview](images/lighting-effects/lighting-wave.png).

## Check what Linux offers for firmware updates

The Device page and CLI query fwupd for a unique model match to a connected
Logitech USB HID device. Private D-Bus regressions cover empty inventories
and upgrade lists, missing and ambiguous results, and malformed replies.
Bluetooth HID devices without HID++ reports stay ineligible. The local
fwupd service did not list the connected PRO X 2. The X11 and Wayland
fixtures verified the explicit check and permission-error recovery.
[Update discovery](research/2026-12-11-firmware-inventory.md#linux-update-discovery).

## Read firmware offers on direct USB cameras and audio devices

The fwupd check uses the USB instance observed through Video4Linux or ALSA
when a device has no HID interface. It discards the result if that USB
connection changed during the lookup. The private BRIO and audio checks
cover same-port replacement. The native desktop fixture verifies the
separate BRIO and headset results. [Firmware inventory evidence](research/2026-12-11-firmware-inventory.md#linux-update-discovery).

## Publish and verify the 0.30.0 downloads

All nine downloads matched their recorded digests. The public AppImage passed
six desktop fixtures and upgraded an idle 0.29.0 service with two saved
profiles. The CachyOS build used the published recipe and portable archive.
The packaged audio helpers passed direct Mono and AUX0 capture checks,
including a PulseAudio client using Dilla’s CPAL version and buffer size.
[Release verification](research/2026-12-12-0.30.0-release-acceptance.md).

## Publish and verify the 0.29.0 downloads

GitHub Actions published 0.29.0. All nine public files matched their uploaded
digests and the tagged source matched the build record. Four private desktop
flows passed on the downloaded AppImage. The released microphone helper
preserved the existing recording route on generated Mono and AUX0 input,
and the public recipe built the package on CachyOS.
[Release verification](research/2026-12-12-0.29.0-release-acceptance.md).

## Keep the normal default when the virtual headphones start

In a private PipeWire graph, WirePlumber assigned default playback to the
optional Logilux Headphones when the existing sink had lower priority. The
stereo and surround exports now use low automatic routing priority. They
remain selectable by application. Playback recovery still recognizes the
complete module arguments used by earlier releases when it has the matching
private owner record.
The playback regression uses a regular output with a lower priority than
the old exports. It checks automatic output selection before, during and
after stereo, 5.1 and 7.1 playback through explicitly selected exports.
[WirePlumber default node selection](https://pipewire.pages.freedesktop.org/wireplumber/scripting/existing_scripts/default_nodes.html).

The stronger fixture reproduced a stereo failure on PipeWire 0.3.48.
Its pipe sink does not apply the requested sink properties. Stereo now uses
the same monitor transport as 5.1 and 7.1. The native helper keeps both stereo
channels separate for EQ. Recovery still recognizes previously owned pipe
sinks.
[PipeWire 0.3.48 pipe sink](https://github.com/PipeWire/pipewire/blob/0.3.48/src/modules/module-protocol-pulse/modules/module-pipe-sink.c).

Ubuntu 26.04 reproduced a separate packaging-test failure after all 39
audio cases passed. The deliberately retained old PipeWire 1.6.2 export
took over the shared fixture's default input. Its test now has a separate
private server, so the ordinary suite still exercises automatic selection.
Failure receipts include both default device snapshots.
[Hosted package check](https://github.com/jonasthim/logilux/actions/runs/49041798900).

## List paired slots on legacy LIGHTSPEED receivers

The Device page and unprivileged CLI list reported slot numbers, wireless
product IDs, device types and available names on supported register-based receivers.
The operation uses the observed HID++ control interface. It checks the count
before and after the slot reads and rejects duplicate interfaces. Emulated
receivers with real hidraw passed through the CLI and service on CachyOS,
Debian and Ubuntu. Those guests also checked that a read waiting on the same
HID lock discards replies from the previous reader. X11 and Wayland fixtures
passed reading, permission-error recovery and invalidation on reconnect.
Physical receiver acceptance remains open.
[LIGHTSPEED pairing reference](research/2026-12-12-lightspeed-pairing-reference.md#legacy-receiver-inventory)

## Read a LIGHTSPEED pairing slot

Static inspection of the Windows pairing feature confirms the slot argument
for all three read operations, the device name boundary and byte order in
the numeric fields. The lock-change decoder identifies three event fields.
The note records the dispatch and parser addresses so the Linux reader can
be checked against the same executable. Physical receiver validation remains
open. The CLI now reads the three slot records from a selected USB receiver
that advertises HID++ `0x1894`. Generated replies verify the wire requests,
the slot echo and the record boundaries. An unprivileged CLI run against an
emulated receiver passed on CachyOS, Debian and Ubuntu kernels. Invalid input
and transport failures produce errors without partial JSON or changes to the
saved app state.
[Pairing reference](research/2026-12-12-lightspeed-pairing-reference.md)

## Read LIGHTSPEED pairing receiver information

The CLI now reads the capability and information records from USB receivers
that advertise HID++ 0x1894. The Windows reference established the
seven-byte information boundary. Three Linux kernel guests verified both
reads and rejection of a short reply through hidraw as an ordinary user.
Slot enumeration, physical receiver acceptance and pairing changes remain
open. [Pairing evidence](research/2026-12-12-lightspeed-pairing-reference.md)

## Verify the native microphone band model

REA resolved the native 32-band weighting and separate level and gain
trackers. An original Rust prototype reproduced 39 of 40 generated mono
comparisons to within 3.04e-7 absolute sample amplitude. The remaining
speech-over-fan case reached 4.56e-5. Its causal streaming adapter adds
256 frames of buffering, and the shipping microphone path remains on its
existing implementation while integration is verified.
[Native band model verification](research/2026-12-13-native-noise-band-model.md).

## Measure native cleanup bands and all factory presets

The isolated de-popper and de-esser share a 4:1 ratio in the factory
configuration and report band gains separately from the mixed output.
Eleven full-chain preset comparisons reached RMS error below 0.00018.
AM reached about 0.00409 at the saved 130 ms Release. The native AM
capture was identical at 130 and 270 ms. Logilux’s Release control
changes gain recovery, and a comparison at 270 ms reduced AM's RMS
error to about 0.000052. These are generated 48 kHz mono measurements.
[Multiband and factory measurements](research/2026-12-13-native-voice-multiband.md).

## Verify character voices on the regular microphone

The 0.27.0 audio helper passed the isolated microphone fixture on both
Mono and the PRO X 2 receiver's AUX0 format. A generated 375 Hz source
produced the expected 305 and 445 Hz sidebands after selecting Robot, with the
same recording stream connected and the same devices and defaults visible.
The fixture also checks cleanup and a WirePlumber restart. The README
explains when to reload the audio session and how to switch off the
virtual route after installing direct audio.

The published 0.29.0 audio helper and plugin passed the expanded package
fixture on Mono and AUX0. A single recording stream measured both pitch
shifts, the Robot sidebands and the Radio passband. Off returned the signal
to the same levels as the original capture with cleanup enabled. The devices
and defaults remained stable throughout the changes.
[Direct route verification](research/2026-12-12-direct-character-voices.md)

The published build also passed the same effect transitions through the
ALSA PipeWire PCM on Mono and AUX0. Recorded samples and the PipeWire node
identity confirmed that processing happened on the original input. The Arch
install check now includes the AUX0 ALSA capture. Direct hardware selection
and actual calls are outside this fixture.

## Explain why stereo EQ opened a virtual output

The playback worker reports when a stereo EQ session starts without the
Logilux WirePlumber component loaded. The Headphones page shows the current
route and restart instructions beside Output. A private service test verified
that the fallback remains active and that a fresh snapshot carries the same
status. X11 and Weston Wayland fixtures each passed 11 commands for fallback
and Stop, and nine commands for the direct route. They used synthetic devices.
[Headphones workflow](desktop-design.md#headphones-09-candidate).

## Keep microphone Restart available during device polling

The microphone source-switch workflow exposed a lost click during periodic
read-only device refresh. Restart now queues behind that read while preserving
the pending save and duplicate-start guards.

## Identify the running service in CLI diagnostics

`logilux doctor` reports the service build, protocol, compatibility and idle
state. It uses read-only service inspection. CLI tests cover missing and stale
sockets, a protocol mismatch, and an older active service whose work remains
in progress.

## 0.27.0 publication and downloads

The stable release adds session-scoped button macros and independent
restoration, limits the receiver probe deadline and preserves virtual
microphone audio through a live buffer-size change. All public payloads
matched the checksum manifest. The tag and build receipt identify the tested
source. The AUR recipe is included with the downloads.
[Release verification](research/2026-12-12-0.27.0-release-acceptance.md).

## Keep button restoration available during a background read

A hosted Wayland run lost a Restore button click while the app was reading
another device. The native fixture now holds an automatic camera read while
restoration is requested twice. The desktop queues the first request behind
the read, then restores the button once. The service still checks the
receiver connection before writing.

## Store profile button bindings by device

The profile store can retain different macro IDs for the same HID++ control
on different devices. A saved button reference protects its macro from
deletion. Tests cover save, reopen, export, import, duplication and preservation
of the previous revision when a binding is invalid. The Assignments editor
stages and removes those bindings with the usual profile Save and Discard
controls. Private X11 and Wayland tests verified the saved values, the explicit
opt-in and the profile summary. They also confirmed that draft edits sent no
arm or mapping requests. The daemon follows the active saved profile, and
its per-endpoint reader handles multiple buttons and releases independently.
Guests verified switching profiles, pausing and rearming, multiple controls,
and receiver recovery after a crash. The guest with private X11 switched
between a linked executable and the desktop while the emulated button stayed
connected. Review tightened Stop across profile saves, independent restore
retries and arming other controls during a running toggle. Physical acceptance
remains open.
[Verification](research/2026-12-12-profile-button-macros.md).

## Keep webcam preview bound to its reservation

In a private sysfs fixture, a replacement camera reused the same device ID
after Start and before the helper opened capture. The old daemon proceeded to
probe the replacement. The helper now verifies the reserved USB connection
and asks you to retry after reconnection. A fresh lease uses the new connection.
[Preview reservation verification](research/2026-12-13-preview-connection-reservation.md).

## Run camera acceptance alongside desktop checks

The previous Rust CI run for profile-bound button macros took 48 minutes.
Webcam preview and reversible camera checks accounted for 15 minutes on its
single runner. Rust CI now builds the desktop and audio helper once, checks
their identity in each QA job and runs the existing X11 and Wayland camera
suites alongside the other desktop flows. The final `linux` check still
requires every suite to pass. The first hosted run finished in about 30
minutes, with both camera suites and the desktop workflow green.
[Hosted verification](https://github.com/jonasthim/logilux/actions/runs/48968674085).

The packaged 0.28.0 preview exposed an intermittent X11 fixture error where
OCR missed the visible Stop preview button as the generated image changed.
The fixture now reads that button from the preview header. It still verifies
that the click releases the camera reservation.

The Openbox preview fixture uses the same managed-window finder as resize
acceptance. It can find an owned client through the window manager even when
the legacy window name is missing, and records the observed clients on failure.
It also reports a stopped window manager even when the application still
renders. A local X11 trace showed the app sent the minimize request after
Openbox exited because its extracted theme directory was outside the search path.
With the theme path restored, the public 0.28.0 executable passed the
18-command preview visibility fixture and released both reservations.

## Verify the selected system output volume

The public 0.42.0 AppImage sent 65% after the fixture's external level moved
to 82%. The development Settings card follows the latest reading until
the user edits the slider and asks for another selection when the output
disappears. Both desktop fixtures applied 82% to the first output and 44%
after explicitly choosing the replacement. Review found that reopening Settings
could reuse an earlier edit if the output disappeared and returned on another
page. A desktop regression verifies that the reconnect keeps the current
server level and clears the pre-disconnect edit. A private audio service changed
asymmetric stereo levels to 73% on each channel and verified that another
output and the session default stayed the same.

When a replacement kept the same name between snapshots, the previous
service accepted the old request and set both channels on the replacement
to 73%. The new request identifies the output by index and optional
PipeWire serial. An isolated server confirmed that a stale request leaves
the replacement at its original 35% and 52%. A fresh request reaches 73% on
both channels while preserving the separate output and default. The desktop
also clears the old edit when it observes a same-name replacement.

## Keep the normal default when the virtual microphone starts

WirePlumber selected the optional Logilux Microphone over an existing input
with lower session priority in a private graph. The native export now uses
a low priority so applications can opt in by name while automatic routing
keeps the original source. The regression observes default-source selection
during fallback and after Stop. The existing capture fixture opens the
virtual input explicitly and verifies the recorded PCM.
[WirePlumber default node selection](https://pipewire.pages.freedesktop.org/wireplumber/scripting/existing_scripts/default_nodes.html).

## Explain why a microphone session needs the virtual input

The microphone helper distinguishes a missing WirePlumber component from an
input that cannot use direct processing. When the component was missing at
Start, the virtual microphone remains usable and the Microphone page explains
how to reload the audio session after installing Logilux and retry. Private
audio tests verified Start and Stop with and without the component. Synthetic
desktop tests cover showing and clearing the message and preserving the
direct-processing guidance.

## Open direct audio setup from the AppImage microphone fallback

When the WirePlumber component is unavailable at Start, the AppImage offers
**Open direct audio setup** beside the virtual microphone guidance. This opens
the existing Settings card. Synthetic X11 and Wayland flows reached the card
and kept the active virtual input running while the user reviewed setup.

## Prevent duplicate release drafts

The tag created by the stable 0.25.0 publication started an older tag
workflow. It uploaded a duplicate prerelease draft even though the public
release already existed. Tag workflows now check for a public release
before packaging. The publisher also checks before uploading and publishes
the exact draft by its numeric release ID.
[Incident and verification](research/2026-12-12-duplicate-release-prevention.md).

Manual runs pass preflight without a release lookup. Publication verifies
all nine uploaded assets against the build artifact before publishing the draft.

A hosted preview hit GitHub's unauthenticated rate limit while fetching the
official AppImage tool metadata. The metadata step now uses the read-only
Actions credential, and the subsequent download still checks the official digest.

## Verify firmware reads from the powered PRO X 2

The PRO X 2 receiver and powered headset both report Bootloader 0.02 on
Device Information version 5. The Rust query now sends one unindexed request
on that version, matching the pinned G HUB request shape. Indexed requests
on version 6 retain the duplicate response and deadline guards.
[Firmware verification](research/2026-12-11-firmware-inventory.md#powered-pro-x-2-and-version-specific-requests).

## Give manual macro playback time to switch apps

Run saved macro now queues the visible saved revision for three seconds.
The desktop checks that its window has lost keyboard focus before sending
Run, and the daemon checks that revision before opening its input device.
Cancel start is available during the countdown. A dirty draft, changed
profile or lost service connection cancels the queued start.
An automatic read waits until the countdown ends so it cannot interrupt a
queued start. Stop playback remains available while a start is queued.
[Countdown verification](research/2026-12-12-macro-playback-focus.md).

## 0.25.1 publication and downloaded Wayland verification

GitHub Actions published the fractional-scale window fix. All eight public
payloads matched their checksums. The downloadable AppImage opened at
1280 × 800 and passed resizing and title-bar checks at 100% and 125% on
private KWin Wayland.
[Release verification](research/2026-12-12-0.25.1-release-acceptance.md).

## 0.24.0 publication and downloads

The stable workflow passed the package checks. Its release-creation token
received HTTP 403 twice, so the exact Actions artifact was published using
maintainer access. All nine public downloads, the source tag and the package
payloads matched their verification records. The public AppImage passed both
BRIO and surround desktop flows on X11 and Weston Wayland.
[Release verification](research/2026-12-12-0.24.0-release-acceptance.md).

## First desktop frame during a hidden startup

Several hosted X11 runs reached the synthetic service but found the Logilux
window still unmapped. The pinned eframe backend shows the window after its
first paint and otherwise skips painting when the viewport reports it is
hidden. Logilux now queues one hidden paint during startup. A regression test
checks that an occluded logic-only pass emits the request once. In private
X11, setting the minimized flag before the first paint prevented Openbox
from receiving a new window on the baseline. With the paint request,
Openbox took ownership and honored the injected minimized flag. Ordinary
startup and all seven native resize and window-management checks passed on
Openbox/X11 and Weston Wayland. The exact hosted failure remained intermittent.

A later Catalogue check found the same unmapped startup on Openbox. Logilux
now asks X11 to show the window once when the first frame still has not run
after one second. A local eframe probe withheld draws on the unmapped X11
window. The baseline reached its service and stayed invisible until timeout,
and the recovery build opened Gear. Seven native resize and window-management
checks passed on each of Openbox X11 and Weston Wayland.

## LIGHTSPEED pairing reference

Inspection of the G HUB Windows agent identified the LIGHTSPEED pairing
feature registration, function table, slot-reply checks and lock-change
handler. The older Linux receiver-register path is documented separately.
Receiver eligibility and physical pairing remain open.
[Pairing reference](research/2026-12-12-lightspeed-pairing-reference.md).

## BRIO field of view

BRIO cameras that expose the documented Logitech extension can show 65°,
78°, and 90° in the existing Image framing controls. The camera helper
validates the extension descriptor and the current value before exposing it.
The control shares the ordinary live-adjustment and profile readback paths.
Physical read/write verification is pending.

[BRIO field of view verification](research/2026-12-11-brio-field-of-view.md)

## 0.23.0 direct surround release

The playback worker keeps the regular headset output when it verifies a
matching 48 kHz surround stream. A running route accepts saved EQ changes
through the existing Update action. The service releases its trial lease
before using the existing surround export when there is no verified
attachment. The generated 5.1 and 7.1 service tests cover both routes and
confirm that moving the stream away prevents an Update from advancing the
active revision. Returning the stream restores the last confirmed curve.

[Surround evidence](research/2026-12-11-spatial-playback-integration.md#surround-on-the-existing-headset-output)
and [published release verification](research/2026-12-11-0.23.0-release-acceptance.md).

## Retry distribution downloads during package validation

The first 0.22.0 release run built the packages and verified the AppImage
before Docker Hub authentication timed out while fetching Ubuntu 22.04.
The clean distribution validator now retries a missing image download
up to three attempts before it starts that container. Each installation
and removal check still runs once.

The second 0.22.0 run passed Ubuntu 22.04 installation and removal.
In Ubuntu 24.04, the archive delivered an index whose size disagreed
with its signed release metadata. Ubuntu package acceptance now requires
a complete signed index refresh and retries transient APT failures up to
three attempts before installation.

The 0.23.0 preview then failed to resolve Ubuntu's security archive while
fetching dependencies after a successful index refresh. The validator now
retries dependency downloads before a single install from the local cache.

## Refresh stale Ubuntu indexes before retrying package downloads

An Ubuntu 24.04 package check kept requesting an unavailable Python build.
The download retries now refresh the signed APT indexes first. The fixture
covers successful recovery, a failed refresh, exhaustion of the download
budget and a single final installation after acquisition succeeds.
[Hosted failure](https://github.com/jonasthim/logilux/actions/runs/49849511915/job/153621712841).

## Recover from a late direct surround helper

If the direct surround helper misses the readiness deadline, the worker
closes its input and waits for a successful release before starting the
multichannel export. An unsuccessful release stays visible as a playback
error. The helper regression checks both outcomes.
[Surround startup evidence](research/2026-12-11-spatial-playback-integration.md#recovering-from-a-late-surround-helper).

## Verify the release tag at publication

During the 0.24.0 build, two merges updated Rust CI on the default branch.
GitHub rejected publication of the older tested commit with the built-in
Actions token. The publish step now accepts an optional repository-scoped
credential with the workflow permission GitHub requires in this case.
It also verifies the receipt and remote tag before publication, and tests
the final tag against the same source commit. The packaging tests cover
missing and annotated tags, tag changes, failed tag reads and incomplete
checksums. [Release procedure](releases/README.md#optional-github-release-publishing-credential).

## Preserve macros referenced by saved profiles

The store checks saved profile assignments in the macro deletion transaction.
A referenced macro and the profiles that use it remain available. The service
reports a matching profile and leaves its running macro job alone when that
job's deletion is denied. Portable profile imports still retain their macro
references.

## Follow the active profile's native button mappings

The profile editor can opt into automatic HID++ button mappings. The daemon
journals the current target and reporting flags before writing. Restoration
checks the same connection and preserves a competing change. An active native
mapping reserves its button against manual mapping and macro changes. Outside
mapping changes stay in place across repeated daemon restarts. Private X11 and
KWin guests verify focus changes and the persistent desktop override, with a
native mapping and macro on separate buttons. Manual requests refresh button
ownership before writing. A regression test covers requests between saving or
switching profiles and the next automatic update. The two-slot receiver guest
verifies saved identities with an empty registry and independent restoration
after a unit is replaced and the daemon restarts. The desktop opt-in fixture
waits for the reported current mapping before selecting a replacement. X11
and Wayland verify that opting in saves the setting without writing a button.
[Verification and limits](research/2026-12-11-assignment-controls.md#automatic-native-button-mappings)

## Save native button mappings with a profile

Assignments can stage an advertised HID++ action or a default action for the
selected device. Saving the profile persists the entries. Applying them is a
separate action with a saved-revision check, a fresh device and control read,
and per-control verification. An uncertain write stops the remaining batch
and preserves earlier readback results. The draft accepts only an advertised
target or an available default, and native mappings appear in Profiles summaries.
Schema 10 stores native mappings and IPC 23 adds explicit application.
X11 and Wayland fixtures cover staging, saving, applying, reading and removing
the saved target. An emulated G502 X on CachyOS 7.3.8, Debian 6.12 and
Ubuntu 5.15 kernels verifies saved revision rejection, native application and
restoration through kernel hidraw.
[Verification and limits](research/2026-12-11-assignment-controls.md)

## Native device button mappings in Assignments

The Assignments page reads the selected HID++ mouse or keyboard's button
table. Physical controls are displayed separately from optional native
functions, with the original control ID and advertised capabilities.
The selected row can read its remap target and active diversion flags. It
can also apply a temporary, device-advertised native target or restore the
default after an explicit click. The write requires verified device identity,
unchanged reporting state and exact readback. Generated HID++ replies cover
both operations, stale reads and a conflicting readback. X11 and Weston
Wayland fixtures confirm apply and restore. Saved assignments retain their
existing key codes. Physical testing remains open. The foreground camera
regression test now waits for the controller to consume the worker reply
before asserting restoration status.

Generated HID++ replies now cover forced raw movement and raw wheel
reporting. The native remap path leaves controls using either mode alone,
and the desktop explains why the current mapping is read-only. Pending device
changes prevent the worker from dispatching any queued remap.

[Button mapping](research/2026-12-11-assignment-controls.md)

An isolated UHID guest now exercises the published service's assignment
reads over kernel hidraw. The virtual button table answers two controls and
interleaves four pressed-state notifications with the reporting reply. Two
independent hidraw readers see the same packets and wake on removal.
The same scenario passed on Debian 13 with modular HID and UHID. The new
Rust observer verified five press and release transitions, including a press
held across disconnect, on all three guest kernels. It released the held
control for cleanup once. The diversion API then verified temporary
enable and restore without changing the existing mapping or other flags.
It recovered from a lost acknowledgement and left conflicting settings and
replacement devices untouched. The candidate daemon now runs an explicitly
armed saved macro from a button press. Three guest kernels verified all
four repeat modes, key release on disconnect, Stop, and restoration after
restarting a killed daemon. The Assignments desktop panel now reads and arms
the selected button and saved macro. Native X11 and Wayland fixtures checked
arming, the title-bar Stop control and restoration retry. The daemon rejected
both stale macro revisions and fabricated button observations in all three
guests. The same candidate serializes command sessions per hidraw interface
while the passive reader keeps listening. The three guests verified that exactly
one of two concurrent reservations could enable a button. Receiver probing
releases a failed command session before reopening. The guests also exercise
software and onboard mode changes through the daemon and verify the resulting
probe. They also verified
triggers that support diversion, a malformed restore acknowledgement followed
by retry, and deletion of an armed macro with a key held. Native fixtures confirm
the old mapping disappears when Stop runs from a different page. Persistent
profile bindings and physical device acceptance remain open. A two-slot
receiver fixture checks releases during command contention, rejects a
replacement even in the same slot, and restores when the original returns.
Repeated deletion keeps the saved macro while restoration fails. The
follow-up stores recovery per button, so a failed restore on one receiver
slot leaves another slot usable. The guest verifies independent restores
across a daemon restart and verifies that a locked HID interface still
leaves time to restore a button on an independent interface. Assignments
leaves the setup controls available while restoration is pending.
Receiver scans now share one timeout across the receiver and its slots.
Failed deletion stops the affected manual macro and keeps its saved
definition until the pending button restore is verified.
[Hidraw assignment verification](research/2026-12-12-hidpp-hidraw-acceptance.md).

The native onboard-profile and assignment fixtures now confirm that the UI
observed the empty inventory before reconnecting the simulated mouse.
This covers invalidation after a real connection change even when no
poll lands during the fixture's initial wait.

## Verify text keystrokes on the X11 macro keyboard

Before typing, Logilux checks the active X11 layout against the keyboard
that will send the events. An isolated Xorg guest with a German active
layout and US English on the virtual keyboard received no partial input.
After restoring German on the output, the same saved text played through
the same virtual device. A Rust regression test covers AltGr remapped to
the ISO key. [X11 text verification](research/2026-12-14-x11-text-macros.md).

## Type text in macros on X11

Logilux reads the active XKB group and lock state before typing a saved text
step. A private Xorg guest delivered Shift, AltGr and Return to a focused
client and refused an unmapped character without typing a prefix. Native
Wayland text remains open. [Test and limits](research/2026-12-14-x11-text-macros.md).

## Type saved text macros on KDE Wayland

The Rust service now asks KDE for keyboard access before running text macros.
In an isolated KWin session, a focused GTK client received `A€🦀` and one
Return with matching releases. Playback required consent. Revoking it stopped
a macro during its delay, and dismissing a new prompt left the target intact.
Private D-Bus tests verify keyboard-only grants, cancellation while waiting
for consent and key delivery ending when the portal closes the session.
In a separate Linux guest, an emulated HID++ mouse activated held text
playback through the kernel hidraw path. On release the text stopped. Revoking
keyboard access restored the text trigger and left a key-only macro on the
same device armed. IPC 29 carries the permission state. X11 retains its
active-layout playback.
[KDE Wayland text verification](research/2026-12-15-kde-wayland-text-macros.md).

## Verify manual macro playback with Linux uinput

The app and audio helper extracted from the public 0.24.0 AppImage ran in
two disposable Linux guests. An unprivileged daemon recovered from a
denied uinput open, sent the exact expected key events and released held
Ctrl on Stop. A later macro reused the same input device, and shutdown
removed it. Logilux 0.25.0 repeated the check on both CachyOS kernels under
a restrictive umask and on Debian with evdev and uinput loaded as modules.
An isolated Xorg client on the two CachyOS kernels received both key repeats
and the held Ctrl release through the Logilux virtual input node.
Weston in the same two kernel guests automatically discovered the device
during the first macro and delivered both repeats and the Ctrl release to
a focused native Wayland client. It removed the device at daemon shutdown.
The fixture stages the kernel's module dependencies in order. Ubuntu 22.04
passed the Wayland scenario with modular DRM, and Debian 13 passed raw and
Xorg playback with modular evdev and uinput.
[Playback verification](research/2026-12-12-macro-uinput-acceptance.md).

## Macro recording and edited profile copies

The recorder reserves unmodified F11 and F12 to finish or discard a
recording using the keyboard. Both commands stay out of the macro.
Edited copies and draft exports retain the saved wheel range and reset
automatic activation. Imports and normal duplicates use the same reset.

Rust CI refreshes and installs dependencies from the signed Ubuntu 24.04
archive. The default runner includes an unused vendor repository that
returned HTTP 403 before the build could start. The scoped commands
passed in a clean Ubuntu container with an unreachable source configured
alongside the Ubuntu archive.

## Read controls for a selected camera from the CLI

`logilux camera DEVICE_ID` now reads the requested camera through the same
bounded helper as the desktop. With one camera the ID is optional. With
several cameras the command requires an ID, even when they share the same
model. Control reads open the device read-only and verify the connection
before and after reading. The implicit and explicit reads both returned 17
readable controls with matching metadata on a physical StreamCam. An unknown
ID and the connected headset ID both failed before returning controls. The
checks created no profile state, captured no frames, and wrote no settings.

## Show driver-advertised camera image processing

Image groups the camera's wide dynamic range, stabilization and sensor HDR
controls when the Linux driver reports them. The 21-command private X11 and
Wayland flows each verified three edits and three readback-confirmed restores.
The host StreamCam inventory did not expose these controls.
[Image processing verification](research/2026-12-12-camera-image-processing.md).

## Make camera switch states readable

The Image page now shows **On** or **Off** for camera switches and wraps
long driver control names. The image processing fixture checks both switch
labels during preview and after Discard restores their original values.
[Camera control checks](research/2026-12-12-camera-image-processing.md).

## Direct audio setup in the AppImage

The AppImage includes the archive installer's user-scoped audio
setup. Settings can install, update and remove the component without
administrator authentication. Both GUI actions passed from the built
AppImage on private X11 and Weston Wayland displays. The CLI smoke test
checked that the installed DSP module and policy matched the packaged
files and that removing setup deleted the owned files. A fresh private
PipeWire session used the installed component for measured stereo EQ
and microphone processing without changing its devices or defaults.
[Audio verification](research/2026-12-11-in-place-audio-processor.md)

## Fit the startup window to the fractional Wayland scale

The published build opened at about 1000 × 625 on a private KWin output
scaled to 125%, below the 640-point minimum height. The candidate waits
for logical monitor dimensions and fits the initial size to the available
space. Real pointer gestures and title-bar actions passed on private KWin
at 100% and 125%, plus Openbox and Weston resize regression checks.
[Window resize evidence](research/2026-12-12-kwin-fractional-resize.md).

## Verify normal preview and Stop on a physical StreamCam

The released 0.23.0 app delivered preview frames in two isolated sessions on
CachyOS. Each session switched from 640 × 480 YUYV to 1280 × 720 MJPEG at
30 fps. Both Stop acknowledgements cleared the camera reservation, closed the
device, and returned it to the original V4L2 format at 30 fps.
Closing the preview client without Stop in a third physical session
also released the camera and restored the original format.
[StreamCam hardware verification](research/2026-12-11-streamcam-preview-hardware.md).

## Direct audio setup from the portable archive

The ordinary portable installer now stages its Rust audio module and
WirePlumber component for the next systemd user audio session. The
environment configuration appends the portable paths, preserving any
existing LADSPA search path and giving the native component precedence.
Installer tests cover replacement and removal of the owned files and
preserve a user-modified configuration file. [Portable audio evidence](research/2026-12-11-in-place-audio-processor.md)

## Combined 0.22.0 candidate

The candidate combines direct PipeWire stereo EQ and microphone effects,
the surround transport repair, focused macro recording, and wheel
settings. The desktop worker preserves queued and in-flight reconnect
checks for the wheel, headset microphone, firmware and onboard reads.
Saved profiles use schema 8 and service IPC uses version 20.

The merged source passed 805 workspace tests, strict Clippy and package
contract checks. Eight private X11 and Weston Wayland flows completed
start and stop on the existing audio devices, wheel range profile edits,
and pedal mode confirmation. All eight cleaned up their state and
performed zero physical writes. [Release notes](releases/v0.22.0.md)

## Surround input at larger PipeWire buffer sizes

The service captures the owned 5.1 or 7.1 playback export through its
verified PipeWire monitor. The monitor capture and stereo output helpers
use bounded local sockets that can carry full periods on hosts with small
pipes. The focused service test passes both layouts with a forced
2,048-frame quantum and confirms direction, restart and cleanup on Ubuntu
22.04, Ubuntu 26.04 and Arch. The earlier FIFO version reproduced missing
or distorted directional audio.
[Surround transport evidence](research/2026-12-11-spatial-playback-integration.md)

## Preserve queued audio across live buffer changes

The source regression played 256 frames, then produced silence for a
257-frame request while the queue held 512 frames. Resetting priming on
every change in requested size caused the gap. The candidate keeps priming
through live size changes and re-primes on a real underrun or a return
from idle. The regression verifies 768 samples in order through requests
of 256, 257 and 255 frames.
[Quantum acceptance](research/2026-12-11-native-microphone-quantum.md).

## Microphone effects through the existing input

The service prefers the selected compatible PipeWire input when the native
WirePlumber component is active. The original input stays in the device
list while Start, saved-settings Restart and Stop control its effect.
Generated capture verifies Blue VO!CE limiter gain, continued recording
and restoration after Stop and policy restart.
[In-place audio evidence](research/2026-12-11-in-place-audio-processor.md)

## Native package support for in-place stereo EQ

The DEB, RPM and AUR staging paths install the Logilux component alongside
the distribution's WirePlumber policy. It applies the graph to the
verified PipeWire adapter and tracks active EQ leases for cleanup across
policy restarts. A private restart preserved the existing device, session
defaults and an independent effect. Package installation starts no audio
service and the component loads with the next audio session.
[In-place audio evidence](research/2026-12-11-in-place-audio-processor.md)

## In-place stereo EQ through the service

The existing Playback EQ controls prefer the physical stereo sink when the
compatible WirePlumber policy is present. Start and Update also work while
the sink is idle. Stop closes the policy lease and checks for remaining EQ
controls. The private service
test checks the saved profile revision, idle startup and updates, Stop,
restart and profile removal. The desktop identifies the active output path.
[In-place audio evidence](research/2026-12-11-in-place-audio-processor.md)

## Verify the late surround fallback through the service

A private service test withheld the direct helper's readiness message
and observed it exit before the export helper started. Both exported
layouts delivered measured directional PCM. Stop restored the original
output inventory. The release acceptance runner includes this test.
[Surround evidence](research/2026-12-11-spatial-playback-integration.md#recovering-from-a-late-surround-helper).

## Start and stop for in-place playback EQ

The Rust helper holds the selected sink's graph through a PipeWire client
connection. The private WirePlumber policy extension uses the distribution's
filter-graph allocator and removes the request when the connection ends.
The test covers Start, duplicate Start, Stop, restart, helper termination
and selected-sink removal while an independent effect and second playback
sink remain active. Desktop and installer integration are still open.
[In-place audio evidence](research/2026-12-11-in-place-audio-processor.md)

## Native control of the selected in-place EQ

The audio helper binds a sink by its current PipeWire serial and checks
the bound node's name, class, serial and the graph's unique control names.
It writes only the ten EQ gains and verifies their readback. The private
session exercises a wrong sink, a wrong graph and a recreated sink with
the same name. The desktop still needs to attach and remove its graph.
[In-place audio evidence](research/2026-12-11-in-place-audio-processor.md)

## In-place playback EQ edits

The existing playback route and the PipeWire module share a two-curve
crossfade with preallocated histories. The private PipeWire test measures
PCM at the selected sink during live EQ edits and a rejected gain update.
A second playing sink stays at the same level. The active stream, device
list, independent graph and session defaults survive the changes.
[In-place audio evidence](research/2026-12-11-in-place-audio-processor.md)

## Keep playback EQ active at lower graph rates

The published playback EQ lost processing at 32 kHz and stayed dry when
the graph returned to 48 kHz. The updated equalizer retains all settings
and applies the bands allowed by the running sample rate. The private
PipeWire fixture verifies live updates and a 48→32→48 kHz transition with
the same output, playback stream and defaults. [Playback rate evidence](research/2026-12-11-in-place-audio-processor.md#playback-eq-on-a-lower-rate-graph).

## In-place audio package payloads

The release packager requires the Rust LADSPA build alongside the app and
audio helper. Native packages install it into their standard LADSPA directory.
The portable archive and AppImage carry the same binary inside their payloads.
Package checks cover file ownership, loadability and removal. The desktop
service still uses its existing virtual audio routes.

## In-place audio lifecycle

A private session exercised WirePlumber-owned graph slots for the Logilux
microphone processor and playback EQ. Each graph was attached and removed
during an active stream. An independent effect and the existing device names,
IDs and defaults survived both transitions. Exact runtime device targeting
and settings updates remain open.
[In-place audio evidence](research/2026-12-11-in-place-audio-processor.md)

## Steering range adjustment

The wheel Device page can submit one explicit steering range change when
the bound driver exposes a writable range. The service revalidates the
wheel and attribute, the last read degrees, and the reported limits, then
reads the result. IPC 18 adds the adjustment request and keeps profile
schema 7. [Steering range verification](research/2026-12-11-wheel-steering-range.md)

## Wheel driver coverage

The existing readback panel now supports steering range on the PlayStation
G923 and the identified G PRO and RS50 bases when their Linux drivers expose
the documented attributes. It reads classic and direct-drive driver paths
with independent bounds. The catalogue also recognises G923 alternate-mode
USB IDs. IPC 17 carries a typed pedal mode and the profile schema stays at 7.
[Wheel verification](research/2026-12-11-wheel-driver-coverage.md)

## USB audio discovery

Gear can discover catalogue microphones, headsets and speakers from a USB
ALSA card. The fallback uses the card's PCM direction and keeps its identity
with the USB port. Composite devices retain the HID entry. The existing
microphone and playback routers return to the same USB ancestry to validate
the selected endpoint. [USB audio verification](research/2026-12-11-usb-audio-discovery.md)

## Shared USB model identity

Seven USB IDs are listed under more than one model in the pinned catalogue.
Discovery now leaves that model unresolved unless it has supporting evidence.
USB captures document exact product names for the PRO Racing Wheel and RS50
base, including RS50 compatibility mode on a shared ID. Gear labels unresolved
models and links to the catalogue search for their USB ID.
Release review added the Xbox RS50 product name in PC mode. Generated
discovery and steering-range tests verify that identity and driver readback.
[Shared USB verification](research/2026-12-11-shared-usb-model-identity.md)

## Microphone input association

The microphone picker follows a unique compatible input on the selected USB
device and retains explicit or running input choices. A fresh verification
during capture setup checks the automatic input against the physical USB
association and PipeWire serial. Live inventory distinguished the physical
PRO X 2 receiver from the StreamCam and playback monitors without capturing
audio. Generated fixtures exercise duplicate receivers, lost or replaced
nodes, and switching between automatic and explicit choices.
[Input verification](research/2026-12-11-associated-microphone-input.md)

Manual selection now keeps the selected PipeWire instance through Start and
Restart. A private service test refuses a queued request after a same-name
replacement and keeps an active route during a refused Restart. X11 and
Wayland show the old input as unavailable until the user chooses again.
[Manual selection checks](research/2026-12-11-associated-microphone-input.md#verify-a-manual-choice-by-pipewire-serial).

## PRO X 2 receiver microphone controls

The desktop discards old microphone replies after a reconnect and prevents
queued edits from reaching the replacement receiver. X11 and Wayland both
verified lowering and restoring input gain to 100% in the synthetic mixer.

The Microphone page reads and applies capture gain and mute to the ALSA
control node owned by the selected USB receiver. The physical receiver
reported 74 of 74 gain steps and capture unmuted, matching an independent
ALSA query. Generated tests verified both operations, identity changes,
write readback and error recovery. Both native desktops ran the mixer flow
with synthetic devices. Physical writes and acoustic verification remain open.
[Receiver mixer verification](research/2026-12-11-headset-microphone-mixer.md)

## Camera preview rate negotiation

Preview now selects a discrete or ranged rate advertised for the negotiated
format. It keeps the driver's rate when interval enumeration is unavailable.
Restoration accepts equivalent fractions and retains an interval that needs
retry. The real StreamCam advertised different 720p rates for MJPEG and YUYV
in a read-only query. Generated driver replies cover negotiation and cleanup.
[Camera rate verification](research/2026-12-11-preview-frame-intervals.md)

## Run desktop acceptance jobs in parallel

The successful G-SHIFT editor run spent 24 minutes in one general desktop
job. Its test steps now run across three independent jobs. Each uses the
same verified app and audio helper from the build. The `linux` check
requires all three jobs and both camera backends. A failed job retains its
synthetic screenshots, logs and fixture results.

## Inspect stored G-SHIFT bindings

The verified onboard backup can report a saved G-SHIFT trigger and alternate
action records in supported HID++ layouts. It keeps the original sector bytes
and preserves unknown actions. The desktop labels common shortcuts, clicks,
media keys and DPI actions. The X11 and Wayland fixtures check known labels,
raw bytes for an unrecognized action, and exact clipboard JSON.
[Onboard backup verification](research/2026-12-11-onboard-profile-backup.md)

The same view can draft a replacement alternate action and copy an edited
archive. The original export stays available. Both button table layouts are
covered, including the format-7 geometry from a published Superlight 2 capture.
Generated sector and clipboard checks cover exact byte preservation and the
recalculated checksum. A desktop regression test checks that hotplug for
another device preserves staged edits and a reconnect of the edited mouse
clears them. Applying the draft to device memory and physical write acceptance
remain open.

## Verify the G-SHIFT flash transaction in an emulator

A wired format-7 fixture applies a staged alternate action to one disabled
profile and verifies the complete sector. A second explicit edit restores
the original bytes. Generated replies cover refusing stale data, skipping
an unchanged write and detecting missing acknowledgements and incorrect
readback. The same Rust test verifies edit and restore over guest hidraw
on CachyOS, Debian and Ubuntu. Physical acceptance and an in-app write
action remain open.
[Transaction evidence](research/2026-12-11-onboard-profile-backup.md#replay-a-format-7-sector-write).

## Connect the G-SHIFT draft to the device service

The draft build offers a confirmed write for disabled, unselected profiles on
a wired format-7 PRO X Superlight 2. The normal service checks the whole
sector before and after the write. Synthetic X11 and Wayland fixtures verify
Cancel and the exact confirmed request. An isolated guest checked the write,
readback, approval replay and exact restoration through hidraw on three
Linux kernels. A lost Begin reply still allows verified backups after a
daemon restart. The write gate survives HID rebinds, and expired preparation
sends no flash requests. Physical write acceptance is pending. [Onboard write evidence](research/2026-12-11-onboard-profile-backup.md#apply-through-the-device-service).

## Onboard profile backup

The verified backup also reports the selected user slot when its address
matches the directory. The desktop presents it as a snapshot and drops it
on reconnect. The selection is read from the device. Read errors leave
the sector backup available.

The explicit Device-page read and CLI export collect the HID++ user directory
and its referenced profiles through the current device connection. A failed
checksum, incomplete sector, changed directory or replaced device prevents an
export. Generated USB replies verified four wire and sector cases. Private
X11 and Wayland each passed 20 commands, including clipboard export, failed
reads and reconnect. A private CLI fixture verified stdout JSON, a mismatched
response and a checksum error. Physical mouse acceptance and writes remain
open. [Onboard backup verification](research/2026-12-11-onboard-profile-backup.md)

## 0.16.0 public downloads and 0.17 release review

The 0.16.0 release passed verification of all nine public downloads.
The same downloaded application and helper passed 35 private audio
cases on each of three PipeWire stacks after initial signal-threshold
failures in two stacks. The native desktop pass covered 23 flows and
567 commands, plus private X11 and KWin foreground matching.
[Published verification](research/2026-12-11-0.16.0-release-acceptance.md).

For 0.17, an interrupted camera restore keeps its baseline and rereads the
device before retrying. The editor waits for confirmed restoration or
confirmed loss of ownership. Private tests cover failure followed by
recovery, partial restoration, a replacement, and an external value
change. The receiver firmware deadline is tested with a shortened operation
budget. The X11 resize fixture searches nested frames and still requires a
visible managed client. A private Xvfb fixture verifies nested selection with
an empty EWMH list and rejects a different process.

The package lifetime check expects the typed disconnect reply from an AppImage
camera helper read of a missing device. It still checks that an adjustment
against that missing device is rejected and that the pinned app survives
until the daemon shuts down.

## Show unreadable camera values

A published build displayed a default value and a hardware verification
badge when the driver reported a control without returning its current value.
Image now identifies the unreadable row and reports the count of verified
values. Defaults and reversible mode changes preserve the readings that
Discard needs to restore the previous settings. The previous candidate
could enable autofocus with unreadable manual focus, leaving an independent
contrast edit unrestored. The generated X11 and Weston Wayland fixture
verifies that **Use defaults** now changes only Contrast and **Discard**
restores it while autofocus stays off. It also checks the empty and partial
read states. The camera service test verifies rejection before a write when
an automatic mode would overwrite an unreadable manual exposure. A private candidate service
moved Contrast on a physical StreamCam (046d:0893) by one driver step and
verified the readback. The service restored the original contrast on the
same connection. All 17 current values matched the initial read after
restoration. This test did not start video. The partial-read case was synthetic.

## Preserve manual camera settings when a linked profile changes a mode

A linked profile could turn on autofocus even when the camera failed to
read the manual focus value needed for restoration. The profile now refuses
that mode change, and the worker verifies the baseline again before writing.
Synthetic service and driver checks cover an unreadable manual value, a
change between preparation and write, and a return to the original automatic
mode. [Foreground camera verification](research/2026-12-11-foreground-camera.md).

## Recheck camera modes immediately before dependent profile writes

A guarded camera batch now skips a dependent write when the relevant mode
changed or became unreadable. The worker also rechecks a mode after it
sets and verifies that mode itself. A synthetic shutter-priority to manual
change left exposure writable under both modes. Logilux kept the exposure
value in that changed mode and continued the independent brightness write.
The production helper tests confirm that brightness can still apply when a
lost manual baseline blocks the affected mode and dependent setting.
Restoration keeps its initial checks.
[Foreground camera verification](research/2026-12-11-foreground-camera.md#dependent-settings-and-mode-changes).

## Foreground camera release fixture

The GitHub pull request build caught a reader opening the generated camera
state during a helper write. The Rust fixture and Python helper now replace
that file atomically, so a concurrent reader sees one complete observation.
The fixture passed 30 repeated runs of its reconnect and restoration assertions.

## Verify foreground profiles on a physical StreamCam

The 0.64.0 AppImage preview changed brightness from 128 to 129 when a
linked window became active. Both X11 and KWin Wayland restored 128 when
the linked profile lost focus, when a persistent Desktop profile took over,
when the Image editor acquired control and on normal shutdown. Releasing
the editor reapplied the linked value. The test read each value from the
camera without opening capture. Separate X11 checks applied automatic modes
and one manual step each for focus, exposure and white balance. The service
restored the manual baselines after focus loss. Test cleanup verified the
camera's original modes and readings.
[Physical camera profile evidence](research/2026-12-11-foreground-camera.md#physical-streamcam-profile-switching).

## Racing wheel driver readback

The Device page reads the steering range of a bound Logitech G29, G920 or
Xbox G923. It also shows G29 accelerator and brake combination when available.
Four Rust scenarios passed, including a private service snapshot that returns
the current range, refreshes a changed value and clears it after detachment.
Duplicate serials, composite interfaces, invalid attributes, conflicting
values and same-port replacement were verified with synthetic sysfs.
Private X11 and Wayland fixtures each passed 13 commands with zero hardware
writes. The screenshot uses a synthetic G29.
The [source and acceptance note](research/2026-12-11-linux-wheel-readback.md)
records the model scope and remaining physical verification.

## GNOME Wayland application profiles

The Profiles editor installs the optional per-user Logilux Shell extension
from the app binary. Both GNOME Shell 46.0 and 50.1 passed native Wayland and
Xwayland focus matching, synthetic Steam metadata, overview and persistent
profile behavior, extension disable and re-enable, rejection of another
display and Shell restart. A separate 12-command Weston case verified the
embedded installer, exact installed bytes and temporary state cleanup.
The [verification record](research/2026-12-11-gnome-foreground.md) explains
the Shell boundary and physical acceptance still needed.

## Hosted Cargo artifact location correction

The first 0.14.0 package run stops before executing audio tests because the driver
assumes `debug/deps`; hosted Cargo reports its executables under
`debug/build/logilux/<hash>/out`. A failing named-inventory fixture reproduces
this. The guard now accepts Cargo artifacts anywhere inside the selected build
root's `debug` tree, while retaining executable, exact-name, nonempty-count and
same-hash checks. Six Python tests pass. Rust/audio implementation bytes are
unchanged; the failed hosted run does not count as audio acceptance.

## Audio review correction pass before 0.14.0

The single whole-audio review found four release blockers: reconnect ownership,
duplicate serial identities, an added preflight deadline and zero-test false
success in the two-stack gate. Regressions reproduce all four. Corrections capture
discovery evidence with serial/port keys, reject changed connections before
allocation, share the original startup deadline and enforce functional test
names/counts plus identical input hashes. The running-output label also retains
its pinned destination after an inventory replacement. USB HID keys deliberately
change before 1.0; previous settings are retained for export, require re-entry for
the new gear identity, and are not migrated. Physical headset acceptance and
release delivery remain pending. Source checks pass 712 full/532 headless
(43 ignored), strict Clippy/fmt, six native desktop flows/258 commands and all
34 functional cases on two audio stacks with identical compiled inputs. See the [focused acceptance note](research/2026-12-10-headset-audio-routing-acceptance.md).

## Camera footer stability after StreamCam physical confirmation

The user reports both immediate slider changes and Discard restoration work on
StreamCam 0.13.0, then reports Apply blinks while dragging. Actual published-byte
private QA reproduces Save state flashing and two-pixel Apply movement. Two
semantic Rust regressions fail before the scoped interaction/layout correction
and pass afterward; 175 desktop tests pass. Native old-image regression also
fails at the intended geometry assertion with clean private cleanup. Full 692 /
headless 517 checks, strict Clippy and formatting pass. The held-drag native case
passes 24 commands on each backend after correcting a Wayland screenshot pointer
mutation in the fixture. All 26 camera flows / 428 commands now pass, and the
one fresh UI-scope review finds no Critical/Important or actionable Minor issues.
Final hosted CI/package and publication/download gates remain pending.

Runtime PR26 separately passes its final Rust/package runs and merges as
7727c9696389e3aa2e641189eeac4787adaeacde; feature branches are removed. Publication
of still-unreleased 0.13.1 waits for the footer correction, with accurate authored
notes. No second runtime review or rewrite of published 0.13.0 assets/notes.
See [focused evidence](research/2026-12-10-camera-footer-stability.md).

## Runtime review fixes before package delivery

The single runtime review catches an explicit RPM manifest that omits 14 staged
source/notice/archive files. Actual private RPM production first fails with those
unpackaged paths; adding ownership for both documentation trees and notice files
makes the RPM build and complete-payload query pass. Six packaging cases complete
in the private ordinary-user container, with one environment-gated Arch case
skipped there. This uses inert binaries; the real 0.13.1 product CI is still a gate.

Runtime acceptance-test/fixture changes now trigger the package workflow; stale
fetch-path prose is corrected. The camera receipt's preservation wording is
clarified as project policy, without claiming GitHub-enforced immutable releases.
No delivered asset, source tag or release note changes. No second runtime review.

## Runtime packaging targets 0.13.1 on the delivered camera base

The runtime work is rebased onto the 0.13.0 receipt/QA branch without changing
any runtime implementation/test/workflow blobs. Document conflicts preserve both
the completed camera evidence and runtime checkpoints. Version 0.13.1 is selected
after confirming no tag exists; it inherits IPC13 and unchanged saved schemas.
The daemon supervisor remains intact, with its obsolete shared-cache comment
updated to describe the retained ownership boundary.

Package staging also retains the complete pinned static libfuse source archive,
with byte/hash validation after an observed missing-source regression.
New notes describe only the runtime packaging correction. Source/patch hashes,
actual emitted bytes, original dependency notices and actual rebuilt-image
ownership/fixture checks remain distinct from normal FUSE/physical acceptance.
Final rebuilt-package CI, one whole-branch review and delivery remain open.
Published 0.13.0 and older notes/assets/tags are immutable.

## Runtime package acceptance wiring in development

The next checkpoint wires packed-prefix/provenance checks and generated launcher
fixtures into Actions. Both Ubuntu package checks now require actual-image
concurrent launch, helper continuity and boundary fixtures as the ordinary QA
user, alongside the retained existing lifetime/admin checks. Native packages must
contain the source/license notices. Container command bodies use quoted stdin
scripts to preserve deferred variables without ambiguous outer-shell quoting.
Actionlint with ShellCheck 0.10.0 and shell syntax checks pass. Actual rebuilt-
package CI remains a separate gate; no new runtime
asset is published by this checkpoint.

## Runtime provenance and notice staging checkpoint

The restored Task 2 provenance component passes nine checks against actual raw
and packed runtime bytes. It rejects changed code, patch/source hashes and an
official asset identity on the custom runtime; only the observed 16-byte packing
digest field is normalized. New package staging first fails for missing runtime
source/license material, then passes after native and generated AUR installation
include the pinned source/patch/build tree and full dependency notices. Five
packaging checks pass, including exact hashes of all eight retained original
notice texts; three installer staging checks pass. No host installation occurs.

The development fetch path invokes the verified runtime builder and emits the
custom build record. Whole-package runtime/lifetime/admin CI, version selection,
final review and delivery remain open. Published downloads are unchanged; the
camera 0.13.0 release and its actual downloads are verified separately. Do not use
this custom runtime to package the earlier camera release. Existing source and
schema/IPC versions will be taken from merged main before runtime delivery.

## Private per-launch AppImage runtime candidate verified

An actual 0.12.0 held-writer test first reproduces peer exit 126/Text file busy; two
idle helpers also share one extraction. The pinned original source is preserved
with seven verified Git blob/SHA256 identities. A separate patch creates unique
private roots and corrects nftw's zero-descriptor no-op and callback error return.
The first rootless builder fails on libfuse's mknod installer; library-only build
options correct the build without privileges. A later cleanup-denial fixture
exposes false success and passes after callback correction.

The rebuilt actual candidate passes three held-writer interleavings, four cold/four warm
parallel help, two retained-helper lifetimes and 11 boundary fixtures. State stays
private, outside/symlink targets survive and no camera/audio/device work runs.
Private FUSE mounting is denied, so normal FUSE remains unverified. The current
release path/downloads are unchanged; integration and final delivery gates remain.
See [candidate acceptance](research/2026-12-10-appimage-extraction-acceptance.md).

## 0.13.0 published and asset bytes verified

PR24 merges as 005a9d6 after final-head Rust runs 48551959806/48551943751 and
package run 48551959391 pass. Both camera feature branches are removed, with the
runtime branch and all stashes preserved. Stable release 48556400972 passes
build/publish and publishes nine assets; AUR registry upload skips while the
recipe ships. Actual downloads match API/manifest hashes, frozen notes/source,
541 exact source files/permissions and the strict 601-member portable layout.
AppImage/portable executables match, with glibc 2.35/2.34 and static JPEG decoding.

The actual downloaded AppImage passes 46 flows/830 commands on private X11 and
Wayland, with all command counts, zero fixture errors/physical writes, removed
private state and inactive previews verified. One Wayland attempt clicks duplicate
instructional text instead of Retry; the refined QA targets the button and
requires one CameraControls request. All affected cases pass. The failure is
retained and not counted as green; published artifact bytes remain unchanged.
Physical live-camera acceptance and the wider 1.0 roadmap remain open.
See [published acceptance](research/2026-12-10-0.13.0-release-acceptance.md).

## Hosted camera-menu test correction (historical checkpoint)

Final source head b69e3f3 passes package CI and all Rust/desktop gates through
preview, plus all X11 live flows. Wayland mode selection fails in OCR despite the
captured menu visibly containing Manual Mode. The same generated image reproduces
the miss; sparse OCR finds the exact menu item. A failing then passing preserved
image test adds that harness fallback, retaining exact hardware/cleanup assertions.
Both affected flows pass on both private backends (four flows / 66 commands);
The new exact-head hosted checks subsequently pass before publication, as
recorded above. No camera implementation or published 0.12.1 behavior changes
in this correction.

## Live-camera review corrections (historical checkpoint)

Development 0.13.0 now uses IPC13 for connection-bound read/write operations.
The single whole-branch review found five Important issues; the correction pass
adds fresh dependent manual baselines, bounded CameraControls helpers, source-
profile history ownership and exact-Save display cleanup. A deadline observation
issue was also treated as Important and fixed. Each behavior has a failing then
passing regression. Strict Clippy, formatting and the final all-feature binary build pass. Full
all-feature tests pass 690/0/35 and headless 517/0/35 (passed/failed/ignored).
All 24 final live desktop flows / 374 commands pass on private X11/Wayland,
including mode-only restore and missed-notification reconnect. Both compact BRIO
read flows pass 14 commands each. All 18 preview regressions / 338 commands also
pass, for 42 live/preview source flows / 712 commands. Hosted/package and actual-
download delivery remain open. Published 0.12.1
remains frozen. [Focused evidence](research/2026-12-10-camera-live-controls-acceptance.md).

Unknown dependent baselines after uncertain mode writes remain explicit restoration
errors. Consecutive history compression is deferred; no physical camera/audio/
service/policy was modified by these checks. This is not a 1.0 readiness claim.

## Reversible live camera desktop checkpoint before review

Development 0.13.0/IPC12 now sends camera gestures immediately, coalesces them,
and restores preview history on Discard before clearing the draft or completing
close/profile-switch. Successful readback updates mode flags without overwriting
newer edits. Save commits matching history only after exact acknowledgement.
Restoration failure preserves drafts and detected external values with explicit
retry/leave choices. The backend checkpoint passed 645 all-feature and 507
headless tests (35 external cases ignored). Current desktop/native checks are
recorded in the [focused evidence](research/2026-12-10-camera-live-controls-acceptance.md);
published 0.12.1 remains unchanged. No host camera/audio/service was modified.

Full desktop checkpoint: 667 all-feature / 508 headless tests pass, 35 external
cases ignored, strict Clippy/fmt pass. Generated native X11 and Wayland each pass
17 commands proving slider-to-frame changes before Save and restoration on
Discard, with zero physical writes, no errors, no retained private state and no
active preview. The full-menu IPC decode and explicit-Apply metadata/boundary
regressions are covered. Ten live-control scenarios per backend pass, totaling 20 flows/304 commands,
including held replies, automatic modes, reconnect and close restoration. All nine existing preview regression cases per backend also pass (18/338),
for combined source acceptance of 38 flows/642 commands. Review and delivery gates
remain open.

## Earlier reversible camera-preview backend checkpoint

Development 0.13.0/IPC12 connects fresh camera identity checks to a retained-app
control helper with bounded transport, exact command/readback matching and owned
cleanup. Expected-current checks and previous-value replies support the requested
restoration on Discard. Fifteen core cases, eight owned/native-no-device helper
cases, five private service cases and desktop reply/hotplug guards pass with
strict Clippy/fmt. That checkpoint preceded the desktop interaction and screenshots now recorded above;
its final backend suites passed 645 all-feature / 507 headless cases.

The user reports repeated StreamCam preview and explicit Apply now work; this is
one-device user acceptance, not broad physical verification. The new requirement
is live preview with Discard restoring camera values. See
[backend evidence](research/2026-12-10-camera-live-controls-acceptance.md).

## Owned live-control helper component in development

A separate worker now retains the control helper executable, owns one child and
uses a shared two-second command/reply/exit deadline with bounded cleanup. Five
generated process cases pass after observed negative controls; full 628/headless
495 checks, strict Clippy/fmt pass, with 35 ignored (including two owned harness
entry points). Service/native-child/UI integration remains unfinished, and this
is not part of published 0.12.1. No physical camera was opened. See
[component evidence](research/2026-12-10-camera-live-controls-acceptance.md).

## Live camera control core in development

The single-adjustment core now distinguishes rejection before a write from an
uncertain attempted write, requires exact readback and returns refreshed metadata.
Its native adapter retains one verified camera FD across query/set/readback.
Eleven new regressions first fail, then pass alongside five existing control
cases. The service/helper/desktop integration is still unfinished; current sliders
remain draft-only until Save/Apply. Strict Clippy/fmt pass; full 623/headless 490 tests pass, with 33 external cases
ignored in each.
See [focused evidence](research/2026-12-10-camera-live-controls-acceptance.md).

## Transient camera-buffer recovery published in 0.12.1

The reported StreamCam retry error maps to a guard that fatally combines flagged,
empty and oversized buffers. Linux permits reuse of successfully dequeued
error-flagged buffers. Three new component regressions first fail with the old
behavior; after a bounded requeue loop all 14 capture tests pass. The original
deadline, hard bounds, cancellation and ownership rules are retained. A generated
helper-child startup/live-loss case publishes contiguous valid frames and cleans
up successfully. Version 0.12.1/IPC 11 has no profile schema change. Full 612/
headless 479 tests, strict Clippy/fmt and the final desktop rebuild pass; 33 external
cases remain explicitly ignored. All 18 generated native flows/338 commands pass
on private X11/Wayland, without physical writes or retained private state.
Focused new-diff review found no Critical/Important issues. Final-head hosted Rust
and package checks passed. Stable 0.12.1 and all nine downloads match frozen source,
notes and hashes. The downloaded AppImage passes 22 native flows/450 commands
across private X11/Wayland, without physical writes or retained private state.
Main CI also passed after merging.
Physical acceptance is not claimed.
See [focused evidence](research/2026-12-10-camera-frame-recovery-acceptance.md) and
[published release acceptance](research/2026-12-10-0.12.1-release-acceptance.md).

Camera sliders currently edit a profile draft until Save/Apply. The user has not
confirmed whether explicit Apply updates the image; live camera adjustment stays
open alongside the preview failure correction. The separate AppImage runtime
candidate/task2 work is preserved and will resume afterward.

## 0.12.0 published and actual downloads verified

PR20 merged as d63c96d after final-head Rust/package gates passed; main Rust
run 48477791166 passed afterward. The stable
release workflow 48477820733 passed full 605/optimized 37 Rust tests, 27 private
audio cases and clean package installation/removal/setup, then published all nine
assets. AUR registry upload skipped; the tested recipe is included. Downloads
match API/manifest digests, 515 exact source files/permissions, strict 573-member
archive layout, authored notes, AUR hook/hash and AppImage/portable executables.
The actual AppImage passes 22 native flows / 450 commands across private X11 and
Wayland, with no unexpected errors or physical writes and cleaned private state.
The measured gate/compressor iteration is delivered; full 1.0 remains open. See
[published acceptance](research/2026-12-10-0.12.0-release-acceptance.md).

The next reliability investigation reproduces shared-TMPDIR `Text file busy`
using the actual 0.11 AppImage in three controlled writer overlaps. Sixteen normal
parallel launches succeed; an attempted cleanup-deletion reproduction does not
fail as predicted. These distinct results are retained in the
[runtime evidence](research/2026-12-10-appimage-fallback-concurrency.md). No runtime
fix is included in 0.12 and no host devices/services/settings were changed.

## Package smoke assertion corrected against actual CI packages

The 0.12.0 package run fails because OCR returns Signalcleanup while a literal
assertion requires Signal cleanup. The fixture now selects that visible label
with the existing exact, whitespace-tolerant target matcher, then retains both
cleanup-control assertions. Native X11/Wayland five-command flows and the actual
CI-built Debian/AppImage Ubuntu 22.04 installation/removal/policy/lifetime block
pass. Both Rust CI runs at the old head pass; final-head package/CI gates remain
required. No product Rust changed. See [retained failure and correction](research/2026-12-10-package-ui-text-acceptance.md).

## Measured gate/compressor connected to the existing microphone chain

The existing voice pipeline now uses the measured core through its mono adapter.
A native quiet-capture integration test first fails against the old pipeline,
then passes for whole and irregular reads; late non-finite input preserves PCM
and state. Two old dynamics tests assumed a closed startup gate or zero delay;
they now test a settled gate opening and explicit measured signal alignment,
retaining attack/hold/release/floor sensitivity. An impulse verifies 960 frames
for noise reduction, gate/compressor and limiting together. Development is
0.12.0 with unchanged settings/IPC schema. Full 605/headless 472, optimized 34,
strict Clippy/fmt, 27 private audio cases and two 50-command native desktop flows
pass. Independent review found no Critical/Important issues; final CI and release acceptance remain pending. See
[focused acceptance](research/2026-12-10-native-gating-acceptance.md).

## Measured gate/compressor core in development

The new original Rust core and mono arbitrary-read adapter consume unchanged
settings, with complete-call validation and measured per-stage signal delay.
Bundled synthetic native fixtures cover every factory mono level-change case,
default stereo linking and initial single-stage operation. All 603 full-suite Rust tests pass, including eight new gating tests; 33
external integration cases are explicitly skipped. The live microphone
chain integration followed in the next checkpoint. See the [design](superpowers/specs/2026-12-10-native-gating-design.md)
and [implementation plan](superpowers/plans/2026-12-10-native-gating.md).

## All factory gate/compressor configurations and mono bypass measured

The stereo and mono matrices complete 10,752 guarded native Process calls across
all 12 presets and four additional initial mono bypass configurations. Single
stages delay the captured signal by 128 frames although the native API reports
256. Both/master bypass preserve exact input bits. A first Ubuntu 22.04 model
check fails because of further logarithm differences; a float64-logarithm variant
restores consistent host/Ubuntu results, leaving only Warm's previously traced
small difference. No application DSP code has changed. See
[the full matrix and numerical boundary](research/2026-12-10-gating-factory-matrix.md).

## Native factory preset measured; numerical difference isolated

The Warm and Vintage gate/compressor parameters pass 384 guarded native Process
calls on the same exact input PCM as the default experiment. An original
parameterized Rust model matches two cases exactly; the third differs in 150
words by at most 1.4901161 × 10⁻⁸. A separate 4,004-call native scalar experiment
finds five one-step logarithm differences. A diagnostic-only substitution removes
all output differences; no lookup or model is integrated into the application.
Other configurations, toggles, updates and rates remain open. See
[the preset measurement and numerical boundary](research/2026-12-10-gating-factory-preset.md).

## 0.11.0 published and actual downloads verified

PR18 merged as05e5db2 after final-head Rust/package gates passed; main Rust passed
as well. Workflow48461127820 published all nine assets; registry AUR upload skipped.
Actual downloads pass API/manifest digests, authored notes,475 exact Git source
files, strict531-member archive layout, AUR hash/hook and AppImage/portable ELF
matching. The actual AppImage passes20 native flows/350 commands on both private
backends with no physical writes and cleaned state. Published toolchain is1.100.1;
local DSP prototypes use1.98.1. Apply delivery is complete while full1.0 remains
open. See [publication acceptance](research/2026-12-10-0.11.0-release-acceptance.md).

## Controlled levels and exact default-component prototypes

The pinned native component completed 384 guarded Process calls over longer
quiet, level-step and stereo-asymmetric signals, capturing exact input/output
words without changing native defaults. Thirteen further REA/Ghidra observations
establish chunk/coefficient/smoothing boundaries. Original Rust prototypes match
65,536 quiet-release words and all196,608 full default-case words; wrong-alignment
controls fail. Factory parameter changes, bypass/update and other rates remain
unverified, and no app DSP code changed. See [measurements and scope](research/2026-12-10-gating-levels-and-quiet-release.md).

## Standalone native gate/compressor reference measured

Eight further REA/Ghidra procedures establish configuration/parameter validation
and the remaining standalone ABI. A bounded private Wine namespace then completed
three fresh instances and 48 Process calls over generated silence, impulse and
tone: 26,560-byte instances, 256-frame reported/measured impulse delay, finite
output and intact guards. No host audio/device or Rust algorithm was changed.
The default-level signals do not establish gain curves or complete equivalence;
controlled level/parameter measurements are next. See the
[reference evidence](research/2026-12-10-gating-compressor-reference.md).

## Native late-cancel fixture strengthened

PR Rust run48456036219 recorded a second explicit preview session in the old
late-cancel flow while its matching push run passed. The flow placed whole-window
OCR inside the real five-second startup deadline. It now captures pending pixels,
reuses the observed button promptly, proves Off before navigation can mask Stop,
and checks the saved Starting/Stop image afterward. Exact one-Start, zero-open,
lease-expiry and complete-command assertions remain. See
[the retained failure and correction](research/2026-12-10-late-preview-fixture-acceptance.md).

## Pin CI and packaging actions to Node.js 24

Hosted runners warned that they were overriding the declared Node.js 20
runtime for cache and artifact actions. Both workflows now use full commit
pins for the Node.js 24 releases. The desktop jobs still verify the source
revision and executable checksums, and release archives still carry the
package checksum manifest.

## Package CI ownership-fixture signal correction

Package run48456036376 failed because the before-helper-guard fixture died from
SIGHUP rather than the required SIGKILL. A controlled HUP/CONT injection reproduced
its independent death path; the C fixture now ignores HUP and the Rust proof
exercises survival before killing the owner, retaining exact SIGKILL/reaping.
It passes with the production guard and fails in an isolated source copy without
that guard. Product lifecycle code is unchanged; final checks remain gates.
See [signal-isolation evidence](research/2026-12-10-camera-owner-signal-acceptance.md).

## Saved-revision hardware Apply in development

The next existing reliability iteration binds ApplyDevice to the intended saved
profile revision and includes profile/revision/device identity in its result.
Behavioral regressions first failed for stale service intent, missing wire
revision and delayed completion clearing newer pending settings. Development
0.11.0/IPC11 rejects stale intent before settings/discovery and preserves pending
work when the current unique saved revision or draft no longer matches. Wrong
reply context is refused; historical adapter reports remain explicitly historical.
Full595/headless462 tests, strict Clippy/fmt and two native six-command Apply
flows pass; 33 integration cases are explicitly ignored in each Rust suite. See
[acceptance evidence](research/2026-12-10-apply-revision-acceptance.md) and the
[implementation plan](superpowers/plans/2026-12-10-apply-saved-revision.md).
The single independent review of40640f3 found no actionable findings; final
CI/package/integration remain open.
This does not establish physical acceptance or complete unsupported-field coverage.

## 0.10.0 published; downloaded verification and QA follow-up

PR16 is merged and its feature branch removed. Release workflow48447898153
published all nine assets from3ddf749. API digests, the checksum manifest, authored
notes,467 source files, AUR hash/hook and AppImage/portable executables match.
Downloaded preview passes18 native flows with isolated temporary directories.
The later main CI exposed a manual-retry fixture racing automatic retries; a
separate QA branch makes that precondition explicit without changing app bytes.
Parallel fallback launches also exposed a shared AppImage extraction collision;
per-session QA TMPDIR fixes test isolation, while runtime concurrency remains a
1.0 item. The QA follow-up passes10 unit cases and all18 downloaded flows with334
processed commands. PR17 merged as0714a8c after both Rust runs and package CI
passed; preview delivery Task4 is archived with physical and fallback-concurrency
1.0 gates still open. See
[publication acceptance](research/2026-12-10-0.10.0-release-acceptance.md).

## Corrected preview candidate built and exercised

The review-corrected d95a993 candidate builds on Ubuntu 22.04 with a statically
linked JPEG codec and the existing glibc2.35/2.34 app/helper baseline. All28
optimized DSP and10 optimized headless character cases pass. The portable archive
matches466 tracked source files and both frozen executables. Its actual AppImage
passes all nine preview flows on both private native backends with18 completed
results and zero physical writes. The full Ubuntu 22.04/24.04, Fedora and Arch
install/removal/setup matrix exits0, including both Ubuntu AppImage lifetimes
and the container-only administrator path. PR16 is a draft while final CI and
delivery gates remain open. See the [corrected candidate record](research/2026-12-10-camera-preview-corrected-delivery.md).

## Compact preview remains visible during camera edits

At 940×640, Image now keeps a compact video/action card above an independent
control scroll pane. The profile save dock stays present before the first edit,
so dragging does not shift the controls. The original native regression loses
Stop after scrolling to Zoom; the corrected 32-command flow passes on private
X11 and Wayland with moving pixels before and during the edit, a full Zoom drag
saved in the synthetic profile, three opens/cleanups and minimum-size Retry.
Updated screenshots contain only generated video and synthetic state. Full
Rust tests pass 589 cases; headless remains 460 with unchanged backend source,
each with33 intentionally ignored entries. Strict Clippy and packaging/installer
contracts pass. All nine native preview flows pass on both backends with18
completed results, removed private state and zero physical writes. Corrected
package/CI/publication gates remain open; this does not establish physical support
or 1.0 readiness.
See the [correction evidence](research/2026-12-10-camera-preview-review-corrections.md).

## Native preview negotiation and restoration corrected

New scripted kernel-boundary regressions reproduce lost capture configuration,
unsupported optional ioctl rejection and rejection after an unusable preferred
mode. Cleanup now restores the pre-negotiation format and readable adjustable
interval after buffer release, retaining restoration failures for retry. Mode
selection has a 16-attempt ranked bound and preserves fatal driver errors.
Extended color fields require both advertised capability and returned validity
magic; otherwise base colorspace defaults apply. These are synthetic native-path
checks, separate from physical driver acceptance. Compact preview interaction
and final corrected-candidate validation remain open. See the
[correction evidence](research/2026-12-10-camera-preview-review-corrections.md).

## Preview navigation race corrected

Preview subscription now waits until a UI navigation transaction has reconciled
the selected view. The behavioral regression rejects a late Hello during that
transaction; all nine client tests pass. Navigation-only and dirty-close-only
generated-video flows pass on private X11 and Wayland displays with zero camera
opens, without a preceding Stop click. Four Important preview review findings
remain open, alongside corrected-candidate delivery and physical acceptance.
See the [correction evidence](research/2026-12-10-camera-preview-review-corrections.md).

## Explicit native webcam preview implemented

The 0.10.0 development desktop now has Start/Stop/Retry preview on Image,
independent of profiles and successful control reads. A dedicated cancellable
client authenticates the RPC and frame peer, validates session identity, keeps
only the latest complete RGB frame and updates an egui texture. Navigation,
disconnect, close/minimize intent and reported hidden viewports retire it without
saving drafts or changing microphone state. Wide controls scroll beside preview;
the minimum-size layout keeps preview and header read/retry actions reachable.

Seven Unix client tests and four App tests cover cancellation, late replies,
latest-only delivery, failure/retry, startup/stall/Stop bounds, missing cleanup
acknowledgment, selection and ordinary editor state. Six generated native flows
pass on each of X11 and Weston/Pixman, including changing pixels at both sizes,
unread/empty controls, no profile, Stop before the first frame, disconnect and
actual close/minimize. Full Rust572/headless444, strict Clippy and formatting
pass. CI retains explicit preview acceptance and failure artifacts. Current
synthetic screenshots, workflows and evidence are updated in the same change.
The existing read/BRIO/save/character/microphone flows and both 221-command page
matrices pass on X11 and Wayland; staged-source packaging and installer contracts pass.
Physical capture and final delivery remain open; this is not full vendor parity
or 1.0 readiness. See [desktop acceptance](research/2026-12-10-camera-preview-ui-acceptance.md).

The Ubuntu 22.04-compatible local candidate also passes all twelve packaged
AppImage preview flows and a new retained-descriptor Stop-before-Hello lifetime
check. All 28 optimized DSP cases pass; app/audio-helper ELF requirements remain
glibc2.35/2.34. Authored 0.10.0 release notes are prepared. The four-distribution
installation/setup/removal matrix and ten optimized headless character cases pass.
The fresh review now holds the candidate for fixes to late-start navigation,
helper parent-death startup, truncated JPEG rejection, format restoration,
mode negotiation, extended color metadata and compact preview/control interaction.
JPEG scan/first-frame and pre-exec owner-death regressions now pass with their
component corrections. Five other product findings remain to fix. Corrected
candidate checks, exact-head CI and published-byte acceptance remain open;
see the [local delivery checkpoint](research/2026-12-10-camera-preview-delivery-acceptance.md).

## Camera preview leases and service ownership implemented

Development source is now 0.10.0/IPC10 with schema5 unchanged. Start resolves fresh
camera inventory and returns a bounded authenticated Unix lease; a matching
subscriber is required before helper creation. Reserved previews prevent idle
replacement. Dedicated workers own cancellation, complete-frame forwarding,
graceful cleanup, forced termination and confirmed reaping independently of the
ordinary service queue. Pending owners retain their camera and service lock.

Twelve owned child/socket tests pass, including the actual Service process
crash with generated pixels and subreaper-confirmed helper death. Real service
RPC tests confirm Stop while a separate ordinary backend is demonstrably blocked,
fresh inventory and reserved-work shutdown protection. The startup-cancellation
handoff first reproduced Error instead of Stopped and is corrected. These are
synthetic/Linux process boundaries; no camera was opened. Desktop preview and
physical driver acceptance remain unfinished. The native factory pins its app
executable; a path-replacement regression first executed the replacement, then
passed after FD-based execution preserved the selected build across upgrades.
Final full 561/headless 437, strict Clippy/fmt, four packaging contracts and
three installer checks pass. The crash proof now isolates the signal path with
an owned paused producer; its earlier unreproduced status failure and diagnostic
boundaries are recorded in the acceptance note.
[Service acceptance](research/2026-12-09-camera-preview-service-acceptance.md).

## Camera capture helper verified in owned generated processes

The internal Rust child now enforces Hello before opening, bounded packet IO,
startup/live deadlines and independent Stop/EOF cancellation. It caps address
space, preserves tighter limits, disables core dumps and dies when its parent or
creator thread exits. Fourteen generated-child tests pass, including the actual
binary's stdin/stdout dispatch without HOME. Stop during partial initialization
first reproduced an Error and now confirms Stopped after successful cleanup;
cleanup failures remain errors. Interrupted frame bodies receive no appended
terminal packet.

Full 545/headless 421, strict Clippy and formatting pass. No camera was opened.
Task1's native backend/helper is complete; service leases, forced termination
and reaping of blocked driver calls, and desktop preview remain unfinished.
[Helper acceptance](research/2026-12-09-camera-helper-acceptance.md).

## Video-node reuse now fails before capture

A synthetic reassignment during probing kept the selected camera present through
its metadata node. The original resolver incorrectly accepted the reassigned
video node. Selection now rechecks that node's USB parent, and native opening
also compares the pinned file's filesystem device/inode/device number with the
current node. The replacement-object fixture and reassignment regression pass;
full 531/headless 407, strict Clippy and formatting pass. No camera was opened.
[Corrective evidence](research/2026-12-09-camera-capture-core-acceptance.md#corrective-node-reuse-check).
The isolated helper/resource limits, service leases and GUI remain unfinished.

## Native V4L2 capture core and cleanup verified at scripted boundaries

The capture engine and MMAP adapter are implemented with a pinned opened FD,
validated negotiated formats, bounded mappings and dequeued-only reads. Eight
scripted lifecycle cases pass; cancellation during decode and cleanup without
buffer ownership first reproduced errors and are corrected. Cleanup retains
failed resources for retry and stops queues even after failed startup. C header
checks match Rust layouts and fourteen ioctl values. No camera was opened.

Full 529/headless 405 and strict Clippy/fmt pass. The first full run exposed a
parallel-process socket-closure assumption in a playback fixture. Controlled
fork/exec evidence confirms the peer can survive until exec; the fixture now
waits for kernel-observed closure before the same transfer assertion. No product
audio change or test retry/serialization was added.
[Capture core acceptance](research/2026-12-09-camera-capture-core-acceptance.md).
The isolated helper/resource limits, service leases and GUI preview remain open.

## Webcam decoder verified with generated JPEG and YUYV frames

Seven decoder cases pass after RED: BT.601/709 full/limited color goldens,
padding, malformed input/layouts, RGB/grayscale JPEGs, negotiated dimensions,
bounds and aspect-preserving downscaling. A one-row oversized stride initially
passed and is now rejected. Deliberately disabling horizontal blending fails
the alternating-pixel resampling test; exact restoration passes. Full 515 and
headless 391 tests, strict Clippy/fmt and 28 optimized DSP cases pass.

The pinned image JPEG feature is active; regenerated dependency notices remain
unchanged. Its allocation setting is not a strict memory cap, so own buffers
are checked and the planned capture-helper process limit remains required.
Native MMAP/helper, service leases and GUI preview are still unfinished. No
physical camera was opened. [Decoder acceptance](research/2026-12-09-camera-decode-acceptance.md).

## Published 0.9.0 verified; full 1.0 work continues

PR #14 merged at c66f200 after corrected Rust/package CI. The stable release
workflow and main Rust CI pass. All nine public files match GitHub sizes/digests,
eight manifest entries, the frozen source/tag, all 426 source-archive files and
authored notes. The AUR recipe pins the public portable archive; its optional
registry job was skipped. Published notes and assets remain unchanged.

The published AppImage, Debian and portable app/helper bytes equal the packaged
pair that passed 27 private audio cases. Its source preserves 0.12000 amplitude
through 1024/2048/4096-frame quanta. Actual public-AppImage 85-command graph and
10-command mode flows pass on private X11 and Weston Wayland, with no fixture
errors, physical writes or retained state. The final source validation passes
503 full and 379 headless tests, strict Clippy/fmt and 28 optimized DSP cases.
The feature branch is deleted; preview work is preserved.
[Release receipt](research/2026-12-09-0.9.0-release-acceptance.md).

Earlier candidate checkpoints below retain their then-current state. Physical
acceptance, vendor DSP equivalence, the reported onboard mismatch, preview and
other full 1.0 requirements remain open.

## Forced server buffers exposed and corrected live microphone sample loss

A post-review private1024-frame probe failed at amplitude0.11232 versus0.12000:
the publisher's fixed20ms queue was smaller than a live quantum. It now uses two
recent live quanta, capped at64KiB, and returns to20ms for absent/stale consumers.
The exact tone passes at1024/2048/4096 on current and actual old PipeWire without
relaxing the original tolerance. Three new pure cases pass; full503/headless379
and Clippy/fmt pass. Package CI now explicitly runs guarded native/application
audio targets after compilation. All27 guarded helper/application cases pass on both stacks, and removing the
live-window wiring reproduces the failure before exact restoration. Corrected
binaries still require package rebuild acceptance; the prior local candidate is not
promotable. [Evidence](research/2026-12-09-native-voice-source-integration-acceptance.md#corrective-live-buffer-boundary-check-before-merge).

## Webcam preview resumed: bounded packet contract verified

The preserved preview branch is rebased onto the frozen 0.9.0 source. Five
packet-contract tests first fail with the missing module, then pass after
restoring the codec and declaration. Header/session/direction, RGB dimensions,
sequence, truncation and bounded error validation precede payload admission.
Full 508/headless 384, strict Clippy and formatting pass. No camera was opened.
[Packet acceptance](research/2026-12-09-camera-frame-contract.md).

The preview target is now 0.10.0/IPC10, with the version/service change deferred
together until its contract is implemented. Decode, native MMAP/helper, service
leases and desktop preview remain unfinished; the full task stays in progress.
The old source and unrelated documentation changes remain preserved in the stash.

## Whole-branch review completed; stale status statements corrected

The single planned review covered production, native FFI/lifecycle, UI/state/IPC,
packages and evidence from914a2ea through1e702fa. No Critical or Important issue
was found. The one Minor finding was verified: four contributor/spec/research
statements still described superseded transport or local delivery failures.
They now link to completed acceptance while retaining historical measurements.
The reviewer independently passed51 pure audio, installer3 and packaging4 checks.
Every declined physical/vendor/rate/layout/compositor/latency/publication/preview
boundary has an explicit executor ruling and remains open where unverified.
CI, merge, immutable publication and downloaded-byte acceptance are next.

## 0.9 local delivery checks passed; final review and CI next

Built the actual app/helper release pair on Ubuntu 22.04 with all features and
its PipeWire 0.3.48 libraries. All28 optimized DSP cases pass; ELF inspection
confirms the glibc2.35 baseline. Actual deb/rpm/AUR install/UI/removal checks
pass on Ubuntu 22.04/24.04, Fedora45 and Arch, with portable daemon/helper
lifetime, policy cancellation/repair and isolated administrator setup accepted.
The release binary passes graph85/modes10 on private X11 and Wayland at both
sizes, with no fixture errors, physical writes or retained private state.

Actionlint caught checksum assembly's read/write pipeline; fixed input discovery
now precedes manifest creation and requires eight payloads before the ninth
checksum asset. Exact shell checks reject incomplete/extra sets and verify stale
manifest exclusion and spaced names without suppression. The workflow explicitly
installs AppImage's file dependency. Authored0.9 notes and delivery docs are
current. [Local evidence](research/2026-12-09-headphones-delivery-acceptance.md)
records immutable source/build inputs and limits. Final whole-branch review,
CI, merge/publication and downloaded-byte acceptance remain; no1.0 claim.

## Native virtual microphone integrated; older idle and recovery failures fixed

VoiceJob now connects native capture through Rust processing to an owned native
source, retaining the same source helper/node/serial across Restart. Both helpers
keep their creator lifetime and are reaped on Stop or daemon death. The worker
checks source liveness even without fresh capture data. New jobs need no source
module/FIFO or Pulse control query to remove their export.

All 17 private application cases pass on current PipeWire and actual 0.3.48:
playback6/service3/voice8, including frame progress without recorders, measured
PCM, stable Restart, actual helper faults and exact legacy orphan recovery.
Recovery confirms full arguments and disappearance before marker deletion;
unknown/foreign exports remain intact. Full 500/headless 376, strict Clippy/fmt,
packaging4/installer3 pass. Negative ownership/confirmation/liveness controls
fail as intended and production files are restored. Final restored receipts,
remaining installed-artifact/review/physical/vendor gates and scope are in
[application acceptance](research/2026-12-09-native-voice-source-integration-acceptance.md).

## Native virtual source helper verified on both audio stacks

The paired Rust helper now publishes an owned mono Logilux Microphone source.
Native client PID and node/client/port serials precede readiness and PCM. Input
admission runs independently of recorder callbacks, retaining only the latest
20ms of finite PCM and at most three partial bytes. Actual older tests showed
that a detached source can remain STREAMING without callbacks; checking that
state alone was insufficient and the failed assertion is retained.

Two source cases pass on current PipeWire and actual0.3.48: repeated idle /
record / detach / record, measured750Hz amplitude0.12000, bounded complete and
malformed EOF, and source removal on helper death. Six pure source cases plus a
mono scheduler regression pass; three deliberate ownership/finite/queue faults
are caught, restored, and rerun. Full494/headless370 and Clippy/fmt pass.
VoiceJob still uses the legacy export: application integration and exact orphan
recovery are next, and no release/physical/vendor-equivalence claim is made.
See [source helper acceptance](research/2026-12-09-native-source-helper-acceptance.md).

## Native microphone Start/Restart integrated; older export failure exposed

The app now consumes native capture after the exact version/protocol prefix,
with managed creator-thread lifetime, source pinning and stable-export Restart.
Four parent/ownership regressions pass, including request-thread exit and an
exited leader whose inherited writer previously survived. Shared deadlines keep
modern blocked-control worker Stop near905ms; pending cleanup remains recoverable.
Full487/headless363, Clippy/fmt, packaging4/installer3 pass. Modern playback6 /
service3 / microphone6 pass with actual frame-progress checks.

Ubuntu 22.04 now passes all six playback cases and combined microphone PCM.
Stronger service checks expose a separate legacy virtual-export failure: old
module-pipe-source ignores source properties, does not drain while unconsumed,
and lacks the cleanup metadata. Its runtime failures and exact source evidence
are retained. Native source export and strict legacy recovery are next; complete
compatibility and release acceptance remain open. See [voice integration](research/2026-12-09-native-voice-integration-acceptance.md).

## Native capture helper verified before application integration

The paired Rust helper now supports pinned native capture with incoming-link
proofs, shared-source access, finite raw mono output, normalized stereo mixing
and64KiB bounded nonblocking backpressure. Eight route/PCM and three chunk
regressions pass. Actual mono/stereo/monitor, same-name replacement and blocked
parent-pipe cases pass on modern and Ubuntu 22.04 stacks. A combined modern run
passes all12 capture/playback helper and application playback cases. Full483 /
headless359 and strict Clippy/fmt pass. No physical capture or host changes.

Source inspection resolved the old header's missing EMPTY constant and the
synthetic writer's unpaced pipe-tunnel overruns; original PCM checks stay intact.
VoiceJob still uses pw-cat and its older-stack failure remains open. Next wire
Start/Restart to the verified helper with managed creator-thread lifetime,
versioned readiness and stable-export rollback, then verify actual application
and installed artifacts. See [capture acceptance](research/2026-12-09-native-capture-helper-acceptance.md).

## Native playback connected to the application and package payloads

PlaybackJob and the service now launch the paired Rust helper, wait for a bounded
matching-version acknowledgement and independently verify the route before
Running. Missing/wrong helpers roll back. Native/tar/AppDir/AUR and user installer
payloads include both executables and use the system PipeWire library/plugins.
Full472/headless348, Clippy/fmt, packaging4/installer3 pass. Modern playback6,
service3, helper3 and microphone5 pass. Ubuntu 22.04 now measures correct processed
stereo and passes5/6 playback cases; its combined case still fails because the
unchanged microphone capture rejects pw-cat --raw. This failure stays open.
Installed artifacts, capture replacement and final review remain delivery gates.
See [integration acceptance](research/2026-12-09-native-playback-integration-acceptance.md).

## Native Rust playback helper verified on two stacks

The development helper now transfers bounded raw stereo through its own verified
PipeWire links on both modern and Ubuntu 22.04 servers. Independent graph checks,
channel measurements, unrelated-client churn, same-name target replacement,
complete/truncated EOF and missing-target failure pass. Native bindings compile
against actual0.3.48 headers; all469/full and345/headless tests pass. A copied-file-
descriptor regression also fixes playback-directory lock release. Application
integration and paired packaging remain open; no shipped compatibility or
physical/vendor equivalence claim. See [helper acceptance](research/2026-12-09-native-playback-helper-acceptance.md).

## Serial-aware route proof and bounded PCM admission

Two Rust components now pin native node/client/port/link identities and channel
endpoints, then admit PCM only after readiness. Invalidated proofs latch closed.
The PCM component reads at most once per render, retains at most seven partial
bytes, preserves finite F32LE sample bits and rejects malformed/nonfinite input.
Thirteen regressions include a real nonblocking pipe. Negative controls prove
the stale-channel and pending-read checks can fail; retained native graphs pass
or reject for their expected endpoint mapping. Full456/headless332 tests pass.

These components are not wired into the application transport. Its older-stack
failure and native helper integration remain open; this is not a shipped audio
fix. See the [component acceptance](research/2026-12-09-playback-route-proof.md).

## Transport candidates measured against actual Linux stacks

The older-stack failure now has source-grounded alternatives and retained native
probes. pacat reaches the target but identifies the Pulse bridge as native client
owner, so it cannot preserve the current child-PID proof. A Rust helper using
low-level PipeWire bindings compiles inside Ubuntu 22.04 and passes generated
stereo, ownership, explicit-link target-loss and same-name replacement probes.
The high-level binding prototype failed against its actual older video headers.

Two current-stack explicit-link probes exposed a stale numeric-port mapping and
swapped channels. A diagnostic run with unchanged port serials passed, without a
code correction; it does not resolve the race. Node/port serials and both actual
link endpoints must be verified before PCM is admitted. Production code and its
dependency lockfile remain unchanged. The transport decision is proposed and
the integrated release gate remains open. See the [transport investigation](research/2026-12-09-native-audio-transport-decision.md).

## Older audio-stack checks exposed a transport gate

Integration verifies443 full/319 headless tests, strict Clippy, package contracts
and Actionlint. Host private playback/service/microphone and native microphone
restart flows pass. An Ubuntu 22.04 image and baseline-linked test binaries now
exercise PipeWire 0.3.48/WirePlumber 0.4.8, without hardware mounts or host audio.
The helper supports its inspected Lua configuration only in an explicitly
isolated container, requires loaded guard proofs and rejects unknown layouts.

That run found a real startup mismatch: older exports omit device.string. The
backend now retains exact module-argument, owner-link and pinned index/serial
proofs while accepting the observed metadata; two regressions pass after RED.
The next actual failure is its pw-cat lacking --raw/--properties. Transport
compatibility remains a delivery gate before fresh review and release. A
concurrent host stress run also hit the cleanup deadline; the worker reported
pending recovery within its bound. Serial native acceptance passes without
relaxing that bound. See [stack evidence](research/2026-12-09-audio-stack-acceptance.md).

## Headphones processing controls connected

Headphones now defaults to Playback EQ beside Onboard EQ. Inline and global
presets share the original three curves; microphone-only owners are excluded.
Output selection is explicit. Start/Update freeze saved owner/revision/gains and
wait for matching acknowledgements; Stop remains available across navigation,
dirty drafts and startup. Failed/mismatched replies preserve the prior status and
draft, and a successful retry replaces its error notice. Hardware Apply history
is retained separately without claiming current-revision proof. Unused duplicate
read caches were removed; canonical readings remain authoritative.

Eight new App/layout tests pass after RED. Both85-command X11/Wayland flows pass
with seven saves, four Start attempts, seven Update attempts and four Stop
attempts, including injected failures and Stop during pending Start. Both10-command
mode flows send no mutations. Full441 tests and strict Clippy/fmt pass. Updated
screenshots and KDE/backend guidance accompany the change. Integrated review,
packaging and release acceptance remain Task5; physical/vendor equivalence stays
open. See [Headphones evidence](research/2026-12-09-headphones-ui-acceptance.md).

## Playback EQ graph edits verified

The development Software equalizer page now has draggable fixed-frequency bands,
Up/Down gain edits and ten numeric fields that fit the minimum window. Native
testing caught IDs changing when the Save footer appeared, dropping either a drag
or numeric focus; both now stay stable. A separate input regression caught the
last movement being lost when release arrived in the same frame. Private X11 and
Wayland flows persist exact gains with three explicit saves and no audio or
hardware mutation;433 full tests and strict Clippy pass. Headphones integration,
inline presets and saved-revision Start/Update/Stop controls remain in progress.
See [editor evidence](research/2026-12-09-playback-editor-acceptance.md).

## Failed playback startup remains recoverable

A failed Start previously left the service's cached playback status at Stopped,
including when an owned export still awaited confirmed cleanup. Two regressions
reproduced that misleading status before the handler changed. The service now
retains the failed owner, saved gains and error, allowing explicit Stop to retry
recovery. A private daemon test creates a real export, loses its load reply,
blocks unload, then restores control access and verifies Stop removes only the
playback resources while the microphone remains running. All three native
playback service cases pass. Headphones desktop implementation remains in progress.

## Playback saved-revision service connected

The 0.9.0 / IPC9 candidate now starts and updates EQ from the exact saved profile
revision, reports typed acknowledgements, preserves another microphone route and
stops a deleted owner. Stale/deleted-profile and playback-only idle/upgrade
regressions pass after RED. Two private native cases verify the actual service
flow and daemon restart recovery while retaining saved profiles. Schema5 stays
unchanged. Final429 full/317 headless, strict Clippy/fmt, five private microphone
regressions, package contracts and X11/Wayland upgrade flows pass. The process
fixture now observes descendant exit within its unchanged budget after a failed
instant-exit assumption; production termination code is unchanged. Desktop
controls and final integrated delivery remain pending; see
the [service evidence](research/2026-12-09-playback-service-acceptance.md).

## Continuous headphone EQ backend verified

The persistent Rust backend now delivers measured stereo PCM, applies acknowledged
revision updates without changing the virtual output, and keeps the synthetic
microphone running. Private consumer amplitudes change from 0.080/0.080 to
0.152/0.042 with the selected EQ, then return to 0.080/0.080 with Flat.

Six private-server cases cover processed output, real blocked playback, target
loss without fallback, blocked server cleanup, startup faults and process-crash
recovery that preserves another live job. Strict deadline tests caught and fixed
small Start/Stop overruns; uncertain cleanup remains visible and retryable. Full
426 / headless 314 tests, strict Clippy/fmt, native lifecycle and caller-thread
lifetime checks pass. No physical capture/output or host audio changes occurred.

The backend is not yet exposed by the app. Saved-revision service IPC and the
Headphones UI are next; complete vendor equivalence and physical acceptance stay
open. See the [focused evidence](research/2026-12-08-headphone-eq-acceptance.md).

## Headphone EQ native route factory

The owned factory now confirms exact export/target/client link readiness and
retains export identity through valid gain changes. Native private-server checks
reject a same-name target replacement and verify idempotent child/export/FIFO
cleanup within the one-second assertion. Full421/headless309 and strict Clippy/
fmt pass. Persistent worker, actual processed output, service and UI remain
pending; this is not yet a user-accessible playback feature.

## Headphone EQ transfer and child ownership

Four socket-pair and three child-process regressions pass after RED, with420
full/308 headless tests and strict Clippy/fmt. They verify exact fragmented PCM,
complete-frame accounting, cancellable blocked I/O, rejected bad input/updates,
and owned child lifetime. Actual creator-thread death confirms playback must
spawn in its persistent worker. The complete route factory/worker remains pending.

## Headphone EQ native export lifecycle

The actual Rust server adapter loads two private exports, verifies ownership,
removes one without touching the other, and recovers an orphan with defaults
unchanged. Native execution exposed a trailing-tab field hidden by the earlier
probe; a failing regression and formatter-source check grounded its correction.
Full413/headless301 and strict Clippy/fmt pass. The reusable private-server
launcher also passes all five microphone lifecycle checks. Processed playback,
service and UI remain unfinished; see the [acceptance record](research/2026-12-08-headphone-eq-acceptance.md).

## Headphone EQ private-resource milestone

The pending playback export now has private FIFO/marker ownership and an exclusive
state lock. Four filesystem regressions pass, including interrupted creation,
scoped recovery and replaced/symlinked resources; full408/headless296 and strict
Clippy/fmt pass. Server cleanup and the audio worker remain pending.

## Headphone EQ export ownership milestone

Actual private-server argument encoding now grounds the export planner and exact
module ownership parser. Four regressions pass after an initial RED, with404
full/292 headless tests and strict Clippy/fmt on the integrated0.8.4 baseline.
No route is started by this code yet; owned resource/lifecycle and processed-audio
acceptance remain pending. See the [focused record](research/2026-12-08-headphone-eq-acceptance.md).

## Headphone EQ real target metadata correction

A private silent-stream probe confirms serial pinning and no fallback to a
same-name replacement. Actual client metadata exposed an incorrect synthetic
PID location; the ownership guard now joins stream/client identities and checks
the server PID. Its regression failed before correction;8 target/full330/
headless245/strict Clippy/fmt pass. This remains route groundwork, with no
physical playback or claim of completed EQ integration.

## Headphone EQ bounded command milestone

The new output route's control-command runner passes four scripted deadline,
cancellation, size-bound and inherited-pipe cases. It never waits on blocking
reader threads and preserves owned PID identity through group cleanup. Full329/
headless244, strict Clippy and formatting pass. Route/export/worker integration
remains unfinished; no audio graph or installed microphone was changed.

## Headphone EQ target identity milestone

Seven pure output-inventory and stream-link checks now pass, including duplicate
identity, missing serial, same-name replacement, feedback export rejection and
exact child ownership. Headless240, strict Clippy and formatting pass on the
preserved feature branch. This does not start audio: the bounded worker/export
and actual private-graph target-loss acceptance remain Task2 work.

## Headphone EQ processor milestone

The bounded stereo byte adapter passes7 targeted and233 headless tests, strict
Clippy and fmt: measured tone response/channel isolation, Flat bit preservation,
fragmented input, atomic rejection and smooth/coalesced gain updates. A separate
synthetic-only pipe-sink probe verified the export mechanism and cleaned up with
both real audio defaults unchanged. Playback routing/service/UI remain pending;
the shipped software EQ is still saved-only. See the
[focused record](research/2026-12-08-headphone-eq-acceptance.md).

## 0.8.4 published and accepted

PR12 merged at90217fd after green Rust/package CI. All nine published0.8.4
downloads match their digests, frozen source, authored notes and AUR archive
hash. The downloaded AppImage passes real0.8.3 idle upgrade, build/IPC handshake,
administrator setup/private-cache cleanup, parent/daemon lifetime and both
X11/Wayland upgrade7/automatic-read15/actual-resize7 flows. All fixtures clean
owned state and avoid host hardware/audio/input changes. Native Debian payload
and AUR hook inspection also pass. Registry publication remains unconfigured.
See the [published acceptance](research/2026-12-09-0.8.4-release-acceptance.md).

This completes the reliability/installer increment. Headphone playback EQ,
camera preview and the remaining vendor behavior/device work stay in the
active1.0 scope; no full parity or1.0 readiness is claimed.

## Reference analysis and final CI follow-up

REA6.7.0 initially had no configured native decompiler. Official checksum-verified
Ghidra12.1.4 now passes readiness and actually decompiles the pinned Blue VO!CE
processing/gating entry points. The [evidence audit](research/2026-12-09-rea-evidence-audit.md)
records observations and remaining reconstruction/measurement work; no DSP
equivalence claim or product algorithm change follows from decompilation alone.

The real enabled user-manager upgrade passes on hosted CI after removing
unrelated fixture home/accounting initialization. The distro package matrix
passes Ubuntu 22/24, Fedora and Arch. A separate43-command Wayland clipboard
flow needed the verified Copy report OCR crop and exact original-rendering
fallback for Import; local actual clipboard assertions now pass. Final-head CI
and public artifacts are still required.

## 0.8.4 final review fixes in progress

The review held the draft for installer trust/override behavior and upgrade/
reconnect edge cases. Regression-tested fixes now cover private administrator
extraction, masks and offline activation, in-flight topology, silent receivers,
client deadlines, managed user-unit handoff and foreground terminal auth. The
full verification and package matrix are being rerun; this is not yet a release.
The frozen local source passes381 Rust/269 headless tests and strict Clippy/fmt;
actual AppImage administrator extraction and override/offline checks pass in
disposable containers. Exact OCR targeting now also passes the prior packaged
candidate on Ubuntu 22/Tesseract4. Actual hosted-manager and fresh distro artifact
acceptance are still required before merge/publication.
All five opt-in microphone route/lifecycle cases passed against a private
PipeWire/Pulse/WirePlumber server with hardware monitors disabled and no host
stream changes. See the focused [installer acceptance](research/2026-12-08-device-access-acceptance.md).

## Installer-owned access candidate

Logilux now ships its own active-seat device policy and uinput boot setup.
Native package hooks activate it; portable installation requests administrator
setup, and Gear/Settings provide an explicit asynchronous retry. Cancellation
preserves drafts and live audio. Temporary-filesystem, real CLI, user-installer,
AUR staging and X11/Wayland setup checks pass; full366/headless255 Rust tests.
Fourteen inert-authenticator native commands and the actual AppImage daemon
extraction lifetime/Stop cleanup pass in a disposable Arch container. Native
package installation/removal and final review acceptance are next. See the
[focused acceptance](research/2026-12-08-device-access-acceptance.md).

## Delivery resilience and installer follow-up

The 0.8.4 delivery audit adds unchanged-ID fast reconnect invalidation and
ignores unrelated inherited AppImage launchers. Full Rust tests pass; the new
installer-owned access policy is being incorporated before release. See the
[installer design](superpowers/specs/2026-12-08-device-access-design.md) and
[acceptance](research/2026-12-08-upgrade-autoread-resize-acceptance.md).

## Verify Wayland profile import after resizing

The native clipboard test imports the pasted profile after resizing the
dialog to 940×640 and then 1180×740. It identifies the painted **Import
profile** button in the current window and verifies that the service
receives exactly one import with the original Unicode name and settings.
The hosted test clicked fixed coordinates after resizing and sent no import
request.
[Hosted failure](https://github.com/jonasthim/logilux/actions/runs/49569456823/job/152638789160).

A later hosted run hit the disabled import action during an automatic read.
The dialog now queues one import on the existing service worker. The private
Wayland fixture connects a generated camera and holds its read through the
click. It checks that the import reaches the service once after the read is
released and that the imported profile appears.
[Hosted failure](https://github.com/jonasthim/logilux/actions/runs/49759895179/job/153298571513).

## Verify KWin moves across differently scaled outputs

The public 0.62.0 AppImage and local 0.63.0 rehearsal AppImage each opened
on a private 100% KWin output and a private 125% output. Title-bar drags
moved the same window across both outputs. Each run verified the actual
surface scale, native edge resizing, maximize and restore at the new
scale, and the 940 × 640 minimum after moving back.
[Mixed-scale KWin checks](research/2026-12-12-kwin-fractional-resize.md#move-one-window-between-two-outputs).

## Native resizing candidate

The old frameless window ignored an actual east-edge drag. Eight native hit
regions now handle direction/cursor/primary presses, with maximized/fullscreen
suppression and adjacent title-bar controls preserved. Unit8-direction checks
pass. Both private Openbox/X11 and Weston desktop Wayland pass seven actual drag,
minimum, max-suppression, Restore and Close checks. Wayland commits real client
geometry and exactly four native resize requests; no assertion uses direct
window configuration as a substitute for dragging.

Weston desktop startup fade blocked pointer delivery even while the app rendered;
disabling that fixture animation admitted actual pointer events. Its interactive
resize then reached350×1 despite recorded940×640 minimum hints. One-point native
resize increments activate the pinned winit constraint path and the actual
minimum regression now passes, without overriding maximized/fullscreen/tiled
sizes. Source initialization uses the supported viewport command. Six native
session cleanup/readiness tests pass, including the new failed-WM cleanup case.
Full348 tests and strict Clippy/fmt pass before final integrated review. All
runtime extraction/input was private; no host packages or desktop were changed.

## Automatic device reads candidate

Camera/PRO X2/HID++ getters now run on connect/reconnect and30s freshness, selected
first, one request at a time after pending user actions. Five clock tests and an
initial epoch regression failed before implementation and pass now. Actual read
replies update observations; snapshots do not renew freshness. Connection epochs
and flight ownership reject late/repeated old replies without acknowledging a
new pending read. Receiver enrichment and manual reads avoid redundant polling.
Failures retry after2s/5s, then require manual Refresh; a lost automatic permission
reason reproduced before persistent bounded per-device details were added. Auto
success/failure does not replace previous manual feedback with recurring toasts.
Drafts and saved preferences remain separate from observations, with no setters
or capture. Unimplemented catalogue getters are skipped.

Full346 tests, strict Clippy/fmt and optimized build pass. New15-command automatic
camera/headset/HID++/unsupported/reconnect/draft flow passes on X11 and Weston;
41-command read recovery and11-command no-HID BRIO pass bothbackends.27 input/
26 microphone retry and221-command/80-image native matrix passX11. Logs retain
all requests plus automatic target/epoch details, no writes/capture and complete
private-state cleanup. Screenshots are refreshed under v0.8.4. Native resize,
final review/CI, physical acceptance and published artifacts remain.

## Service upgrade recovery candidate

The0.8.4 service upgrade transaction passes ten private process tests: idle
legacy/current-protocol old builds, active/unknown/newer protection, concurrent
launch, active work during final quiesced inspection, abandoned recovery, actual
SIGKILL recovery and stale reviewed-peer refusal. Five original end-to-end cases
failed under the old socket-presence check and pass after implementation.
Partial replies extended a60ms management budget to300ms; the shared deadline
regression now passes. A timed-out fake AppImage left its child alive; owned
startup process-group cleanup now passes. A newly exported/live service is
preserved because another window may already be using it. Original AppImage
launch path/arguments are checked; actual packaged mount lifetime remains for
final artifact acceptance.

Typed desktop errors retain connectivity after hardware-read failures and expose
a reviewed-peer Restart action for active older services. Invalid service state
shows an upgrade/connect message before empty gear or profile creation. Drafts
survive errors and the matching snapshot. A7-command synthetic native Restart
flow passes on X11 and Weston Wayland with one explicit shutdown, zero settings
writes/capture and complete state cleanup. Full336/headless244 tests, strict
Clippy/fmt and optimized build pass. Final branch review/CI/publication remain.
See the [acceptance record](research/2026-12-08-upgrade-autoread-resize-acceptance.md).

## Hold queued device adjustments until inventory refresh

A desktop worker test detected that publishing a device-change notification
during an automatic read cleared its queued paths. The old worker then
forwarded the waiting Apply before refreshing inventory. The worker now
retains the refresh requirement after publishing the notification. The test
checks that the queued Apply stays out of the service and a fresh Apply
reaches it after a successful inventory refresh.

## Processed udev hotplug refresh candidate

The worker now listens for USB/hidraw/video4linux device events and wakes promptly
instead of waiting for the three-second status interval. A20-event burst that
failed to wake the old loop now coalesces into one snapshot within one second.
Fake event-socket tests cover manual-command wakeup, last-sender teardown,
continuous-event debounce bounds and fallback after monitor failure. Real udev
uses the maintained0.9.3 crate; development/runtime dependencies and redistribution
notices are updated. Settings auto-read scheduling is not implemented yet, and
physical plug/unplug acceptance remains open. Full319/headless229 Rust tests, strict Clippy/fmt, optimized desktop build and packaging2 pass. The11-command no-HID BRIO UI flow passes on private X11 and Weston Wayland with two manual reads, zero writes/capture and complete state cleanup. No settings writes or capture.

## Upgrade / automatic read / resize work in progress

The reported BRIO4K Stream046d:086b is confirmed visible in Gear on CachyOS after
restarting a daemon whose executable had been replaced. Version0.8.3 discovery
was working in the CLI; the stale service was the GUI discrepancy. This confirms
discovery only, not camera setters or capture.

The0.8.4 candidate now identifies client/service package versions as well as IPC8.
A same-protocol older or unidentified client is rejected before profile mutation;
read-only bootstrap service information and atomic idle shutdown are available.
The regression first reproduced accepted stale writes and then passed, alongside
client metadata/bootstrap tests. Profile schema5 is unchanged. Service upgrade recovery and udev discovery are now implemented in the candidate;
automatic settings reads and native resize acceptance remain in progress. Nothing
from this candidate is published yet. The udev design uses processed device events and retains
periodic status/fallback refresh. See the [design](superpowers/specs/2026-12-08-upgrade-autoread-resize-design.md).

## BRIO discovery0.8.3 published and verified

PR11 merged atc429f44 after green Rust/package CI. All nine public release
artifacts match their digests, frozen source, authored notes and AUR checksum.
The downloaded AppImage passes both11-command X11/Wayland BRIO flows and reads
17 actual StreamCam controls without capture or writes. Remote physical BRIO
confirmation remains pending. Close old windows and stop the old daemon before
running the new build; prerelease AUR registry publication is separate.
The next user priority is a functional headphone EQ with draggable bands and
inline presets. Its design records the virtual-output feasibility evidence and
preserves the independent microphone stream. Preview work remains preserved.

## Video-only BRIO discovery candidate

The reported BRIO 4K Stream Edition USB ID046d:086b was already in the catalogue,
but discovery returned only HID devices and stopped early when hidraw was absent.
Independent USB-video enumeration now groups interfaces by physical USB ancestry,
preserves the scored HID control interface and keeps separate units distinct.
Camera IDs consistently include USB location plus serial where available; later
hot-plug regression prevents duplicate-serial identity transfer. Old development
camera preferences require saving under the new ID; no migration is introduced. The same
identities resolve camera control nodes with per-node capture capability filtering
and ambiguity rejection. Discovery uses only sysfs; no capture or hardware write.
Regression tests cover missing HID, unknown Logitech video, duplicate/empty
serials, multiple interfaces, HID/video joins, renumbering and exact control
identity. The single final review exposed cross-source identity collisions and a
lost HID control winner; both are regression-tested RED→GREEN. Prior310 full /
225 headless tests, strict Clippy/fmt and optimized build passed. A PR CI Xvfb
startup timeout reproduced with a deliberately delayed display; the bounded
readiness helper now handles slow/partial announcements with cleanup. Final
post-correction311 full /226 headless, strict Clippy/fmt, optimized build, native-
session5, packaging2 and both11-command X11/Wayland BRIO flows pass. Physical
BRIO/CachyOS acceptance remains pending; publication and downloaded acceptance
completed as recorded above. See the
[focused record](research/2026-12-08-v4l2-camera-discovery-acceptance.md).

## Device read-status candidate

Reproduced stale camera controls after an empty reply, cached proof after failed
reads, wrong-target/duplicate hardware reply acceptance and mismatched Apply
confirmation. Focused model/App regressions pass after targeted invalidation and
reply validation. The new41-command native recovery sequence passes on both X11
and private Weston Wayland: six reads, zero writes/capture, dirty draft retained.
The221-command page matrix and213 headless tests pass. After the single final
review fix pass and partial-identity regression,298 Rust tests pass; receiver metadata/canonical slots, adapter
reply families and unexpected microphone Start retry have regression coverage. Current
synthetic screenshots are refreshed under v0.8.2. Final/main hosted CI, clean package checks and all nine downloaded0.8.2 assets passed; the published AppImage passed both41-command X11 and private Weston Wayland recovery flows. See the
[focused record](research/2026-12-08-device-read-status-acceptance.md).

## Private Wayland reference baseline

The unchanged0.8.1 desktop renders through native Wayland on owned Weston/Pixman.
Actual draft/report clipboard reads and the40-command recovery flow pass at both
sizes. Existing X11 recovery40/character49/input27/retry26 remain green. Failed
compositor startup reaps the already-started display and closes descriptors.
The expanded43-command flow verifies exact UTF-8 draft copying and external
JSON paste/import with Robot character settings, zero unrelated operations and
both window sizes. The downloaded0.8.1 AppImage passes the same flow. CI explicitly
runs both Wayland sequences; failure artifacts include protocol/compositor logs.
An injected display-connection failure exposed and verified a harness cleanup
fix. This is reference Weston acceptance, not KWin/GNOME/physical hardware
equivalence. See the
[focused record](research/2026-12-08-wayland-acceptance.md).

## 0.8.1 published and downloaded artifacts verified

The public prerelease at 635c7f6 passes final/main CI and clean package checks.
All nine downloaded hashes/digests, notes, frozen source and AUR checksum match.
The downloaded AppImage passes actual synthetic Off→Giant consumer continuity,
missing-input rejection and Stop cleanup, plus 27/26/49 native input/retry/character
flows. No physical input was captured or default route changed. The 1.0 goal
continues with desktop/compositor acceptance; published notes remain immutable.

## 0.8.1 final review fixes verified

The single review pass corrected permanent Stop/wake races, disconnected
replacement acceptance, hidden input-only Restart, implicit source substitution
and stale Stop feedback. Each Important finding reproduced before correction.
Full 283/headless 213, strict Clippy/fmt and all five optimized synthetic audio
route/service checks pass. Native 27 source-only/26 retry/49 character and full
221-command/80-image flows pass; screenshots are refreshed. Final CI and public
package verification remain before the 0.8.1 prerelease.

## Character 0.8.0 integrated acceptance

276 full-feature/209 headless tests,28 optimized DSP checks,10 optimized headless
character checks, strict Clippy/fmt and 3 opt-in synthetic PipeWire lifecycle
checks pass. The actual published0.7.0 daemon refused a private schema 5 state
without changing either saved profile or Giant settings. No personal state used.

The complete native matrix passes 221 commands/80 fresh screenshots at both
window sizes, including errors/disconnect/long names. The 49-command character
flow passes with 0.8.0; earlier69/56/40 profile/macro/recovery flows pass current
IPC 6. Readme/home/voice/cleanup/character images are refreshed, authored0.8.0 notes
and 399 dependency notices retained. Packaging contracts/Actionlint/Python checks
pass. Independent review and its single regression-tested fix pass are complete;
final CI and release downloads remain to verify.

Ubuntu OCR casing on Off is handled by an explicit exact-word case-fold option
for that selector only. Three helper regressions and the full 49-command character
flow pass; saved values and operation-count checks remain exact.

## Requested character voices — real virtual output verified

The actual PipeWire route passes for Off and Giant: a synthetic 1kHz input stays
at 1kHz with Off and produces the expected 667.42 Hz component with Giant. Both
one-second captures contain192000 finite/bounded bytes. The shifted bin magnitude
was0.24201 versus0.00042 at the original frequency; Stop removed source/FIFO and
the default input remained unchanged. This is synthetic routing acceptance,
with physical microphone speech quality still open.

Version advanced 0.8.0 and authored prerelease notes are staged. Remaining final
work is broad UI/lifecycle/package acceptance and one fresh whole-branch review.
The save-integrity predecessor is merged1205bbe with main CI green; local and
remote feature branches were removed while character work stayed intact.

## Requested character voices — native controls verified

Added the Character tab within the existing Microphone page, retaining the
handoff design and explicit Off/Processing/Save/Restart behavior. Compact choices
and the pitch-delay note fit940x640. The 49-command native sequence verifies all
presets, saved payloads, unchanged cleanup, three explicit starts/stops, live
restart and no automatic hardware Apply/macro playback. Current IPC 6 also passes
profile-switch69, macro56 and recovery40 sequences. A controller test preserves
bypass and cleanup while marking saved live changes for explicit restart.

Native screenshots and docs are updated. CI adds desktop/headless/optimized
character coverage and caches Ubuntu 24 builds separately from release Ubuntu 22,
retaining successful compilation before GUI checks. Actual virtual-route audio
and release acceptance remain next; the 1.0 loop is still active.

## Requested character voices — chain and persistence

Character effects now process the actual VoiceStream after either existing
cleanup path. Full-chain tone tests verify shifted output; global bypass keeps
exact PCM bytes. The typed choice survives real SQLite reopen/export/import and
socket save/duplicate/import/reopen. Unknown values reject without overwriting
saved profiles; Off stays omitted from default JSON. Schema/database 5 and IPC 6
use existing version guards, without new migration machinery.

The two save-review defensive minors are fixed with observed failing regressions:
ambiguous saved IDs cannot confirm a save, and unexpected successful response
variants preserve drafts and unlock retry. 273 full-feature/209 headless tests and
28 optimized character/HP/limiter fixtures pass. UI and actual virtual-route
acceptance follow; the 1.0 readiness ledger remains open.

## Requested character voices — DSP checkpoint

Implemented standalone Off, Giant, Chipmunk, Robot and Radio processing in Rust.
Eight tests verify audible pitch changes, sidebands/filtering, arbitrary reads,
finite bounds, silence and transactional invalid PCM. An optimized/headless
sparse transient exposed dependency feature-dependent phase math; explicit std
math corrected the zero-bin NaN rather than hiding invalid output. The same
regression passes in desktop and optimized headless builds. Actual adapter timing
is faster than real time on this host; nominal pitch buffering adds21.3 ms.
The [acceptance note](research/2026-12-08-character-voice-acceptance.md) records
measurements and remaining integration/UI work. Full tests and strict Clippy
pass; license notices cover399 crates. No character availability claim yet.

## 1.0 quality loop — review save races corrected

The single independent branch review reproduced two Important races. Discard
could restore old content during a pending save, then attach the next revision
to it; all profile/macro discard controls now wait for pending operations, and
confirmed clean restores adopt the actual saved body. A profile switch requested
during an ordinary save now uses its confirmation instead of prompting for a
second write. Seven focused review-pass tests, full suite (256), headless suite
(195), native macro (56 commands) and profile-switch (69 commands) checks pass.
The earlier 40-command recovery/clipboard flow also passed this branch. Two
malformed-response/snapshot defensive minors are tracked for the next quality
iteration. Physical and full compatibility acceptance remain in the readiness
ledger; this is not a 1.0 completion claim.

## 1.0 quality loop — native save acceptance

The published 0.7.0 app reproduced two unwanted macro writes from two clean
Ctrl+S presses. The corrected build issues zero. A 55-command native sequence
passes for held acknowledgements/newer edits, failed save/retry, modal guards,
original macro preservation and both supported window sizes. Four SaveMacro
attempts include one deliberate failure; no input playback/apply/capture occurs.
Existing 55-command profile-switch and 40-command recovery/clipboard sequences
also pass. 249 full-feature/194 headless tests, strict Clippy/fmt, optimized build,
Python syntax, Actionlint and OCR locator tests pass. See the focused
[acceptance record](research/2026-12-08-save-integrity-acceptance.md).

## 1.0 quality loop — macro save integrity

Macro Save and Ctrl+S now share the dirty/pending/modal guard. Clean shortcuts
perform no writes. Four acknowledgement regressions reproduced erased drafts,
incorrect revision advancement and old responses replacing newer saved editors;
they pass with exact content/next-revision confirmation. Ten focused macro tests
also cover successful saves, in-flight edits, invalid drafts, transport/conflict
failures, repeated shortcuts and modal guards. The full Rust suite passes.
The user additionally requested character voices; that explicit extension will
use the existing live microphone chain after this save-integrity iteration.

## 1.0 quality loop — profile save integrity

Profile save acknowledgements now require the exact persisted body and next
revision, with only the store's schema normalization allowed. Four new editor
regressions reproduced content loss, false dirty clearing and revision rewind;
a desktop regression also reproduced misleading saved/apply/restart indicators.
All five pass after the correction, alongside the full Rust suite. An older
save fixture now models the actual next-revision database response. Copy saves
share the same confirmation contract; failed profile switching stays open.
The ongoing [1.0 readiness gates](1.0-readiness.md) keep remaining compatibility
and physical acceptance work visible. This iteration adds no product features.

## Recovery loop — cycle 3 of 3 (0.7.0)

Added reviewed, locally copied diagnostic reports with allowlisted metadata,
64-device bounds and explicit stale-snapshot status. Six report/UI tests pass,
including hostile names/paths/error strings and frozen preview behavior. A
40-command synthetic native sequence verifies draft JSON through the actual
clipboard, failed/successful edited-copy saves, support-report clipboard contents,
both window sizes and zero activation/apply/capture requests.

Native clipboard QA exposed disabled eframe OS clipboard support; it is now
explicitly enabled, with 395 resolved-crate license notices regenerated. X11
clipboard reads prove actual copy behavior. Error notices were moved above the
bottom dock after native QA showed them covering header retry controls. All QA
uses a private runtime directory and isolated Xvfb clipboard. Pre-1.0 schema/IPC
changes remain available; this loop needs no storage migration.

## Recovery loop — cycle 2 of 3

Added Save edited copy with fresh identity and acknowledgement/content checking.
It preserves saved originals, active/persistent selection, newer in-flight edits
and all failure paths. Ordinary saving waits while a copy is pending. Seven
focused desktop tests cover success/failure/races/missing confirmation and
competing saves. A real SQLite optimistic-conflict test proves edited work can
be saved as a new copy while the newer original remains intact. The earlier
retry fixture now accurately labels its transient failure.

## Recovery loop — cycle 1 of 3

Added local Export draft copy for unsaved profile settings, with a fresh importable
identity, revision 0 and no persistent override. Saved exports remain distinct.
Six focused helper/desktop regressions pass: import beside original, settings
preservation, Unicode name bounds, validation/size failures, stopped-worker export
and delayed saved-export protection. Docs update with this cycle. Pre-1.0 schema
and IPC changes are allowed; no migration machinery is being added for this work.

## 0.6.1 — safer profile editing

Implemented native Save and switch / Discard and switch / Keep editing for
unsaved profile transitions. Exact save acknowledgement, validation/failure,
revision-conflict and in-flight edit handling preserve drafts. Editing selection
remains separate from activation and hardware Apply. Ten regression tests and a
55-command native GUI sequence cover save/retry/discard, safe focus, dismissal,
shortcuts and both supported window sizes. See the [acceptance record](research/2026-12-08-profile-switching-acceptance.md).

CI also exposed existing cross-fixture fork/descriptor races in service tests.
A deterministic fork experiment reproduced both inherited-lock and listener
conditions. Test-only service fixture serialization retains all security and
restart assertions; production guards remain unchanged. Native CI now waits for
the actual window with a 15-second deadline and retains failure diagnostics.

Documentation maintenance is now required in AGENTS.md and CONTRIBUTING.md.
README, feature ledger, desktop design, QA instructions and screenshots are
updated together. Published release notes remain version-specific. IPC5/profile
schema4 and hardware/DSP compatibility boundaries are unchanged.

## 0.6 — automated Linux releases

GitHub Actions now builds and validates Debian, RPM, AppImage and portable
source/binary archives on Ubuntu 22.04, plus a checksum-pinned AUR recipe. Public
0.6.0 artifacts, authored notes and checksums were verified after publication.
Clean install/GUI/removal checks pass on Ubuntu 22.04/24.04, Fedora and Arch.
AUR registry publication requires account/key/known-hosts setup; its recipe is
available independently. See the [release guide](releases/README.md).

## 0.6 — supplied design handoff

Implemented the native desktop redesign, catalogue/search and full saved-assignment editor. Added frozen reading timestamps, explicit microphone restart ordering and reviewed draft/dock/modal regressions. See the [acceptance record](research/2026-12-08-design-handoff-acceptance.md). Device/DSP compatibility boundaries remain unchanged from 0.5.

# Rust application progress

Plan: docs/superpowers/plans/2026-12-07-rust-application.md
Spec: docs/superpowers/specs/2026-12-07-linux-ghub-design.md

- Direction: proceed with full Linux application using Rust throughout after the user reiterated the build request ("so?"). No additional design questionnaire.
- Workspace: new repository, feature branch feat/linux-ghub, no pre-existing product code or uncommitted user changes. Implement in the current checkout; main is preserved.
- Discovery: core release2026.8.1032159/build894860 acquired, SHA verified, 511 regular files extracted. REA desktop boundary analysis retained under .analysis/evidence/desktop-boundaries.json. UI analysis ongoing. Full feature/device parity remains open.
- Pre-flight: Task2 consumes validated Task1 types; Task3 consumes Store/Request domain; Task4 consumes MacroDefinition; Task5 consumes Task3 IPC; Task6 consumes binary CLI. Interfaces agree. Library-specific details are builder choices and will be validated against installed sources.
- Ruling: separate subsystem plans are allowed because the full app has empirical unknowns; this plan creates working shared infrastructure and desktop paths, and its completion is not full-app completion.
- Ruling: native egui/eframe selected for custom device visualization and Rust-owned rendering. GUI work stays off the service thread. Linux distribution/compositor acceptance remains evidence-specific.

Task 1: complete — cargo test --no-default-features: 18 domain tests pass. RED: 16 behavior tests failed against validation stubs, then GREEN after implementation.
Task 2: complete — cargo test --no-default-features: 26 tests pass. Eight SQLite lifecycle/conflict/import tests failed against stubs, then passed against real transactions.
Task 3: implemented — discovery/private service/audio and source-backed PRO X2 read/write adapters; device setter hardware acceptance remains pending.
Task 4: implemented primitives — manual cancellable uinput macro playback and offline EQ/gate/compressor; physical recording/triggers/live DSP routing remain open.
Task 5: implemented — native Rust UI, empty-first-launch profile flow, device/macros/settings views and background IPC; actual screenshots inspected.
Task 6: packaging/review implemented — release build, isolated user install/uninstall, desktop/service definitions and fresh review accepted; full-parity continuation remains open.

Task 3: Ruling: tempfile directories use default permissions in tempfile3.27; service tests now create explicit mode0700 state. Keep service ownership/privacy checks strict rather than weakening them to satisfy invalid fixtures.

## Source and hardware progress

- REA desktop boundary analysis succeeded; full UI analysis hit heap limits and an inert AST projection recovered UI feature facts. Capsules decoded with plaintext hash checks;150 normalized models in the original factual catalogue,12 encrypted files unresolved.
- Actual Rust read-only probes: PRO X2 battery74%, sidetone100%, sleep14minutes and5EQ bands80/240/750/2200/6600Hz with gains7/4/0/3/6 and rawQ2. No headset settings were changed.
- Native StreamCam controls:17 read successfully through V4L2; actual native controls UI inspected. No video capture/camera writes.
- Native GUI first-launch Create Desktop profile, save/reload and headset live-read paths inspected on isolated Xvfb; no seeded database and no browser frontend.
- User confirms no Windows reference environment is available. Windows-dependent behavior equivalence stays unverified; source and Linux work continues.
- Fresh review found HID late replies after timeouts, lost macro completion/errors, uinput startup/teardown race, response aggregate capacity, stale macro overwrites, profile deletion draft loss and active-profile macro cancellation. Fixes implemented with focused regression tests; persistent uinput retains only successfully cleaned-up handles.
- Release `cargo build --release --locked --all-features` succeeded. Temporary installation including spaces passed desktop-file-validate, installed CLI invocation and uninstall. User data/system configuration untouched.
- Exact remaining full-app scope: docs/parity.md and docs/superpowers/plans/2026-12-07-full-parity-next.md. This increment does not complete the user's full-app objective.

- Final suite before packaging checkpoint:76 tests passing (including actual socket snapshots above1MiB), strict all-target/all-feature clippy clean. Review follow-up additionally fixed cancellation during first-use virtual-device initialization so an unready handle is never reused.
- Native EQ UI read, loaded live descriptors, copied live sidetone/sleep into draft, saved revision2 and verified persisted five gains through release CLI. No Apply action invoked.
- Optional systemd unit passed offline `systemd-analyze --user verify` using a disposable mode0700 runtime directory (the tool environment has no user runtime by default). No unit was started/enabled.

- Fresh reviewer accepts this increment after all Important findings resolved. Minor export/import formatting limit fixed with a large-profile round-trip regression (RED then GREEN). Full-app parity remains incomplete.

- Final accepted scope has77 passing tests; compact profile exports round-trip within the import limit. License bundle preserves cached dependency notices plus pinned upstream workspace licenses and bundled font licenses. Release archive contains the executable and corresponding project source, excluding all ignored vendor/research artifacts.

## Continued implementation after the full-app scope correction

- User asked REA to compare behavior and explicitly highlighted the missing microphone/spatial-audio path. Current release0.1.0 GUI was launched on the real Wayland desktop (PID561360; service561366) with runtime/session environment resolved. That running window has not been restarted or changed by subsequent builds.
- Focused vendor profile REA completed without full-bundle heap exhaustion: ev_d288157c152c3b37e42d10831d4271f1595457b0facdc64ca24d6fdef807b8a0,55 verified original-source fragments. Global override derives from activeProfile+autoSwitching=false; normal activation requests switching=true, pinned selector retargets while retaining false, release does not explicitly replace active ID. Rust global override and duplication implemented; store/editor regression tests passed after RED.
- Audio investigation mapped PROX2 to exact BlueVoice2 DLL, recovered53 audio/23 microphone top-level protobuf messages and partial native416B parameters. Reports/provenance remain ignored research inputs under .analysis/headset-protocol/dsp/.
- Isolated Wine reference experiment passed default getters for ClearVoice2/HP/limiter with guards and two fill patterns, no audio or device access; no vendor PCM processing yet. Raw stdout SHAce7e537a7e694604473df242c3e62ca33b675dee0d75e0083c6b07ff9bd65879. Wine is a proven getter reference path, so no WindowsVM is required for every comparison.
- Live independent Rust microphone path now exists: PipeWire pw-cat rawPCM->Rust EQ/gate/compressor->privateFIFO->new virtual microphone, explicit Start/Stop, no default-route change. Synthetic end-to-end route passed96000bytes and22528+frames; virtual source/FIFO removed. Source target monitor mapping and PipeWire module ownership JSON differences were found by actual failures and fixed. Physical microphone was not captured during QA.
- Fresh review found deletion of a non-active processing profile could leave capture running, and cleanup errors could lose recovery ownership. Origin ID tracking, retained FIFO cleanup markers/retries and source/path ownership fixes added; fake cleanup failure tests and actual synthetic IPC delete-profile test pass. PR_SET_PDEATHSIG and startup orphan cleanup added; actual SIGKILL/restart acceptance passed.
- Native microphone control UI added and isolated render QA in progress. Existing full-app parity and vendor algorithm/spatial equivalence remain open. No vendor binary is part of the product.

- Release0.2.0 completed90 automated tests,3 explicit synthetic PipeWire integration tests, strict clippy and optimized build. Native controls were visually inspected in .analysis/desktop-live-microphone-controls.png without pressing Start on a physical input. The shipping CLI passed duplicate/pin/release/shutdown in isolated state. IPCv2 rejects older writers and preserves version1 explicit shutdown for upgrades.
- Review fixes: processing origin profile ID tracked; delete-profile test captures synthetic source while another profile active then verifies Stop. Cleanup inventory/unload failures preserve ownership marker and retry; fake-failure tests prove marker survives and unrelated exports are untouched. SIGKILL test proves capture dies with daemon and restart removes orphan module/FIFO.

## Windows reference and native PCM comparison

- Windows 11 reference installation recovered onto a fresh80GiB virtual disk after the overlapping-session incident. Failed original disk and post-incident recovery copy retained. A `Windows-reference-clean` snapshot was created before installing reference tools. This supersedes the earlier lack of a Windows environment.
- Guest Additions7.2.22/r175245 installed from Oracle's checksum-verified ISO. After a normal Windows restart, base driver, system service, desktop integration and graphics facilities are active. A1600x900 mode change and restoration to1920x1440 succeeded; automatic guest resizing is enabled.
- G HUB2026.8 installed after adding Microsoft's signed x64 Visual C++ runtime14.52.37029. Its installed `app.asar` SHA-256 is `b0fba6acecfb5206cb8951006a1d01b1b1855bc10be7471e76c6e7b39d50157d`, exactly matching the extracted artifact used for REA. No physical headset/camera USB passthrough occurred.
- Guarded isolated native ClearVoice2 processing succeeded for silence, impulse and1kHz tone. A new baseline reproduced every original output byte; disabling the master chain reproduced every input byte. Separate HP/gate/limiter toggles preserved buffer guards and finite output. Measured impulse peaks1280/1280/1024/1152frames corroborate the recovered block delays. This is measured native behavior, not Rust DSP equivalence. See `docs/research/2026-12-07-native-dsp-reference.md`.


## Native high-pass increment (0.3.0)

- Windows11 reference G HUB2026.8 recognized the explicitly authorized PRO X2 receiver. Acoustics, microphone and Signal Cleanup pages were inspected. Blue VO!CE was restored to its initial disabled state; no mic-test recording, onboard-DAC update or firmware action was invoked. Receiver returned to Linux and temporary named USB ACLs revoked. The VM remains running with Guest Additions7.2.22, resizing support and a powered-off disk checkpoint.
- Rust first-order high-pass retains recovered float32 coefficient/DF2T ordering and per-channel state, with tiny-state clearing every256 chronological frames across arbitrary reads. All24,576 captured enabled/disabled sample words match exactly, including optimized builds. Native comparison is bounded to fresh48kHz/stereo/60Hz synthetic PCM; other supported cutoffs/channels/rates use source-based math tests.
- Saved enabled/cutoff fields flow through VoiceStream before EQ/dynamics, profile validation, duplicate/import and actual socket/database reopen. Old profiles default disabled60Hz; disable retains cutoff. IPC3 rejects v2 writers; v1 explicit shutdown remains available for upgrades.
- Native checkbox and20–400Hz cutoff were inspected on the optimized0.3.0 application in isolated Xvfb state. Saving135Hz and disabling retained the value through the real service. No physical input was started; synthetic PipeWire route tests exercise the enabled stage and lifecycle cleanup.
- Validation:106 automated tests;3 opt-in synthetic PipeWire tests;9 optimized native-golden/edge tests; cargo fmt, strict clippy and optimized build passed. Full Blue VO!CE, spatial playback and the remaining capabilities in parity.md remain open.

- Fresh review found two Important persistence regressions: older binaries could reopen schema1 data and erase new fields, and default serialization expanded a near-limit legacy backup beyond the import cap. Both have RED→GREEN regression tests. Database version2/profile schema2 now block downgrade writers; old schema1 profiles migrate without changing identity/revision. Exact disabled60Hz defaults are omitted from serialization, preserving the1048548-byte legacy profile's duplicate/export/restore behavior. Actual packaged0.2.0 refused the new database and exported schema before writing. No Critical or Minor findings remain from that review.
- At the user's request the optimized0.3.0 application was opened on the actual desktop, with saved profiles copied through SQLite backup into a new private preview state directory. Its mapped native window was verified; existing0.2.0 GUI/service and original state were preserved.


## Logilux0.4.0: independent identity, reference-driven UI and full voice-stage coverage

- User selected Logilux; app/executable/crate, desktop/service/icon, state directory and contributor docs renamed. Public repository created as jonasthim/logilux; first reviewed source push is pending this increment's final review.
- Replaced generic wide sidebar/cards with black/charcoal/cyan device views, narrow named icon navigation, original product illustrations, bundled OFL Fira Sans, a real profile selector and dedicated microphone page. Save/Discard stay pinned; hardware Apply is absent on microphone effects. A global Stop mic control remains visible while capture is active. Original windows and saved data were preserved when opening the new native preview.
- Recovered12 exact device-specific PRO X2 presets with schema-checked numerical data and hashes. All8 voice groups process actual PCM in Rust with48 meaningful controls. HP and default limiter have native comparisons; EQ, spectral NR, gate/compression and band reducers remain independent algorithms. Pipeline parity is not asserted from matching preset values.
- Limiter native help/disabled/enabled stages passed guarded48k/stereo/256frame captures. Rust block core matches24,576 captured words exactly, including optimized builds; linked peak reduction and128frame native delay observed. Arbitrary-read mono transport adds32frames; combinedNR/limiter buffering is672samples/14ms. Fresh and fixed default settings delimit the captured equality claim.
- Profile/database schema3 and IPC4 protect new settings from old writers; missing optional blue_voice remains omitted, preserving near-limit legacy backup behavior. Complete settings survive socket save/duplicate/export/import/database reopen. Global bypass remains byte-preserving.
- Tests before final review:141 automated,3 explicit synthetic PipeWire routes,23 optimized full-pipeline behaviors and9 optimized limiter tests; strict lint/fmt passed. Native UI inspected at1180x780 and940x640 without physical recording or hardware Apply. Remaining full-app capabilities stay in parity.md.

- Final review fixes: bounded/truncated profile selector preserves Stop with80-character names; unique advanced-section IDs; mute/unmute preserves the learned noise profile; stop no longer starts/migrates absent services; prototype microphone names remain excluded from capture and recover by exact FIFO path; LIGHTSYNC tint/reset/charging conveniences restored. Eight new regressions were observed failing before the fixes;149 automated tests and optimizedDSP checks pass after them. No findings remain deferred.
- Native GUI acceptance additionally processed53,248 synthetic-source frames, then stopped via the header at940x640 withW×80. Export removal and unchanged default input verified; owned null/remap modules unloaded. No physical input was recorded.

## Microphone continuity quality cycle started

The synthetic restart audit reproduced a changed output identity and lost consumer
connection on Stop/Start. The next cycle keeps the export in place during explicit
Restart, validating the replacement first; ordinary Stop retains immediate cleanup.
The focused spec/plan record validation and failure boundaries before implementation.

## Microphone worker continuity verified

The new worker restart API keeps one actual synthetic recording client connected
through Off→Giant and an input replacement, with unchanged exported source name
and index. Measured PCM changes to the expected frequencies. Missing/invalid
replacements preserve the stream; acknowledged/dropped acknowledgement tests
verify child retirement/rollback. Stop and all four optimized synthetic lifecycle
checks pass, with default source unchanged. Full277/headless210/strictClippy/fmt
pass. The service/UI still use the published Stop→Start path until Task2 is wired.
See the [focused acceptance](research/2026-12-08-microphone-continuity-acceptance.md).

Character voices shipped in [0.8.0](https://github.com/jonasthim/logilux/releases/tag/v0.8.0):
all nine downloaded assets match authored notes, source SHA, manifest and GitHub
digests; the downloaded AppImage also passed the full49-command character flow.

## Explicit service/UI restart and startup rejection verified

Restart uses one current-wire7 operation and preserves the exported input.
Actual private-service tests verify profile ownership, old capture reaping and
invalid input/profile/device rejection. A launched-but-silent replacement
reproduced a false success; a non-consuming full-frame readiness check now rejects
it while the old capture continues. Global Stop, failure retry and unexpected
responses are covered. Native49 character and26 retry/pending-Stop flows pass,
plus69 profile/40 recovery/56 macro and221-command/80-image full matrix. Final
whole-branch review and0.8.1 release acceptance remain.

## Integrated0.8.1 candidate

Full277/headless210, optimized28/headlessoptimized10, strictClippy/fmt,5 actual
synthetic lifecycle checks and2 packaging contracts pass. The0.8.1 native build
passes49 character/26 retry and221-command/80-image full matrix. README/design
images are refreshed under v0.8.1; published0.8.0 notes/images stay unchanged.
Authored0.8.1 notes describe connection continuity, startup rejection and current
IPC7/schema5. One fresh review, final CI and published package acceptance follow.


### 0.13.1 package-CI documentation filter

Actual rebuilt-image runtime checks pass on Ubuntu 22.04 and 24.04 in run
48566759228. Fedora's source-file assertion exposes its minimal image's
`tsflags=nodocs` installation setting. Clear that container setting when installing
the product, retaining all source/license assertions and the normal package
payload. Corrected final CI/download gates remain open; see the
[acceptance record](research/2026-12-10-appimage-extraction-acceptance.md).

Arch's minimal image also excludes documentation with `NoExtract`. The next
package run (48569247719) passes the corrected Fedora check and reaches that
Arch exclusion. A package-scoped container inclusion preserves Logilux's
source/notices without changing the shipped recipe or a user's configuration.
The installed-source assertions remain required.

## 0.13.1 delivered: AppImage extraction and camera footer

PR26/27 merge the separately reviewed runtime and footer corrections. Stable
workflow 48589839209 passes build, four-distribution install/GUI/removal and
publication; all nine actual assets verify against API/manifest/frozen source.
The downloaded AppImage passes four camera core/footer flows / 82 commands on
private X11/Wayland, plus extraction writer overlap, cold/warm launches, held
helpers and 11 launcher fixtures. Source/notices, paired binaries, AUR checksum
and glibc/static JPEG checks pass. AUR registry upload skips as unconfigured.
See [release acceptance](research/2026-12-10-0.13.1-release-acceptance.md).

User reports confirm StreamCam live slider/Discard behavior and PRO X2 sidetone/
sleep readback success, while onboard EQ mismatch and software audio startup
failures remain. Generated auxiliary layouts reproduce capture rejection and
playback timeout; the physical headset map is not established. Automatic output
association is planned next. No 1.0 or full vendor-parity claim is made.

## Headset audio routing correction in progress

Private generated auxiliary endpoints reproduce the reported capture-layout
rejection and playback timeout. Shared typed layouts now retain physical labels
through inventory, native formats and graph proofs. Six semantic regressions are
observed failing first; nine private native helper cases pass after correction,
including measured auxiliary capture/stereo output and replacement cleanup.
Full698/headless523 tests, strict Clippy/fmt and all29 private audio lifecycle
cases pass. Automatic headset-output association remains in progress; the
physical headset channel map is unconfirmed. See [acceptance](research/2026-12-10-headset-audio-routing-acceptance.md).

## Automatic headset output and two-stack acceptance

The service maps fresh ALSA card metadata to the same canonical USB parent as the
selected HID interface, preserving unique identities for same-model devices. A
unique compatible output is automatic; multiple choices are limited to that
device, and incompatible profiles retain their reason. Service prevalidation and
a pinned Start target prevent another name lookup from replacing the selection.
The old blanket hardware-Apply microphone/spatial message is removed without
changing hardware readback or software Start/Restart/Stop.

Source checks pass 708 full/529 headless with 41 explicit ignored entry points,
strict Clippy/fmt and GUI build. Six native flows/252 commands pass on X11/Wayland
with no fixture errors, physical writes or retained private state. The identical
Ubuntu 22-built pair/test binaries pass 32 functional audio cases each on private
PipeWire 0.3.48/WirePlumber 0.4.8 and PipeWire 1.6.2/WirePlumber 0.5.13 servers.
Receipts confirm equal input hashes, zero hardware devices and unchanged defaults.
The release workflow now keeps this two-stack gate. Final review, hosted package
checks, delivery and physical headset acceptance remain open.

## 0.14.0 package verification

Rust CI passed at 9e30ec3. The baseline package test passed all 34 cases. During
the voice suite on the newer stack the private Pulse service became unreachable.
A local run also observed that service exit. Earlier successful runs on both
stacks remain recorded in the acceptance note. The cause is still open.
[Hosted package check](https://github.com/jonasthim/logilux/actions/runs/48614633188).

The private harness now records server exit status even if reading the final
default devices fails. Isolated checks exercised a passing child, a child
exiting with status 17, and a timed-out child. Five Python checks passed,
including simulated loss of the default-device query.

## Private microphone acceptance fixes

The hosted receipt identified pipewire-pulse as the service that exited. In the
legacy microphone test, the fixture retained module IDs after successful app
cleanup. It now releases ownership and checks the remaining exports disappear
one at a time. The corrected cleanup passed locally on both stacks. A separate
baseline Giant voice failure led to measuring the same half-second interval
relative to the captured tone's onset. The frequency and amplitude requirements
remain intact. Release and physical headset verification remain open.
[Audio test evidence](research/2026-12-10-headset-audio-routing-acceptance.md).

## Capture and resize acceptance

The private capture fixture now uses a native PipeWire source for device
replacement. The legacy recovery case still uses its original Pulse module.
The stock Arch comparison and the Ubuntu module comparison are recorded in
[audio acceptance](research/2026-12-10-headset-audio-routing-acceptance.md).

The X11 resize fixture previously accepted a titled window before Openbox
mapped it. It now selects the visible Logilux client from the managed list.
All seven pointer and window-state checks passed on each of private X11 and
Wayland, including minimum size, maximizing, restoring and closing.

The 1.6.2 server remained reachable in the isolated legacy recovery check after
Logilux retained an active old export. The same check removed a stale FIFO.
The UI reports the session logout needed only when a live legacy export remains.
Ten legacy ownership and recovery unit tests passed. Release CI now includes
stock Arch alongside both Ubuntu stacks, using identical app/helper/test hashes.

The same corrected binaries passed all 34 private audio tests on each of the
three stock stacks. The headless suite also found `ETXTBSY` in the camera
upgrade fixture. The test now copies the original executable in its own process
so parallel fixture children cannot inherit a writable descriptor for it. It
still replaces the installed path with a different regular file and requires
the selected executable to handle the request.

The corrected camera fixture passed all 13 active preview cases. Final local
Rust verification passed 713 full and 533 headless tests, with 43 opt-in cases
in each run. Strict Clippy, formatting and the GUI build passed.

The packaging gate now copies the optimized app and helper into the integration
test paths before the Ubuntu 22.04, Ubuntu 26.04 and Arch runs. Copies are checked
against the exact package inputs. A local optimized Ubuntu 26.04 run missed one
stereo level after EQ reset. The recorded follow-up runs recovered the expected
level with the same binaries and thresholds.
[Audio acceptance](research/2026-12-10-headset-audio-routing-acceptance.md).

## 2026-12-11 PRO X 2 receiver diagnostics

The receiver returned the previously documented bridge rejection while the
headset was offline. The revised transaction uses one direct receiver status
query to confirm disconnection or preserve the original error. The exact
wire fixtures cover both outcomes and verify session invalidation. The
application read all five bands when the headset came online. Both selectors
returned identical band values with different reply prefixes.
[Transaction evidence](research/2026-12-11-pro-x2-eq-transactions.md).

The vendor route registration ties the ordinary EQ request to a getter with
selector 0x80 and a setter with selector 0x00. Logilux uses that read selector
for the initial snapshot and write verification. The physical headset
returned all five bands through the updated app. A user-approved 1 dB change at 80 Hz read back exactly on
the headset. A fresh client restored and read back the original five bands.
The earlier Flat preset case remains open.

Logilux 0.14.0 was published on 11 December. All nine public downloads match
the checksums and tagged source. The downloaded app and audio helper passed
34 synthetic audio cases on each of three Linux stacks. Ten native desktop
flows passed 340 commands across X11 and Wayland.
[Published acceptance](research/2026-12-11-0.14.0-release-acceptance.md).

An intermediate 0.14.1 PR run reached the camera recovery assertions after
five manual reads. The sixth click overlapped automatic read activity and
sent no manual request. The fixture now waits for each of the six read
requests and retries only while its request is absent. Both private native
backends passed all 41 commands, including automatic reconnect recovery and
the original six-manual-read assertion.
[Earlier CI result](https://github.com/jonasthim/logilux/actions/runs/48728264322).

## Virtual microphone scheduling reserve

A failed 0.14.1 release run exposed short interruptions in sustained
generated audio on PipeWire 0.3.48. Capturing the raw signal and tracing
the source queue reproduced the failure. The candidate keeps a small
reserve for active recordings, holds input while recovering and still
drains end-of-input. The amplitude acceptance window remains in place
and now also checks for continuous PCM.
[Focused comparison](research/2026-12-11-native-microphone-quantum.md).

## Playback export PCM format proof

The stereo playback worker used to trust the export's ownership and identity
without reading back its input channel map or sample format. The failing
same-identity reversed-channel fixture now passes. Playback verifies the
ordered map, 48 kHz rate, two channels and float32 format at startup and
during route monitoring. Modules are still removed using exact ownership
fingerprints. Private PipeWire 0.3.48, 1.6.2 and 1.6.12 all report the same
stereo PCM description. This is the format check for the existing route.

## PRO X 2 spatial render reference

REA and controlled Wine runs identified and exercised the installed PRO X 2
renderer on 48 kHz stereo, six-channel, and eight-channel synthetic input.
Two matching 32-case state measurements and a 71-case streaming matrix
captured explicit bypass and processing differences. Private Linux export
tests and a standalone Rust binaural prototype establish the transport and
directional rendering boundaries for integration.
[Reference and remaining checks](research/2026-12-11-pro-x2-spatial-reference.md).

## 0.14.1 publication

The stable release shipped the PRO X 2 receiver and live EQ corrections
on 11 December. The second stable build passed all hosted gates. All nine
public assets, the exact source archive, runtime and normal FUSE mount
passed independent checks. The release-page link now points to the tagged
EQ transaction report.
[Download and hardware evidence](research/2026-12-11-0.14.1-release-acceptance.md).

The downloaded binaries also passed the 34-case private audio suite on
all three PipeWire versions. The release image passed twelve additional
native flows with 422 commands across X11 and Weston Wayland. Both camera
recovery flows completed all six manual reads.

The spatial implementation branch extends the playback export with typed stereo,
5.1 and 7.1 input layouts. Its private owner marker retains enough information
to reconstruct the expected module arguments after a crash. Existing stereo
markers retain the same name and behavior. Conflicting markers for one FIFO
stop recovery before any module is unloaded. The normal playback entry still
uses stereo while the spatial signal path and application controls are in work.


The headset now exposes saved 5.1 and 7.1 playback formats. Both render
in Rust through the existing equalizer and the proven stereo output
route. The first private service test used real multichannel PCM and an
owned stereo recorder on three PipeWire versions. It also checked that
changing the saved layout requires Stop and Start, and that stopping
removes the export.
[Surround playback verification](research/2026-12-11-spatial-playback-integration.md).


The active-work upgrade screen now shows the older version and the
specific reservation, with a single notice on the page. X11 and Weston
Wayland each completed the seven-command synthetic microphone handoff.
They verified one explicit Shutdown and zero profile or hardware writes.
The application test confirms that unsaved profile edits survive the handoff.
Hosted CI exposed a competing device access prompt on machines without
installed rules. The upgrade view now defers that prompt until the handoff
finishes. On private X11 and Weston Wayland with the packaged policy hidden,
the seven-command upgrade and eleven-command device access workflows passed.
The setup prompt returned after the service connected.

Release review found that 0.14.x shared schema 5 with the candidate and could
silently drop a saved surround format during a downgrade. The database and
profile exports now use schema 6. Existing rows are read through the current
decoder, with Stereo as the default. The release notes record the backup and
downgrade boundary.
The downloaded 0.14.1 executable rejected both a schema 6 database and its
7.1 profile export in private state. The candidate preserved the existing
schema 5 profile and the older executable left the schema 6 database byte
for byte intact.

Published 0.14.2 passed all nine public downloads, 34 audio cases on each of
three Linux stacks and 14 native desktop flows. The checks include normal
AppImage mounts and extraction mode. [Release acceptance](research/2026-12-11-0.14.2-release-acceptance.md).

Published 0.15.0 passed all nine public downloads, 35 audio cases on each of
three Linux stacks and 16 native desktop flows. The downloaded tests cover
surround format selection and service handoff as well as camera and input
recovery. [Release acceptance](research/2026-12-11-0.15.0-release-acceptance.md).

The playback recovery fixture now derives the duplicate stereo marker
from its FIFO path. This preserves the route ID when it starts with the
same digits as the surround suffix.

Catalogue previously capped its results at 500 pixels. The viewport check
reproduced the missing lower rows in a 1280×960 window. The revised layout
shows those rows and keeps model details reachable at 940×640. X11 and
Wayland checks scrolled from the lower area to the 150th model, found the
BRIO by USB ID, and returned to the top after clearing search.

The private X11 daemon now selects a profile by a local foreground process's
exact executable. The integration test distinguishes programs with the same
basename, ignores a client-reported PID, and verifies fallback for duplicate
links, application exit and display loss. It also checks the persistent
override. The editor test keeps an unsaved draft attached to its own profile
while the active profile changes.

The same selection path supports KDE Plasma 6 Wayland through KWin's
session scripting interface. A private KWin test covers native window focus,
fallback, the persistent override, sender validation, compositor restart and
script cleanup. [Application profile verification](research/2026-12-11-application-profiles.md).
The combined candidate passed 724 full and 544 headless Rust tests, strict
Clippy and formatting. The private desktop proofs cover both native focus
sources and the synthetic Profiles screen.

Steam links allow separate profiles for games that share the same executable.
The private X11 daemon selected two different profiles from two windows of
one executable and retained its executable fallback. The private KWin
fixture selected a Steam-linked native Wayland window and restored native
matching when it closed. The picker passed on both desktops with local
game fixtures and an exact saved ID. The service now starts foreground
monitoring at launch for saved links. Private X11 and KWin tests restarted
the daemon and observed that monitoring resumed before the first client
request. [Steam link verification](research/2026-12-11-steam-profile-links.md).

The 0.16.0 release-package PR run reached the deliberately full Unix listener
fixture and exceeded its 200 ms wall-clock assertion under hosted load. The
fixture now keeps the queue full until the client returns an explicit deadline
error, with a separate three-second watchdog for a stuck connect. The client
still receives the same 60 ms deadline. This changes test scheduling tolerance
only.

One 0.16.0 hosted X11 resize run stayed connected to its fixture service but
could not find the managed window in the EWMH client list. The resize fixture
now also observes reparented windows in the private Openbox tree and identifies
the spawned process by its window PID or title. It still requires a mapped
managed window and drives every resize with native pointer events. A startup
failure now shows the backend and observed client properties.
The fixed fixture completed seven pointer checks locally on both Openbox and
Weston. A second Openbox run suppressed the EWMH client-list property and
completed all seven checks using the reparented window.

HID++ profile application checks the discovered connection before and after
opening the endpoint. Its commands, readback and subsequent registry refresh
share a six-second budget. The transport stops accepting replies at the
deadline. Linked profiles can now opt into automatic HID++ settings. The
service applies DPI, polling rate and lighting differences and restores
saved fallback values on exit. Private focus and recording-backend
fixtures verify scheduling, restoration and reconnect invalidation.
[Apply evidence](research/2026-12-11-hidpp-profile-apply.md).

Linked profiles can follow the saved playback EQ on an active route.
The worker changes the curve in place and preserves the virtual sink.
Generated PCM verified the curve change and baseline restoration.
[Playback profile evidence](research/2026-12-11-profile-playback-eq.md).

An opted-in linked profile can switch the running microphone's saved
processing on the same device. The worker keeps the capture and virtual
source alive and crossfades at aligned PCM boundaries. A private audio
fixture measured the changed EQ and restoration while checking the
input, virtual source and both native helper processes.
[Microphone profile evidence](research/2026-12-11-profile-microphone.md).

The playback recovery fixture derives its duplicate stereo marker from the
FIFO path, preserving route IDs that start with the surround suffix digits.
The corrected fixture passed 512 consecutive runs.

The 0.17.0 candidate reads installed HID++ device firmware and displays
the PRO X 2 USB receiver and headset separately. A physical USB receiver
reported its bootloader as 0.02 while the headset was powered off. An
independent read-only transaction returned the same entity. Firmware
installation and pairing remain open. See [firmware evidence](research/2026-12-11-firmware-inventory.md).

Saved-camera Apply joins live camera adjustments in the bounded control
helper. The dedicated process keeps one validated device open through
mode-first writes, immediate verification and final readback. Fixtures
exercise a replacement connection, a later control changing an earlier
value and an Apply reply that belongs to a different device.
[Camera Apply acceptance](research/2026-12-11-camera-apply.md).

Foreground camera profiles now use the same owned helper as Image edits.
The service applies an opted-in linked preset after focus settles and releases
it before a live editor can change controls. Private tests cover the original
baseline, preserving a new manual baseline, rejected restoration onto a
replacement connection and operating without a video capture session.
[Camera profile verification](research/2026-12-11-foreground-camera.md).

Published 0.15.1 passed all nine downloads, 35 audio cases per private
PipeWire stack and 19 native desktop flows. The downloaded Catalogue cases
include the final result and window size changes.
[Download verification](research/2026-12-11-0.15.1-release-acceptance.md).

The combined 0.17 candidate carries forward the 0.16 Unix deadline and native
resize test fixes. The distribution audio matrix includes the linked
microphone and playback tests in addition to the 35 existing functional cases.
Each stack identifies and evaluates the same compiled test and package
executables.

Linked camera profiles now pick up USB cameras that attach after the app
has gained focus. A same-port reconnect uses a new baseline and preserves
the manual editor reservation. The synthetic service fixture verifies
attachment, replacement between inventory observations and restoration on
exit with the new baseline.

The Device page now applies and verifies pedal modes through the same
wheel worker as steering range. The service rejects unsupported modes
before writing and rechecks the device and driver afterward. Generated
sysfs and both private desktops passed. Physical wheel acceptance
remains open. [Pedal mode evidence](research/2026-12-11-wheel-pedal-modes.md).

Steering range can now be saved in a profile, applied explicitly and
switched by an opted-in application profile. The driver validates the
game and desktop ranges before the service takes ownership. The generated
G920 test exercised manual Apply, focus changes and safe fallback handling.
The desktop workflow passed on private X11 and Weston Wayland.
[Wheel range profile evidence](research/2026-12-11-wheel-range-profiles.md).

The Macro editor captures timed shortcuts while focused and appends
the finished recording to the draft. Private X11 and Weston Wayland
fixtures verified cancellation, exact saved steps and normal clipboard
shortcuts outside recording. Device-selected capture and hardware
triggers remain open. [Recording evidence](research/2026-12-11-focused-macro-recording.md).

Private PipeWire tests verified in-place gain changes on capture and on an
application playback stream, preserving the original endpoints and device
list. Target-specific smart filters also rerouted new and existing clients
and returned them to their original links on stop. Logilux DSP integration
remains open. [In-place audio evidence](research/2026-12-11-in-place-audio.md).

The shared Logilux voice processor and playback equalizer now run as
LADSPA effects inside a private PipeWire graph. A generated microphone
signal measured the enabled Blue VO!CE limiter boost, and a generated
playback stream measured the saved EQ band. Removing each graph restored
the signal while retaining the original endpoints. [Processor evidence](research/2026-12-11-in-place-audio-processor.md).


## Cancel superseded pull request checks

The 0.23.0 review updates produced two full Rust runs for each commit, one
for the branch push and one for the pull request. Package previews also queued
behind superseded commits. Rust CI now runs for pull requests, pushes to
`main` and manual dispatch. For both workflows, each new pull request run
cancels the older run for that same PR. Tag builds and dispatched package
runs retain their publication behavior.

## Confirm manual reads in the desktop fixture

A hosted Wayland button-macro run rendered the recovery controls, but the
trigger read click never reached the private service. The fixture now
confirms each manual assignment read at the service before moving on, using
the existing bounded camera-read click handling. The scenario still requires
exactly three reporting reads and two restore attempts in their expected
order. Application behavior is unchanged.

## Focused capture for saved assignment fields

The Assignments editor can capture physical input and output keys and
modifier chords while its dialog has focus. Capture fills the current field.
A separate action adds the binding to the draft, and the ordinary profile
save persists it. The numeric editing path still covers Linux codes outside
the desktop's key mapping.

[Assignment key capture](research/2026-12-11-assignment-key-capture.md)

## Report when a live microphone is bypassed

The service reports the bypass state of the applied microphone configuration.
Both the direct route and the virtual microphone show **Bypassed** while
carrying unprocessed audio. The stopped page explains how to turn on effects.
The X11 and Wayland fixtures keep the live bypass status through draft edits
and Save, then verify that one Restart applies the saved setting. Private
PipeWire service tests cover bypass on both routes, direct restart on the
existing input, and retention of the last applied state after a rejected
restart. Physical speech verification remains open.

## Wait for the microphone input inventory to reach the desktop

The microphone fixture had used the service's three-second polling interval
as a fixed delay. GitHub CI reached the assertion with the previous input
still on screen. The fixture now waits for the selected input to become
unavailable when it disappears and for its label to return when reconnected.
It checks the same exact restart and stop requests as before.

Two hosted resize runs on different commits observed an owned X11 window
that never became viewable. Local X11 and Wayland resize runs passed. The
X11 fixture now records the window manager's startup events and its final
window inventory, including on failure. The seven pointer-driven checks
and their existing time limits are unchanged.

## Verify GNOME Wayland resizing and physical headset eligibility

The 0.31.0 candidate passed pointer-driven resizing and title-bar button
checks on private GNOME 46 and 50 Wayland at 100% and 125%. The packaged
helper confirmed direct processing eligibility on the physical PRO X 2
microphone and output. The headset kept the same default endpoint identities.
[Desktop and device results](research/2026-12-13-gnome-resize-and-pro-x2-routing.md).

## Recover playback after a briefly inherited state lock

An Ubuntu 22.04 rehearsal encountered a busy playback lock during crash
recovery. A focused regression retained a duplicate of the prior lock across
owner close, as a subprocess can do between fork and exec. Recovery failed
immediately even though the duplicate closed 30 ms later.

The recovery entry point now gives a busy lock up to 100 ms to clear within its
five-second deadline. A new playback job still rejects a busy lock immediately.
Recovery keeps the owned markers while it waits and acquires the exclusive lock
before touching them. The regression and all 40 playback unit tests pass.
The same executables passed 39 private audio cases each on Ubuntu 22.04,
Ubuntu 26.04 and Arch. The Ubuntu 26.04 legacy microphone check ran in its
own audio server. All test sessions retained their defaults.

## Report incomplete AppImage extraction

A local temporary-storage quota left the AppImage's extracted executable
truncated. The embedded runtime checks writes, flushes and close before
launching the extracted app and removes a partial file on failure. With a
private file-size limit, the old runtime reported success and started the
fixture. The rebuilt runtime returned a write error, skipped the fixture and
removed the extraction directory. The rebuilt image repeated the result
under the local quota and launched from temporary storage with space available.

## Measure Logilux character voices in Dilla’s mic test

Dilla 0.2.0-alpha.35 used its **System default** input in a private audio
session. Two runs through the app’s actual **Let’s check** loopback measured
Giant, Chipmunk, Robot and Radio, followed by Off. Each run kept its capture
stream on the same generated 48 kHz AUX0 microphone. The audio defaults
matched the fixture’s initial values after teardown.
[Dilla mic test](research/2026-12-13-dilla-microphone-loopback.md).

## Match the microphone EQ position in the voice chain

The development build applies three-band EQ after noise reduction and the
gate/compressor. The original filter matches two generated standalone native
responses within 1e-6. A separate gate/EQ capture reproduces the old order's
sample error and verifies the corrected order through irregular reads.
[Native measurements](research/2026-12-13-native-voice-eq.md).

## Preserve microphone onsets during noise reduction

Generated white and fan-like noise exposed excessive attenuation at speech
onset. The development stage now lets a clear foreground band recover faster
and uses the attenuation setting to scale the reduction. Both onset
regressions pass, the established background stays suppressed, and release
still shapes ordinary fluctuations.
[Native comparisons and Rust limits](research/2026-12-13-native-voice-noise.md).

## Retain quiet speech during noise reduction

Generated speech over fan-like noise exposed excessive attenuation of the
first consonant. Scaling the reduction with learned background RMS brought
that onset from −28.47 dB to −6.75 dB and kept about 6.85 dB of background
suppression. The same stage matched the native stationary broadband reduction
within 0.92 dB at five measured levels. Physical speech and native per-band
behavior remain open.
[Generated speech verification](research/2026-12-13-native-voice-noise.md#generated-speech-and-background-levels).

Two sudden broadband increases also recover more gradually. The 30–80 ms
reduction improved from about 0.6 dB to 4.7 dB. The three generated speech
measurements stayed the same.
[Broadband rise verification](research/2026-12-13-native-voice-noise.md#sudden-increases-in-broadband-noise).

## Publish and verify Logilux 0.31.0

The stable workflow produced the DEB, RPM, AppImage, portable archive and AUR
recipe with authored release notes. The public asset digests and release tag
match the hosted results. The downloaded AppImage repeats temporary-storage
failure handling and background-service lifetime acceptance. Both Dilla mic
loops passed using the published AppImage’s audio helper and DSP. The public
Arch recipe produced a CachyOS package with the same audio helper and DSP,
and its direct microphone and stereo EQ controls passed private Wayland
fixtures. Physical speech and calls remain open.
[Public release verification](research/2026-12-12-0.31.0-candidate-acceptance.md#stable-release-verification).

## Assign G-SHIFT triggers in an onboard draft

**Edit G-SHIFT** opens the trigger buttons and alternate actions for the same
onboard profile. Assigning a trigger changes a selected normal button record.
Replacing an existing trigger uses a standard action in that slot. The draft
preview updates the trigger list as it changes. Copying the draft recalculates
the sector checksum and preserves all other records. The private X11 and
Wayland flows switch layers by keyboard, compare the complete exported and stored backups and verify zero
hardware writes. The format-7 transaction also applied and restored both
changes through guest hidraw on CachyOS, Debian and Ubuntu. Each guest
verified 36 write reports and exact restoration of the original backup.
[Onboard G-SHIFT draft](research/2026-12-11-onboard-profile-backup.md#stage-alternate-actions).

## Rehearse the Logilux 0.32.0 upgrade

The candidate replaced the published 0.31.0 idle service while preserving two
profiles and their selection. The direct and virtual microphone routes kept
running until explicit Stop. The new service retained the saved profiles and
regular audio defaults. X11 and Weston Wayland passed Wave, G-SHIFT draft and
window-management checks.
[0.32.0 rehearsal](research/2026-12-13-0.32.0-candidate-acceptance.md).

GitHub published 0.32.0 after the clean distro package checks. All nine public
asset digests matched, and the downloaded AppImage’s audio helper and DSP
matched the Dilla-tested preview. The public helper also passed the generated
AUX0 PulseAudio check for the four character voices and Off.
[Stable publication](research/2026-12-13-0.32.0-candidate-acceptance.md#stable-publication).

## Pair one device to an empty LIGHTSPEED receiver

The development CLI checks all supported receiver slots before opening a
15-second pairing window. It closes the window on completion or cancellation
and reads the stored slots to confirm the new device. An occupied receiver or
a changed USB connection prevents the write. Disposable CachyOS, Debian and
Ubuntu guests verify the unprivileged CLI with an emulated hidraw receiver.
[Pairing evidence](research/2026-12-12-lightspeed-pairing-reference.md#pair-one-device-to-an-empty-receiver).


## Report why the receiver rejected pairing

The legacy adapter checks for a receiver rejection while polling the pairing
window. It closes the window and verifies the stored slots before reporting
the reason. Released 0.44 waited 15 seconds and showed a generic result in
an emulated CachyOS guest. The candidate reported the unsupported device
in under 10 ms in CachyOS, Debian and Ubuntu guests. Each run sent one Open
and one Close and confirmed that the receiver remained empty.
[Receiver rejection evidence](research/2026-12-12-lightspeed-pairing-reference.md#receiver-rejection-reasons).

## Pair a replacement receiver from the Device page

The Device page offers pairing after reading an empty receiver. The service
consumes approval for that USB connection and keeps its socket responsive
while the worker owns the pairing window. Native X11 and Wayland fixtures at
940×640 exercise confirmation, cancellation and verified success. Disposable
CachyOS, Debian and Ubuntu guests verify the service with an emulated receiver
through real kernel hidraw, including rejection after receiver replacement.
[Desktop and daemon verification](research/2026-12-12-lightspeed-pairing-reference.md#desktop-and-daemon-pairing).

## Remove a selected legacy LIGHTSPEED pairing

The development Device page offers **Unpair** for slots that report a distinct
device identity. After confirmation, the daemon checks the receiver, slot,
product and device serial, sends one Disconnect command and verifies the
remaining slots. The ordinary-user daemon rejected a same-slot, same-model
replacement in emulated CachyOS, Debian and Ubuntu guests before it sent any
write. X11 and Wayland fixtures cover confirmation and the resulting inventory.
Physical removal remains open.
[Removal evidence](research/2026-12-12-lightspeed-pairing-reference.md#remove-one-verified-legacy-slot).

## Verify the other paired devices after removing a receiver slot

Two paired devices can share a name and wireless product ID. The legacy
receiver worker now verifies any readable extended identity for each
unaffected slot after removal. It refuses to write if the selected device’s
serial now appears in another slot. Generated HID reports cover same-model
replacement, an unreadable peer identity, unavailable extended information
and a lost acknowledgement with just one Disconnect. Published 0.44.0
incorrectly reported success in a CachyOS hidraw guest. The updated build
reported an unverified removal through the same emulated receiver on
CachyOS, Debian and Ubuntu, with one Disconnect per run.
[Receiver verification](research/2026-12-12-lightspeed-pairing-reference.md#remove-one-verified-legacy-slot).

## AppStream metadata in Linux packages

The AppImage builder reported missing metadata in 0.34.0. The packaging
candidate adds a version-independent application description for Linux
software centers. The AppImage uses the component ID for its outer launcher.
Native packages and the portable installer use the existing desktop entry
and remove their metadata on uninstall. Release checks validate the XML
and compare the packaged file across distributions.

## Open direct audio setup from the AppImage EQ fallback

Playback EQ offers **Open direct audio setup** when stereo EQ is using
Logilux Headphones because the direct component is unavailable. The private
AppImage desktop fixture checks that the Settings action keeps the running EQ
output and microphone operation. Native package and active direct-route
fixtures cover where the setup link is absent.

## Keep playback EQ running during a slow output check

The virtual playback EQ previously stopped on one 500 ms inventory timeout.
The output monitor now retries once and clears the retry count after a valid
check. Consecutive timeouts still stop playback EQ and show the timeout during
cleanup. The private PipeWire test delays only the monitor's inventory
command. Generated audio keeps its verified gain, output and helper through
two separate delays. All nine private playback tests passed on the host. The
same Ubuntu-built test executable and audio helper passed all nine on Ubuntu
22.04 (PipeWire 0.3.48) and Arch (PipeWire 1.6.12), including output
replacement, persistent server stalls and bounded Stop. The test sessions
kept their original audio defaults.


## Live wheel inputs

The Device page can check steering and individual pedal travel on the
selected Linux wheel. The service associates the input node with the
wheel’s current USB and driver connection. It drops a sample if the
connection or pedal mode changes during the read. The panel stops polling
when closed or when the user leaves the page.
One Xbox G923 test also verifies that two matching driver layouts yield
one sample from the connected interface.
[Implementation and verification](research/2026-12-15-live-wheel-inputs.md).
## Publish the service socket after it is ready

The package run caught an upgrade attempt that saw the replacement socket
between bind and permission setup. Logilux now binds under a staging name
while holding the instance lock, sets the private permissions and publishes
the socket atomically. The same-protocol upgrade regression records Linux
filesystem events and checks the replacement mode. The former code published
the socket and then changed its permissions. A stale staging socket left by a
stopped daemon is removed during startup.
Eight concurrent clients preserved the generated profile while replacing an
idle service started by the published 0.53.0 AppImage.
[Hosted failure](https://github.com/jonasthim/logilux/actions/runs/49567659676/job/152624281497) ·
[AppImage upgrade evidence](research/2026-12-15-0.54.0-private-rehearsal.md#publish-the-new-service-socket-during-a-concurrent-idle-upgrade).

## Support deeply nested service state directories

The 0.63.0 package preview could not start the service when the socket path
inside a custom state directory exceeded Linux's Unix socket address limit.
The development service binds through an open directory descriptor for long
paths and publishes the socket inside the selected state directory. Clients
connect through the validated socket descriptor for those paths. The startup
probe uses a nonblocking connection and only removes a same-owner socket
when it refuses a connection and still has the same inode. A missing
descriptor alias reports an error while the service path exists. The CLI
integration test verifies profile creation, socket permissions and the same
saved profile after Stop and restart. It also checks cleanup on the second
Stop.
On an isolated X11 desktop, the development build loaded the Gear inventory
through a 219-byte socket path. A profile saved through the CLI survived a
service restart from that directory.

## Verify the published 0.54.0 release

All nine public downloads matched their published SHA-256 digests. The stable
AppImage kept an open Chrome call on the same regular microphone through all
four character voices and Off, with generated audio. Generated UVC video also
verified brightness updates, stale-write rejection and preview cleanup.
[0.54.0 release acceptance](research/2026-12-15-0.54.0-release-acceptance.md).

## Run audio and device settings checks in parallel

The previous audio and application job took 21 minutes from start to
completion in a representative GitHub run. Native audio and profile editing
now share a verified build artifact with a separate device settings and
application profile job. A local workflow comparison confirmed all 14
original test steps, the same artifact verification and failure diagnostics
in both jobs, and a `linux` check that requires success from each job.
[Previous job timings](https://github.com/jonasthim/logilux/actions/runs/49633812634).

## Verify native device policy on a running desktop seat

An Arch guest on CachyOS 7.3.8 upgraded the `logilux-bin` package with
systemd, udev and logind running. The installer granted the active user
access to an existing generated HID node, loaded uinput and started the
ownership socket. Two local users exchanged device access when switching
terminals. The service ran unprivileged and discovered a generated BRIO.
Uninstall preserved the profile and Arch's stock camera access. The
existing HID node retained its ACL until it was reconnected.
[Live seat verification](research/2026-12-16-device-access-live-seat.md).

### 2026-12-21 — Isolate direct-audio release cases

Hosted Arch runs for live microphone control changes exposed a private
`pipewire-pulse` SIGSEGV (run 50688519340, attempt 1) and two shared-session
timeouts (runs 50689762506 and 50690759545). Both timed-out runs completed
all nine direct playback service cases in about 107 seconds before the
23 microphone rate/channel trials exhausted the 180-second shared deadline.
The gate now starts a fresh private server for every existing direct-audio
case, requires each case's exact functional inventory and binary hashes,
and preserves every case's server receipt and logs. A failed case still
fails the release gate. Hosted verification of the revised gate is pending.

The local Arch-equivalent PipeWire 1.6.12/WirePlumber 0.5.21 run passed all
44 fallback contracts and eleven isolated direct playback/retirement
contracts. A microphone run with unchanged defaults and live servers failed
its wall-clock high-pass sample-count assertion; the exact binaries passed
the full microphone case in a fresh server on repeat. The high-pass fixture
now waits up to four seconds for 72,000 additional recorded frames at each
setting and retains its continuity, response and endpoint assertions.
The revised microphone case passed all 23 rate/channel trials in 84.41
seconds, with unchanged defaults and all four private servers still alive.

### 2026-12-21 — Prepare Logilux 0.70.0

Prepare the release from merged wheel pedal and accessory controls,
firmware inventory, surround levels and rooms, stereo presentation, and live
noise attenuation, microphone EQ and high-pass edits. Use the independent
private audio sessions and measured high-pass fixture in the release gate.
The remaining microphone stage and modern receiver changes are under review.
[Release notes](releases/v0.70.0.md).

### 2026-12-21 — Keep playback actions available during inventory refresh

A hosted Wayland surround-room run saved the correct 7.1 room profile and
showed Start EQ, but a concurrent read-only inventory refresh could block
the button before the click reached the service. The audio intent now
accounts for explicit pending snapshots along with background device reads.
The service still validates the selected output and saved revision when it
executes the queued request. Foreground operations and topology changes
continue to gate playback starts and updates. The corrected build passed
1,275 workspace tests, strict Clippy and the desktop build. The surround-room
scenario completed all 37 commands and 20 requests on each of X11 and
Wayland without fixture errors.

### 2026-12-21 — Require stable directional audio before using gain references

The hosted Ubuntu fallback fixture reported a startup reference of about
0.022 and a later Gaming room magnitude of about 0.049, outside the measured
room transfer ratio. Its first qualifying window could include a partial
startup signal. Require two consecutive 12,000-frame windows to satisfy the
existing directional, mute and ratio criteria and agree within 10 percent
before accepting a reference. Both the exported 5.1 and 7.1 workflow and
the original-output counterpart passed on the private host audio stack.
The server receipts preserve the original default devices and show no
physical audio devices.
A newly compiled Ubuntu 22.04 private-container run of the same exported
5.1 and 7.1 contract also passed in 9.21 seconds. Strict all-target and
all-feature Clippy passed.

### 2026-12-21 — Count restart-generated snapshot replies

The service restart command returns a snapshot just like a queued Refresh.
Count both replies so a restart cannot consume the later refresh's pending
read count and temporarily disable playback controls after reconnection.
The desktop regression exercises a restart followed by Refresh and checks
that Start EQ remains available through both matching replies.

### 2026-12-21 — Verify saved audio graph retirement before policy readiness

Reproduced an Arch package recovery failure with the exact unpublished 0.70.0
helper and DSP when a private PipeWire session was constrained to one CPU.
Graph removal acknowledgement could precede actual retirement, and an idle
converter could temporarily omit controls that reappeared at playback.
The corrected policy explicitly retries removal, confirms two absent control
reads and retains unresolved journal entries. Eighteen host and thirteen
rootless Arch sessions passed with the unchanged 0.70.0 binaries, unchanged
defaults and live private audio servers. The installed package gate now checks
playing, idle and suspended playback separately with a single CPU. Final
hosted and public package verification follow the corrected candidate.
[Recovery evidence](research/2026-12-21-wireplumber-recovery-readback.md).

The exact 0.70.0 packaged executable also passed the full older PipeWire
1.6.2 microphone graph recovery fixture using DSP activation receipts.
The three playback states passed on the same Ubuntu 26.04 stack. The live
noise-control policy generation 5 accepts the recovery change and passed
four additional private restart sessions using the previous release helper
and DSP. [Compatibility checks](research/2026-12-21-wireplumber-recovery-readback.md#additional-compatibility-checks).

### 2026-12-21 — Cover the private audio gate with the test stimulus

The live noise branch's hosted Arch graph-recovery check completed its
functional assertions, then the 60-second synthetic file ended during
teardown. Extend the file-backed fixture to 240 seconds so it covers the
180-second harness deadline without weakening the live-player assertion.
The released-candidate helper and policy passed the private graph test,
and a separate 75-second session verified the player remained alive beyond
the former EOF. A private graph-test reproduction in isolated Arch also
passed with the corrected fixture, using the helper and DSP extracted from
the Debian package in the failing run's validation artifact. Defaults were
unchanged and no physical hardware was used.
[Evidence](research/2026-12-21-wireplumber-recovery-readback.md#keep-the-recovery-test-stimulus-alive-for-its-deadline).

The live limiter candidate with policy generation 6 now includes the same
recovery correction and current release base. The combined workspace passed
1,275 tests and strict Clippy. A separate direct microphone session with
the rebuilt helper and DSP completed all 23 capture rate/channel trials,
including live limiter, noise, EQ and high-pass measurements, in 69.08
seconds. The owned private audio servers stayed alive and device defaults
remained unchanged.

Policy generation 7 (live gate and compressor) also carries the recovery
correction, the current 0.70.0 base and the stable surround measurement.
The combined workspace passed 1,276 tests and strict Clippy. The rebuilt
direct microphone service completed all 23 capture combinations in 76.16
seconds, and the exported directional surround case passed in 8.46 seconds.
Both private sessions preserved audio default devices and had no physical
hardware or exited servers.

Policy generation 8 (live de-popper and de-esser controls) now includes the
release recovery correction and stable surround reference fixture. The
combined workspace passed 1,278 tests and strict Clippy. The rebuilt direct
microphone service passed all 23 capture combinations in 80.59 seconds,
including the live band cleanup measurement. The fallback surround case
completed in 8.45 seconds. Both private sessions retained defaults, reported
zero physical devices, and kept all private audio servers alive.

### 2026-12-21 — Decode modern LIGHTSPEED receiver capacity

The feature `0x1894` information parser, transceiver consumer and generated
protobuf field identify the reported pairing capacity at byte 2. Add the
nullable capacity to the CLI and the Device page's automatic HID++ read.
Keep the observed root receiver when children also respond. Preserve the raw
record and the legacy pairing workflows. REA decoded the relevant
instructions from three bounded slices at the original addresses. The
workspace passed 1,278 tests and strict Clippy; the synthetic X11 and
Wayland Device pages showed, retired and reread the capacity.
[Reference trace](research/2026-12-21-modern-lightspeed-receiver-info.md).

After integrating the release recovery and stable surround reference changes,
the combined modern receiver capacity branch passed 1,280 workspace tests,
strict Clippy and the desktop build. Each native desktop completed nine
commands and twelve requests, including removal and rediscovery of the
receiver's two-slot capacity, with no fixture errors or hardware writes.

### 2026-12-21 — Report modern responding paired devices

REA and the matching legacy parser corroborate the wireless product ID and
device type fields of modern feature `0x1894`. The native accessory command
and pairing query paths use the same device index. The Device page now
rescans a modern receiver and lists summary records for responding child
addresses. The CLI exposes the typed fields alongside its raw slot records.
The workspace passed 1,281 tests and strict Clippy. X11 and Wayland
verified the modern and legacy inventory flows. A disposable CachyOS
7.3.9-2 guest verified capacity, typed slot records, sparse responding
endpoints and rejection of an incorrect slot echo through real kernel hidraw.
[Reference trace](research/2026-12-21-modern-lightspeed-receiver-info.md#responding-slot-inventory).

### 2026-12-21 — Reuse receiver scans for automatic pairing inventory

Use the responding slot indexes already discovered by the normal root read
when filling the modern receiver inventory. Preserve the last successful
rows during further reads on the same connection. Manual Refresh validates
the root pairing feature and pings children without reading unrelated
settings. A cold daemon can identify an uncatalogued root through the live
feature instead of requiring a previous ProbeDevice request.
The guest verified the cold-daemon path and root poll through actual hidraw.
The workspace passed 1,281 tests, strict Clippy and the desktop build. X11
and Wayland each completed nineteen modern inventory commands, including
held responses, with a single explicit inventory request.

With the current release recovery and stable surround reference integrated,
the combined receiver inventory branch passed 1,282 workspace tests,
strict Clippy and the desktop build. On each backend, the modern receiver
flow completed 19 commands and 17 requests, and the legacy receiver
inventory flow completed 23 commands and 15 requests. All four native runs
finished without fixture errors or physical hardware writes.

### 2026-12-21 — Include announced sleeping LIGHTSPEED slots

Traced the `0x1895` native arrival notification and empty enumeration request
with REA. The modern Device page merges responding HID++ addresses with
announced slots, checks the stored wireless product ID against each arrival
record, and rejects inconsistent replies. It labels the result Observed
paired devices because the notification window has no proven completion
count. [Reference trace](research/2026-12-21-modern-lightspeed-receiver-info.md#receiver-arrival-announcements).
The workspace passed 1,283 tests, strict Clippy and the desktop build. The
disposable CachyOS guest included an announced slot 7 while only slots 2
and 5 responded. The native X11 and Wayland flows completed 22 commands
each, including held refresh responses, reconnection and the sleeping slot
record, with 17 and 18 service requests respectively and no mutations.

REA also confirmed the modern pairing request lengths, two native open-mode
payloads and the removal acknowledgement. The caller and dispatch addresses
are recorded in the [pairing reference](research/2026-12-12-lightspeed-pairing-reference.md#pairing-change-request-evidence).
A modern pairing write still requires validated mode selection and a stored
slot postcondition.

With the current release recovery and stable surround reference integrated,
the receiver notification branch passed 1,284 workspace tests, strict Clippy
and the desktop build. On X11 and Wayland the modern notification scenario
completed 22 commands with 17 and 18 requests, respectively. Both legacy
inventory scenarios completed 23 commands with 15 requests. All four native
runs finished without fixture errors or physical hardware writes.

### 2026-12-21 — G522 wireless battery adapter

Added the addressed Centurion framing for the G522 LIGHTSPEED USB receiver,
using a unique validated interface and dynamically discovered bridge and
battery feature. Gear, Headphones and the CLI share the getter and automatic
service read behavior. The workspace passed 1,286 tests, strict Clippy and
the desktop build. Generated USB topology exercises the competing report
interfaces. Native X11 and Wayland each verified the G522 refresh and the
existing PRO X 2 partial-read flow with no mutations. Physical G522
verification and the remaining hardware settings are open.
[Protocol and verification](research/2026-12-21-g522-centurion.md).

### 2026-12-21 — Recover an addressed headset after power cycling

G522 receivers can acknowledge a read without a subsequent headset reply.
Recognise the connection-state event and check the same receiver's status
once after an acknowledged timeout, bounded by the current operation.
Confirmed offline status retires the earlier readings and schedules the
existing 30-second poll. REA corroborated the native event and connection
query boundaries. The revised workspace passed 1,287 tests, strict Clippy
and the desktop build, including addressed timeout and recovered-connection
fixtures. Physical G522 power-cycle verification remains open.
[Evidence](research/2026-12-21-g522-centurion.md#receiver-power-state-recovery).

The hosted G522 X11 check showed the battery label and 73% charge in its
sparse OCR output but returned them in separate reading-order regions. The
Headphones checks now require both strings without requiring consecutive OCR
tokens. The Gear check still requires the label and number together, and
the manual read and no-write request assertions remain in place.

With the current release recovery and stable surround reference integrated,
the G522 battery branch passed 1,288 workspace tests, strict Clippy and the
desktop build. On each of X11 and Wayland the G522 battery scenario completed
12 commands and eight requests, and the PRO X 2 partial-read scenario
completed 15 commands and eight requests. All four native runs finished
without fixture errors or physical hardware writes.

### 2026-12-21 — G522 wireless sidetone

REA confirmed the version-aware Centurion sidetone request builders. The
G522 shares the existing getter and readback-verified setter with validation
of its single microphone selector and advertised gain steps. Applying a
headset profile also schedules an immediate refresh of the live settings.
The combined candidate passed 1,288 workspace tests, strict Clippy and the
desktop build. The generated addressed transport tests and both native
G522 desktop flows pass. Each native flow completed 16 commands with one profile save and one
hardware-request fixture Apply followed by an automatic reread. The battery and PRO X 2 partial-read native flows also passed on both
backends. Physical G522 verification remains open.
[Evidence](research/2026-12-21-g522-centurion.md#single-microphone-sidetone).

With the current release recovery and stable surround reference integrated,
the G522 sidetone branch passed 1,289 workspace tests, strict Clippy and the
desktop build. The native sidetone scenario completed 16 commands and 11
or 12 requests on X11 and Wayland, including one saved edit, one synthetic
Apply and automatic readback. The existing G522 battery and PRO X 2 partial
read scenarios also passed on both backends. All six native runs finished
without fixture errors or physical hardware writes.

### 2026-12-21 — G522 wireless auto-sleep

REA confirmed native `0x0108` timer get/set builders and the version-dependent
payload length. The G522 uses its three-timer feature and supports a 0–90
minute saved interval. Apply preserves both lighting inactivity timers and
verifies the entire readback, including the feature identity. The desktop
uses the reported limit and schedules an immediate hardware reread. The
workspace passed 1,290 tests, strict Clippy and the desktop build. The native X11 and Wayland flows
verified a 75-minute save, Apply and automatic readback. The existing battery,
sidetone and PRO X 2 partial-read workflows passed on both backends. Physical
G522 verification remains open.
[Evidence](research/2026-12-21-g522-centurion.md#auto-sleep-timer).

The G522 sleep review found that a valid sleep-only read could enable the
slider but leave hardware Apply disabled. Apply readiness now accepts either
verified control and still requires a clean draft and current connection.
The revised workspace passed 1,291 tests and strict Clippy. Both sleep-only
X11 and Wayland workflows completed 16 commands with one saved edit, one
Apply and automatic readback.

With the current release recovery and stable surround reference integrated,
the G522 auto-sleep branch passed 1,292 workspace tests, strict Clippy and
the desktop build. Both the combined sidetone/sleep and sleep-only native
scenarios passed on X11 and Wayland, each completing 16 commands and 12
requests with no fixture errors or physical hardware writes.

### 2026-12-21 — G522 wireless onboard parametric EQ

REA confirmed native `0x020d` info, active slot, custom-parameter read
and write request builders. The addressed G522 supports ten editable bands
in a verified single-instance, custom-only active slot. The adapter now
accepts full-size 60-byte payloads, preserves unrelated parameter bytes and
verifies the feature identity, active slot and complete readback. The desktop
provides a draggable graph and frequency, gain and Q fields, with the
existing saved-profile and Apply workflow. Enabling this EQ replaces the
conflicting five-band field if present in a saved draft.
The workspace passed 1,293 tests, strict Clippy and the desktop build. Both
native X11 and Wayland workflows completed 25 commands and 13 requests,
including a frequency drag, exact gain and Q edits, one profile save, one
synthetic device Apply and an automatic read. The fixture saved 65 Hz,
1.15 dB and Q 33/32 to the expected band. Eight additional native runs
verified existing G522 battery, sidetone and sleep-only workflows and PRO X 2
partial reads on both backends. Physical headset acceptance remains open.
[Evidence](research/2026-12-21-g522-centurion.md#parametric-onboard-eq).

The follow-up REA slice verified the native custom-slot classifier. Mixed
factory/custom inventories now allow the active custom slot in both supported
host modes, while factory and out-of-range slots are rejected before writes.
The full factory preset and slot selection workflow remains open.
The expanded transport fixture exercised custom, factory and invalid slots
across mode 0 and the two- and three-context variants. The workspace passed
1,293 tests and strict Clippy. Review identified missing accessibility names
and current gain values on graph handles. Each handle now exposes a slider
with its band number, frequency and numeric gain. An AccessKit tree test
verified all ten names, roles and values against the draft.
The current desktop build also repeated the two native scenarios with 25
commands and 14 requests each, one save, one Apply and automatic readback.

With the current release recovery and verified auto-sleep integration,
the parametric EQ branch passed 1,295 workspace tests, strict Clippy and
the desktop build. Both X11 and Wayland repeated the full edit, save, Apply
and automatic readback workflow, each completing 25 commands and 13
requests without fixture errors or physical hardware writes.

### 2026-12-21 — G522 factory curves and active preset selection

REA confirmed native `0x020d` function 4 for selecting a slot and function 5
for preset defaults. The default reply contains the ten five-byte band records
without the custom leading parameter; version 4 retains the two trailing
bytes. The Rust adapter discovers the inventory, reads the active factory or
custom curve, and verifies a requested selection by rereading the feature,
slot layout and active slot. Saved selection and included custom parameters
must agree; factory bands cannot be written through the custom setter.
The desktop offers numbered factory and custom slots, a saved selection or
Follow device, and a way to remove a stale saved custom curve on a factory
slot. The normal profile Save and Apply sequence performs the verified
selection and schedules a fresh read.
The workspace passed 1,294 tests, strict Clippy and the desktop build. On X11
and Wayland the factory-to-custom scenario completed 18 commands and 13
requests on each backend, including removal of a stale custom curve, one
selection save, one synthetic Apply and an automatic read. The existing
parametric graph workflow passed 25 commands and 13 requests on each backend.
Friendly names and physical G522 verification remain open.
[Evidence](research/2026-12-21-g522-centurion.md#factory-presets-and-active-slot-selection).

Review identified a partial-read case in which the G522 inventory verified
an active factory slot but its bands did not read successfully. The factory
notice and removal action now remain available even without its curve. The
workspace again passed 1,294 tests, strict Clippy and the desktop build.
Native X11 and Wayland each completed nine commands and seven requests for
this partial read, with one saved removal and no Apply request. The full
factory-to-custom scenarios also passed, with 18 commands and 13 requests
on each backend.

With the current release recovery and verified parametric integration,
the preset selection branch passed 1,295 workspace tests, strict Clippy
and the desktop build. The full factory-to-custom workflows repeated on
X11 and Wayland with 18 commands and 13 requests each. The partial-factory
read workflows completed nine commands and seven requests on both backends,
without fixture errors or physical hardware writes.

### 2026-12-21 — G522 preset friendly names

REA confirmed native `0x020d` function 6 and its length-prefixed name parser.
Logilux reads actual device-provided names after the regular headset state,
prioritising the active slot and continuing through the remaining advertised
slots within a bounded optional scan. The cache is tied to the observed HID
connection and slot layout; names refresh on manual read or after five
minutes. Invalid or unavailable names retain their numbered labels. The
service keeps the verified slot selection and curve independent of names.
The workspace passed 1,296 tests, strict Clippy and the desktop build,
including exact addressed requests, malformed-name handling, scan caching,
and cache retirement after connection replacement. The named factory-to-
custom workflow completed 18 commands and 13 requests on each of X11 and
Wayland, and the graph workflow completed 25 commands and 13 requests on
each backend. The partial-factory-read workflows also passed with one saved
removal and no hardware-request fixture Apply. Physical G522 validation
remains open.
[Evidence](research/2026-12-21-g522-centurion.md#device-reported-eq-preset-names).

Review identified a transient error path that discarded cached G522 preset
names and the paused name scan before the normal headset read returned. The
service now restores the connection-bound scan on read errors while the
observed interface stays current. A manual read resets the name scan only
once its regular headset read succeeds. Confirmed offline and changed
connections still retire the prior names.

With the current release recovery integrated, the revised name-cache branch
passed 1,298 workspace tests, strict Clippy and the desktop build. The new
service regression exercises automatic and manual read errors against a
synthetic unavailable HID node and verifies that the cached name survives
until the same USB identity is observed with a replacement HID interface.
Four native X11 and Wayland runs repeated the named preset and partial
factory-read flows with 18/13 and nine/seven commands/requests respectively,
without fixture errors or physical hardware writes.

### 2026-12-21 — G522 wired USB transport

The G522 wired device now has its own addressed direct Centurion connection.
The adapter verifies the physical USB identity and unique bidirectional
vendor report before learning the endpoint through bounded ROOT reads. A
root lookup confirms that the direct device has no bridge. The existing
G522 control checks and readback verification apply to the direct connection.
The endpoint is rediscovered for every command session. The first combined
workspace passed 1,300 tests and strict Clippy. Generated exchanges cover
address discovery, an unrelated reply, missing and unexpected bridge
features, direct battery and sleep-timer readback and the address and time
budgets. The wired desktop fixture exposed a sidebar label specific to
receivers; the wired connection now displays its own label. Physical USB
acceptance remains open.
[Evidence](research/2026-12-21-g522-centurion.md#wired-usb-transport).

After the sidebar correction, all 1,300 workspace tests, strict Clippy and
the desktop build passed again. Eight native fixture runs verified the wired
label and factory preset display (six commands, five requests), parametric
editing (25 commands, 13 requests), factory-to-custom selection (18 commands,
13 requests) and auto-sleep Apply (16 commands, 12 requests), each on both X11
and Wayland without fixture errors or physical hardware writes. The label
and factory preset check is also included in the hosted CI workflow.

The hosted package build of the older wired candidate (run 50721953393)
failed the isolated Arch fallback surround reference test, then a later
playback test inherited the poisoned fixture lock. The reported failure was
in the older 0.69-base test's reference-magnitude measurement. The current
wired integration includes the 0.70 release recovery and the later stable
surround reference correction, which waits for stable unmuted windows before
using their magnitude as a gain reference. The integrated candidate requires
its own package validation.

The integrated wired tree passed 1,302 workspace tests, strict Clippy and
the desktop build. The wired identification fixture passed again on X11
and Wayland (six commands and five requests each), and an isolated
directional PCM fallback surround check passed in 8.44 seconds. The
private session retained its defaults and audio servers and exposed no
physical hardware. The integrated hosted package validation is pending.

### 2026-12-21 — G522 onboard lighting

REA confirmed the native Centurion `0x0621` request builders, three read
response parsers and the upper initialization loop. The latter indexes the
cluster descriptors using the second device-info count byte. The adapter
reads the single all-device cluster and its advertised effects and current
state in the ordinary headset probe. The public G522 reference and native
fixed-effect serialization establish Off and Static as effect ID 0, with RGB
at parameter bytes 3–5. The profile includes lighting through its explicit
zone override, and Apply verifies feature and cluster identity, supported
inventory and the requested fixed color. The Lighting page exposes the
reported fixed color, saved effect and brightness-adjusted preview. Other
lighting effect adjustment and physical G522 acceptance remain open.
[Evidence](research/2026-12-21-g522-centurion.md#onboard-lighting).

The revised workspace passed all 1,304 tests, strict Clippy and the desktop
build. The generated transport cases cover advertised fixed-color support,
stale cluster identities, missing or malformed inventories, exact Off and
Static readback and lighting-only partial states. Four native runs for wired
and wireless identities on X11 and Wayland each completed 28 commands and
18 or 19 requests, including two saves, two synthetic Apply operations and
exact 50%-brightness color and black readbacks. Seven further X11 regressions
covered existing G522 battery, sidetone, sleep, parametric EQ, preset and wired
label flows and the PRO X 2 partial read. All passed without fixture errors
or physical hardware writes. The G522 screenshots were regenerated with the
new Lighting tab, and the static and Off workflow is included in hosted CI.

### 2026-12-21 — G522 animated onboard lighting

REA confirmed native firmware effect conversion and its reverse request
builder, with embedded protocol field names corroborating the period,
intensity, saturation and wave-direction mappings. The existing G522
lighting adapter now also supports advertised Breathing, Cycle and Wave
parameters, including a direction-aware draft preview and explicit
saturation and direction profile settings. It validates the parameter flags
and verifies all meaningful effect bytes on readback. Signature, custom,
synchronized operation and physical visual acceptance remain open.
[Evidence](research/2026-12-21-g522-centurion.md#animated-lighting-parameters).

The final workspace passed all 1,306 Rust tests, strict Clippy and the desktop
build. Generated reports verify exact native parameter roundtrips for Cycle,
Wave and Breathing, changed readback rejection and unsupported flag/direction
rejection. The profile export/import test preserves saturation and direction
and rejects an out-of-range saturation. The artwork test covers saturation
and preview direction. Four native wired/wireless desktop flows each completed
39 commands and 27–31 requests, including three distinct saved settings,
three synthetic Apply operations and exact effect readbacks. Both the fixed
G522 and generic mouse wave workflows passed on X11 and Wayland. All eight
native receipts completed with no fixture errors, private state cleaned up,
and no physical hardware writes. Two synthetic screenshots and the CI
workflow document and exercise the animated settings.

Hosted native UI runs 50726416441 and 50728455752 both recognized
the percentage control as `80%`, with the expected number but
without the space in the assertion. Visible-text checks now
normalize whitespace only between a digit and the percent sign.
The exact OCR click matcher and effect readback assertions keep
their existing behavior. Five native-text tests passed, including
the percentage spacing regression. The exact animated parent
desktop completed the X11 fixture again with 39 commands and
no errors. The Signature candidate also repeated animated and
two-color lighting workflows on X11 and Wayland with exact
profile and native effect assertions. The older hosted package
runs encountered the separate WirePlumber recovery fixture
failure, which is tracked by the release correction.

Review identified a mismatch when a saved Wave draft omitted its
direction. The draft preview now resolves the first advertised
direction before it is drawn. The encoder uses the same resolution
and preserves explicit choices. Generated reports verify the default
on vertical-only and all-direction inventories and explicit reverse
vertical. The full workspace, strict Clippy and desktop build passed.
The native X11 and Wayland animated workflows each completed 39
commands without fixture errors or physical writes.

### 2026-12-21 — G522 Signature lighting

The addressed G522 effect reader and writer now support the native
two-color Signature configuration when the cluster reports all three
parameters. Both colors and brightness are retained in the saved profile.
The decoder and setter agree with the inspected native effect payload, and
the adapter rejects a mismatched readback. The desktop displays two color
controls and a schematic preview, with no period or direction control.
An unavailable lighting cluster also allows removal of saved overrides.
The workspace passed 1,306 Rust tests, strict Clippy and the desktop build.
The synthetic Signature read/save/apply and unavailable-override removal
workflows passed on X11 and Wayland with 17 and nine commands respectively.
No physical hardware was written. Actual Signature illumination and custom
lighting remain open.
[Protocol evidence](research/2026-12-21-g522-centurion.md#signature-lighting).

### 2026-12-21 — Reconstruct G522 lifecycle lighting

REA/Ghidra traced the native independent startup, shutdown and passive
lighting feature `0x0622`: its inventory, state, parameter and upper
conversion methods and selector mapping. The Rust implementation reads
supported lifecycle effects independently of the all-device cluster and
saves per-effect profile overrides. It preflights each included selector,
writes only changed supported parameters or state, and verifies the full
requested values and feature inventory. The desktop exposes the verified
controls in Lighting and keeps unsupported parameter controls disabled.
Physical device acceptance and the identified native host-triggered play
behavior remain open. [Evidence](research/2026-12-21-g522-centurion.md#independent-startup-shutdown-and-passive-signature-lighting).

The full workspace passed 1,308 tests (73 ignored), and strict Clippy and
the desktop build passed. Exact synthetic G522 frames verified all three
selector writes, readback mismatch rejection and partial-flag preservation.
A profile storage test checked valid persistence and rejection of invalid
brightness. The native UI ran 20 commands on each backend (12 requests on
wireless X11 and 13 on wired Wayland), including profile Save and Apply,
full-parameter Startup editing, state-only Passive editing and unchanged
Shutdown. Both sessions completed without physical writes or retained
fixture state. The workflow retains these two native cases and the design
guide includes a synthetic applied screenshot.

### 2026-12-21 — Select the G522 stored custom lighting effect

REA confirmed that the native all-device effect setter selects custom ID
5 with a zero-filled parameter tail and that its getter uses only the
cluster and effect ID. The separate name getter returns a length-delimited
string. The desktop now exposes the current stored slot when custom is
advertised, displays its device-reported name where readable and uses the
normal Save and Apply flow. Readback checks the native selector without
writing the stored pattern or its name. The preview and parameter controls
make the stored-pattern limitation explicit. Creating or uploading a
custom pattern remains open. [Evidence](research/2026-12-21-g522-centurion.md#selecting-the-single-stored-custom-lighting-effect).

The full workspace passed 1,309 tests (73 ignored), strict Clippy and the
native desktop build. Synthetic wire tests cover stored selector success,
wrong effect readback and malformed/valid names. Both native stored-custom
UI flows completed 15 commands (13 X11 requests and 12 Wayland requests),
including one saved revision and one confirmed Apply, without errors or
retained state. The updated animated and lifecycle regression flows also
passed. A new synthetic screenshot and both backend checks are included.

### 2026-12-21 — Verify the WirePlumber restart boundary

The next hosted Arch check timed out in its registry observation during
a playing restart. The exact validation artifact was acquired and its
corrected policy, helper and DSP were verified. A targeted native
inspector exposed a failed relink, while a broad client registry query
could stall even with responsive native control clients. The harness
now confirms removal of the old manager's metadata before launching its
replacement, using the observed 100 ms service restart interval. The
native QA client reads only the selected sink and verifies the new marker,
original endpoint identity, resumed playback, old EQ retirement,
independent effect, new lease and endpoint inventories. All 15 isolated
Arch sessions passed with the extracted package components and no
physical hardware. The existing PCM graph workflow also passed using the
updated QA client. Hosted package verification remains pending.
[Evidence](research/2026-12-21-wireplumber-recovery-readback.md#observe-a-completed-policy-restart-without-binding-unrelated-globals).

A further playing restart failed before the new detachment assertion.
The pipe-sink diagnostic exposed hidden controls after dormancy. In
four no-lease control cases the independent effect still halved the
measured PCM, including after a policy restart. The gate now uses
fresh output samples to verify the independent filter, EQ gain,
retirement and renewed gain. It keeps the marker serial, sink state,
native detachment, and endpoint identity assertions. Two sets of 15
isolated Arch cases passed with the exact packaged components and
the final gate passed all three playback states five times. Rust
workspace tests (1,271), strict Clippy and the existing PCM graph
workflow also passed. Hosted package validation remains pending.

The subsequent hosted Arch validation failed in the optimized QA
inspector before the EQ or restart operation. Private reproduction
showed a synchronization timeout reporting the expected sequence as
already received. The inspector now stores callback-owned data in an
`UnsafeCell` and never carries an exclusive Rust reference across the
native event loop. Phase diagnostics distinguish registry, binding and
property enumeration failures. The same optimized inspector then passed
all 15 playing, idle and suspended sessions on private Arch with the
extracted package components and no observation retries. Strict Clippy
passed for the inspector. [Evidence](research/2026-12-21-wireplumber-recovery-readback.md#preserve-callback-owned-inspection-state-in-optimized-builds).

### 2026-12-21 — Calibrate the fallback surround gain reference

The integrated wired package build failed its Arch fallback directional
PCM check despite the consecutive-window stability check. The initial
live reference now also has to agree with the offline renderer for the
same multichannel stimulus and saved settings. The existing relative
gain checks still verify room changes and mute restoration. The exported
player requests a short latency and retains enough input for the entire
measurement sequence.

Three optimized host runs and five isolated Arch runs passed, followed
by all eleven fallback playback-service tests together in Arch. These
private sessions retained their defaults and servers and exposed no
physical hardware. Hosted package validation remains pending.
[Evidence](research/2026-12-20-surround-speaker-levels.md#calibrating-steady-fallback-playback-references).

The final host fallback and direct 5.1/7.1 live-update regressions
also passed after restricting the short playback latency to the
exported fixture.

Playback-service and route tests and playback implementation changes now
trigger the package verification workflow on pull requests. The fallback
reference PR exposed that those paths were missing from its filters.

The hosted Settings-volume workflow also exposed a timing-dependent test:
the fixture changed the external volume and waited 2.5 seconds, while the
worker's background snapshot interval is three seconds. The native test
now observes every external volume or identity change with an eight-second
assertion deadline and no fixed fixture delay. It retains all three exact
volume request assertions and the unavailable-output checks. Both local
X11 and Wayland runs completed all 21 commands without errors or retained
fixture state. This changes the test timing only; the user-facing refresh
and application behavior are unchanged.

### 2026-12-21 — Release requests reviewed through pull requests

The package workflow supports an explicit version and prerelease flag
in a reviewed release request. A main-branch change to that request
triggers the existing package build, installed-package checks, draft
publication, public download comparison and configured stable AUR
publication. The request version must match the source Cargo manifest
and its authored release notes; previews remain unprivileged builds.
Published versions are skipped. Existing manual and tag routes remain
available.

Local validation passed Actionlint with ShellCheck, all 16 applicable
packaging tests (one optional check skipped), and isolated simulated
preflight cases for stable requests, duplicate versions, invalid
versions, tag and manual events, and pull-request previews. The
workflow change contains no release request. Actual publication will
follow a reviewed request after its source and package gates pass.

Review identified a missing-file case when a request is withdrawn.
Removing the file now leaves main-push publication idle and allows
the pull-request build preview to proceed. No release intent is
inferred from a removed file.

A hosted wheel-accessory check held a simulated write for 15 seconds
while OCR spent over 12 seconds rediscovering the value field. The
fixture now retains that field's previously located position and uses
it during the pending write. The assertions still attempt the second
edit, check that the original 55% write alone takes effect, and verify
all four exact accessory edits. The integrated 0.71 development build
completed all 59 commands on X11 (26 requests) and Wayland (27 requests)
without fixture errors or retained state. The change is limited to the
native test sequence.

### 2026-12-21 — Keep production audio callback state valid

The QA inspector failure identified an exclusive-reference hazard at the
PipeWire callback boundary. The native helper's effect session, capture-link
listeners and graph-clock observer now store callback-owned state in
`UnsafeCell`, matching the existing native stream owner, with reads/edits
confined to periods between event dispatches. Callback data remain allocated
until their listeners are removed.

The optimized helper passed six isolated Arch playback/microphone cases,
seven private host ALSA graph-rate cases and an isolated Arch full service
microphone recovery case using the unchanged packaged CLI and candidate
helper. All 14 successful sessions preserved audio servers and defaults
with zero hardware devices. The 1,271 workspace tests and strict Clippy
passed. The local Arch image had no `arecord`; its ALSA attempt is recorded
and the host sessions supply the actual ALSA checks. This is a production
ownership correction following the reproduced QA issue; complete vendor
behavior and physical acceptance remain open. [Evidence](research/2026-12-21-wireplumber-recovery-readback.md#production-audio-callback-state-ownership).

### 2026-12-21 — Integrated 0.71 development candidate

The accumulated live microphone controls, native audio callback correction,
modern receiver inventory and G522 feature branches are now tested together.
The 0.71 candidate passed 1,311 workspace tests (73 ignored integration
contracts), strict workspace Clippy, and the native application build.
The integrated binary also passed the generated stored Custom lighting flow
(X11, 15 commands), Signature state flow (Wayland, 20 commands), modern
receiver inventory (X11, 22 commands), and corrected wheel accessory flow
(X11 and Wayland, 59 commands each). All five desktop fixtures completed
without errors or retained state, and used no physical writes. Physical
G522, modern receiver and vendor audio acceptance remain outstanding.

With the same integrated source and optimized DSP module, three private
PipeWire 1.6.12/WirePlumber 0.5.21 sessions passed. The microphone contract
exercised 22 graph/source-rate and channel combinations on the original
input, plus unsupported-clock fallback (81.00 seconds). Its live noise,
EQ, high-pass, limiter, gate/compressor and band-cleanup assertions passed.
Direct directional surround (17.52 seconds) and fallback rendering
(9.34 seconds) verified saved profiles and measured PCM. All three sessions
preserved the audio defaults and kept their servers alive, with no physical
hardware in their inventories. This establishes integrated synthetic audio
behavior; physical and complete vendor fidelity remain outstanding.


### 2026-12-21 — G522 battery saver mode

The reference's dedicated Centurion feature `0x0618` provides the native
one-byte Eco-mode state. Logilux reads the reported state, stores an optional
profile choice, and applies only an included setting. It rediscovers the
same feature and matches the state after a changed write. The G522 Headphones
inspector shows the current mode and the saved controls. Synthetic protocol
checks cover both directions, unchanged state, absent or invalid reports,
wrong readback and changed feature version, and exact wired and addressed
wireless request frames. The 1,313 workspace tests (73 ignored contracts),
strict Clippy and native build passed. Isolated X11 wireless and Wayland
wired desktop workflows completed 13 commands each, showing the mode after
Save and Apply. A separate X11 eight-command missing-feature flow cleared a
saved mode with one profile save and zero Apply requests. Existing sleep
and sidetone desktop regressions also completed their 16 commands. All used
synthetic device state. The separate custom-pattern persistence investigation
identified an onboard profile-card association path; its transfer protocol
is still open. [Evidence](research/2026-12-21-g522-centurion.md#battery-saver--eco-mode).


### 2026-12-21 — G522 audio prompts and sound types

The reference exposes disabled, enabled and partially enabled prompt
frequency independently of its reported onboard sound sets. Centurion
feature `0x060b` returns a native frequency byte, a counted big-endian
inventory and a big-endian selected sound ID. Logilux displays those choices
and stores optional profile fields. Fresh reads verify a changed frequency
or sound, and missing, invalid and unadvertised choices cannot authorize a
write. The desktop can remove unavailable saved selections. Synthetic
protocol tests cover all frequency states, verified and mismatched writes,
partial reads, missing or malformed inventories, and unchanged selections.
The 1,315 workspace tests (73 ignored integration contracts), strict Clippy
and native build passed. Native X11 receiver and Wayland wired fixtures
completed 15 commands and 14 requests each, with exact saved choices and
readbacks and no retained fixture state. No physical headset was used.
[Evidence](research/2026-12-21-g522-centurion.md#audio-prompts-and-onboard-sound-types).

### 2026-12-21 — Integration review corrections for partial G522 controls

The optional stored-pattern name lookup now follows functional reads. A
controlled name timeout leaves the already verified lighting cluster and
all three Signature lifecycle readings available. A separate transport
fixture distinguishes a genuinely absent sidetone or sleep feature before
Apply from a failed discovery or a feature that disappears during readback.
The service skips only the former on G522, and the available control's
successful Apply clears the pending revision.

The 1,313 workspace tests (73 ignored integration contracts), strict Clippy
and native build passed. The partial sidetone X11 and sleep-only Wayland
fixtures completed 17 commands and 12 requests each, with the saved revision
cleared after Apply. A hosted lifecycle fixture reported the lowercase OCR
variant of a correctly rendered label. Its region-limited control lookup
now ignores case while preserving the original operation and exact saved
setting assertions. Both lifecycle desktop backends passed after the
correction (20 commands, 12 and 13 requests). The stored Custom effect X11
regression also passed (15 commands, 11 requests). All fixtures use synthetic
state. [Evidence](research/2026-12-21-g522-centurion.md#partial-headset-apply-and-optional-lighting-metadata).

The combined battery-saver, audio-prompts and integration-review source then
passed 1,317 workspace tests (73 ignored integration contracts), strict
Clippy and the native build. The optional-name failure test includes the
additional functional probes before the name lookup. Both native prompt
flows completed 15 commands and 14 requests, and the battery-saver X11
regression completed 13 commands and 12 requests. All three fixtures had
no errors, physical writes or retained state.


### 2026-12-21 — Verify graph rate using raw profiler cycles

A hosted Arch direct-lease check reported zero timing fields for the running
selected sink after the return to 48 kHz. Private two-sink probes reproduced
the zero-display behavior on PipeWire 1.6.12 and 1.6.2 while the raw profiler
reported five completed cycles per selected driver and rate. The modern
in-place fixture now requires two completed cycles on the original node's
actual graph at each forced rate, before the existing PCM assertions.
It records the node, rate and driver-cycle pairs. The parser's two new unit
tests passed, and the final exact 0.70.0 packaged helper and DSP completed
three isolated single-CPU Arch runs with both clock observations, original
PCM thresholds, server liveness and unchanged defaults. The separate raw
Ubuntu 26.04 probe passed; its older conditional filter-rule session stopped
before reaching the clock assertion. [Evidence](research/2026-12-21-wireplumber-recovery-readback.md#observe-the-active-graph-clock-from-raw-profiler-samples).

### 2026-12-21 — G522 microphone LED

The optional microphone indicator setting now uses feature 0601 in the G522
adapter. The reference getter and setter identify native functions 3 and 2.
The adapter accepts a binary state, writes only changes, and checks the
returned feature identity and state. The desktop exposes Follow device,
Enabled and Disabled, and refreshes the indicator after Apply. Invalid and
missing features cannot authorize writes. Synthetic wired and receiver
protocol tests verify both transitions, unchanged values, rejected states
and mismatched readback. The optional pattern-name timeout also preserves
the verified LED state. All 1,319 workspace tests (73 ignored integration
contracts), strict Clippy and the native build passed. Both native desktop
LED fixtures completed 13 commands, with 11 X11 and 12 Wayland requests,
and no errors or hardware writes. The sidetone regressions completed 17 commands and 12 requests each on
X11 and Wayland. The hosted numeric OCR assertion received a
narrow fallback crop of the battery row; the expected 73% remains exact.
Physical G522 indicator acceptance remains open.
[Evidence](research/2026-12-21-g522-centurion.md#microphone-led-control-0601).

### 2026-12-21 — G522 installed firmware inventory

The G522 Device page and existing firmware command now use the same
version-aware Centurion Device Information requests as PRO X 2 through
the verified addressed transport. Wireless mode reads the receiver and
headset separately, retaining the available receiver if the headset
feature is absent. Wired mode reads the headset once without creating a
receiver component. Generated transport frames verify both modes,
multiple indexed entries and a failed optional revision read. The workspace
passed 1,321 tests (73 ignored integration contracts), strict Clippy and
the native build. Native X11 wireless and Wayland wired workflows each
completed 12 commands and nine requests, including exactly three
firmware reads and failure recovery. The existing PRO X 2 and StreamCam
X11 firmware workflow completed 29 commands and 16 requests. None accessed
physical devices or sent settings writes. Physical G522 version acceptance remains open.
[Evidence](research/2026-12-11-firmware-inventory.md#addressed-centurion-g522).

### 2026-12-21 — G522 headset mute state

The native Centurion 0601 mute getter exposes a bit-zero boolean. Logilux
reads it alongside the microphone LED and shows the observed headset mute
state on the Microphone page, independently of the USB capture switch.
The read time and Refresh headset action make the polling boundary visible.
A missing mute reply clears that state while retaining a valid LED
reading. Wired and wireless synthetic frames verify bit masking, independent
valid and invalid replies, and the complete read sequence. The workspace
passed 1,323 tests (73 ignored integration contracts), the final library tests,
strict Clippy and the native build. Native X11 and Wayland fixtures each
completed 12 commands and 13 requests, with all three headset refreshes
verified, the USB capture switch unchanged, and no physical writes. The
PRO X 2 USB mixer regression completed 25 commands and 16 requests; the
G522 LED regression completed 13 commands and 11 requests.
Physical G522 latch acceptance remains open.
[Evidence](research/2026-12-21-g522-centurion.md#headset-microphone-mute-state-0601).

### 2026-12-21 — Public Logilux 0.70.0 acceptance

The released source commit c8d5822e passed all six package checks, staging,
publication and public-download verification. Independent downloads of all
nine files match the checksums and byte comparisons; the product page
resolves the four expected package links. Four exact AppImage desktop
workflows completed 182 commands and 84 requests, with no physical writes
and all fixture state removed. Version 0.70.0 is stable and public; the
0.71 development integration retains the existing release request file.
[Acceptance](research/2026-12-21-0.70.0-release-acceptance.md).

### 2026-12-21 — G522 release-candidate desktop verification

The hosted G522 sleep fixture misread the visible 73% battery value as
13% in its whole-window OCR pass. The battery and sleep fixtures now
use the same focused fallback crop as the sidetone fixture. The three
workflows replayed on X11 and Wayland with 64 requests in total, no
fixture errors, no physical writes and all temporary fixture state
removed. The fallback reads the exact `Battery 73%` row in each of the
six captures. The application behavior and expected value are unchanged.

### 2026-12-21 — Normalize the USB receiver catalogue

The receiver manifest contained one plaintext definition and four
hash-verified capsules. The ten physical USB IDs are now included in the
catalogue (160 identities total), alongside their documented LIGHTSPEED
families. An observed matching physical USB parent is required for receiver
recognition. Paired children retain their separate identities; a root
reported as a peripheral does not inherit the receiver model. The catalogue
supports family searches and the Device page shows the recorded family
independently of live pairing capacity.

REA/Ghidra assembled two bounded reference slices and verified eight
individual instructions in the model-specific LS2 eligibility branches.
This supports the model facts; full modern pairing mutation acceptance
remains open. The workspace passed 1,325 tests (73 ignored integration
contracts), focused catalogue search tests, strict Clippy and native build.
Two receiver catalogue workflows each completed 16 commands and eight
requests, five catalogue layout/search/keyboard workflows completed
112 commands and 36 requests, and modern and legacy pairing regressions
completed 45 commands and 32 requests. All nine completed without errors
or retained fixture state, and physical devices were untouched.
[Evidence](research/2026-12-21-modern-lightspeed-receiver-info.md#receiver-model-identities-and-pairing-families).

### 2026-12-21 — Guarded modern LIGHTSPEED slot removal

The Device page requests complete slot records on entry, reconnect and
refresh and offers Unpair for eligible observed records. Approval is bound
to the receiver connection, feature and slot identity. Confirm unpair repeats
these checks and issues one native `0x1894` function 4 request. It reports
its matching slot acknowledgement and the available follow-up slot read
and observed inventory separately. Opening modern pairing windows and
complete stored-slot verification remain open.

The ordinary-user daemon passed the generated kernel-hidraw removal
transaction on CachyOS, Debian and Ubuntu 22.04 and 24.04 kernels. The
fixtures verify stale approval rejection, the one-command write boundary,
retained observed slots and consumed approval rejection. Three generated
transport tests check changed slot records, changed feature index and
version, changed connection, absent and incorrect acknowledgements, and
follow-up observations. All 1,328 workspace tests (73 ignored integration
contracts), strict Clippy and the native build passed. Ten X11/Wayland
receiver workflows completed 266
commands and 192 requests with no errors, no physical writes and all
fixture state removed. Both desktop removal scenarios confirm that another
read preserves the current approval. Physical acceptance remains open.
[Evidence](research/2026-12-21-modern-lightspeed-receiver-info.md#selected-slot-removal).


### 2026-12-21 — Retire a stale modern removal confirmation

When another receiver read changes the observed slots, the desktop now
clears the matching confirmation and renews the explicit inventory approval.
This prevents a hidden confirmation from continuing to suspend automatic
reads. Native X11 and Wayland regressions each processed 17 commands and 14
requests. They open a confirmation, change the observed inventory, manually
read the receiver, verify the fresh eligibility and absence of the old
confirmation, and confirm that automatic reads resume for a connected
fixture camera. Neither run sent a pairing mutation or physical write.

### 2026-12-21 — Follow the receiver's live pairing protocol

Known register-based receiver IDs can expose modern HID++ pairing. The
service checks the selected root's live feature before selecting a protocol,
including on a cold daemon. It retains the verified register inventory
fallback for older receivers which reject the HID++2 ping. A failed query
after a modern feature observation reports an error, and a confirmed modern
probe retires older legacy approvals. A protocol field in the desktop
inventory response identifies its actual mode. The automatic read now
collects modern inventory even for an overlapping USB ID. The legacy CLI
pairing-window command refuses a confirmed modern feature.

REA/Ghidra assembled two bounded native slices and decoded eleven selected
instructions covering the native paired-device collection and the two-byte
connection-state parser. The evidence still does not establish a complete
modern stored-slot inventory. Pairing-window changes remain open.

The ordinary-user daemon passed modern receiver inventory and guarded removal
for both synthetic USB identities and the separate register-only fallback,
with its identity-change rejection and single removal transaction, on
CachyOS, Debian and Ubuntu 22.04/24.04 kernels. The workspace passed 1,329
tests (73 ignored integration contracts), strict Clippy and the native build.
Fourteen native desktop receiver workflows completed 342 commands and 242 requests with no errors,
physical writes or retained temporary state. Both overlapping-ID workflows
start with the automatic capability read absent and verify the protocol from
the inventory response. Physical modern receiver acceptance remains open.
[Evidence](research/2026-12-21-modern-lightspeed-receiver-info.md#live-pairing-protocol-selection).


### 2026-12-21 — Retain positive modern protocol discovery

The service retains successful modern feature discovery against the observed
physical USB connection before reading the rest of the inventory. This
includes explicit inventory requests before the first full probe. A subsequent
feature-query error on that connection invalidates the approval and returns
the modern error without switching to legacy registers. Replacing the physical
connection retires the positive observation. The required protocol field in
the inventory response advances the development service IPC to 58, so the
existing daemon upgrade mechanism detects an incompatible earlier build.

The workspace passed 1,329 tests (73 ignored integration contracts), strict
Clippy and the native build. Modern and legacy guest receiver scenarios
passed on all four kernels listed above with IPC 58, including a rejected
feature query immediately after a cold positive inventory. Focused tests
cover a HID interface rebind versus physical replacement and reject an older
IPC even when the daemon's build version matches. Six native X11 and Wayland
workflows processed 130 commands and 92 requests without errors, physical
writes or retained state.

### 2026-12-21 — Integrate the guarded G-SHIFT write path

Brought the inactive-slot write transaction and its durable reconnect gate
forward from the earlier draft. The Device page presents a separate
experimental confirmation for a disabled, unselected format-7 profile on
the wired PRO X Superlight 2. The service consumes an approval and verifies
the connection, user directory, active slot, full target bytes and checksum
before issuing the guarded flash sequence. It keeps a pending write record
through an unconfirmed outcome and allows another verified backup while
refusing another write on the same enumeration. The new write request and
approval response advance the combined development IPC to 59.

All 1,330 workspace tests (73 ignored integration contracts), strict Clippy,
native build and headless test build passed. Four guest kernels each verified
the complete write, restoration and interrupted-write recovery with 73
emulated write reports. Ten native X11 and Wayland workflows completed 240
commands and 122 requests, including the recovery and existing draft flows.
Neither the desktop nor guest tests used physical hardware. Physical flash
acceptance remains open.
[Evidence](research/2026-12-11-onboard-profile-backup.md#bring-the-guarded-write-path-into-the-current-development-tree).

After integrating the receiver review fixes, the IPC 59 candidate passed
all 1,330 workspace tests (73 ignored integration contracts), strict Clippy,
native and headless builds, and workflow validation. Four guest kernels
repeated the guarded write and restore, cold modern feature rejection and
legacy fallback scenarios. Ten native X11 and Wayland flows completed 244
commands and 145 requests, covering confirmation, unconfirmed-write recovery,
read-only drafting, overlapping receiver IDs and changed pairing approvals.
Every fixture reported no errors or physical writes and removed its temporary
state. The G522 battery and sleep fixtures also carry forward the exact
focused battery-row OCR fallback verified in the 0.71 candidate.


### 2026-12-21 — Discover devices in additional modern receiver slots

A modern receiver read now follows notification-confirmed slot addresses
beyond 6. The service verifies the stored pairing summary, the physical USB
connection and the responding child's stable identity before presenting a
separate endpoint. A sleeping slot stays in the pairing inventory. The desktop
checks the extra child against the modern inventory in the receiver response,
and saved device IDs can resolve those addresses with the same unit-identity
checks used for existing receiver slots.
[Evidence](research/2026-12-21-modern-lightspeed-receiver-info.md#discover-additional-announced-endpoints).

The 1,331 workspace tests (73 ignored integration contracts), strict Clippy,
native build and workflow validation passed. Four guest kernels each verified
the responding seventh-slot identity, direct child read and rejection of the
changed identity, while the overlapping receiver kept its sleeping seventh
slot in the inventory. All four legacy guest regressions passed too. The
shared ordinary-user HID++ claim listener also passed the full assignment
fixture on CachyOS. Eight X11 and Wayland workflows completed 172 commands and
126 requests with no fixture errors, retained state or physical writes.


### 2026-12-21 — Lua M-key state and keyboard indicators

Native traces identify independent family state, the default first bank and
HID++ feature `0x8020` function 1 for the corresponding indicator. The
script exposes GetMKeyState and SetMKeyState for the keyboard and mouse
families. Physical M presses update the host keyboard bank. The daemon
applies the latest requested keyboard indicator after the selected keyboard's
opted-in routing becomes available, validating the observed connection,
unit identity and live supported bank count. The existing persisted HID++
software-ID reservation prevents reuse after an uncertain indicator reply.
The mouse state is script-local.
[Evidence](research/2026-12-20-gaming-key-events.md#m-key-bank-selection-in-lua).

REA/Ghidra assembled seven byte-identical slices and decoded 21 selected
instructions in the pinned Windows reference. The candidate passed 1,333
workspace tests (73 ignored integration contracts), strict Clippy and the
native build. The four Linux guest kernels exercised activated and physical
bank selection, a lost indicator reply followed by explicit selection with a
distinct software ID and stale reply, and identity-bound receiver recovery.
The direct Lua and combined mouse-button regressions also passed on CachyOS.
Six native editor workflows completed 124 commands and 75 requests with
no errors, physical writes or retained fixture state. Updated screenshots
show the M-key bank support in the Lua editor.

### 2026-12-21 — Verify the filtered receiver count in native UI CI

Hosted CI on the guarded onboard G-SHIFT candidate misread the Catalogue
heading as `19 models` while the selected category and rendered entries
showed ten receivers. The receiver fixture now uses the same bounded
heading region as the existing Catalogue scroll fixture for exact count
OCR, retains the original full-page assertions, and captures the category
count separately. The captured heading read `10 MODELS` before searching
and `1 MODEL` after searching on both X11 and Wayland. Both updated native
flows completed 16 commands and nine requests without errors, retained
state or physical writes.

### 2026-12-21 — Camera HDR switch on measured models

StreamCam and MX Brio independent measurements, and a Brio 500 report,
identify the binary UVC backlight compensation property as HDR. The camera
read helper exposes a switch for those three exact USB IDs and matching
metadata under Image processing. It retains the existing numeric property ID,
flags, range and live readback and restores the previous physical value via
the established camera edit path. A separate driver-advertised wide dynamic
range or HDR sensor control takes precedence.

The workspace passed 1,334 tests (73 ignored), strict Clippy, and native build.
Six native X11 and Wayland camera workflows completed 142 commands and 78
requests without fixture errors, retained state or physical writes. The new
HDR scenario verified immediate changes, Discard, Save and subsequent
restoration to the saved value. Two disposable CachyOS kernels (7.3.9-2 and
6.18.68-1 LTS) verified the actual UVC backlight control, stale write rejection,
restoration and generated image changes on continuous preview. The Debian
kernel lacked Raw Gadget. The same test passed with generated MX Brio and
Brio 500 IDs; BRIO 4K Stream retained its regular Backlight Compensation
label. REA/Ghidra verified the Windows backlight read/write wrappers in two
bounded slices, while model-specific evidence came from independent camera
measurements and reports. Physical HDR comparison remains open.
[Evidence](research/2026-12-12-camera-image-processing.md#standard-backlight-compensation-as-hdr).

### 2026-12-21 — Verify the disabled surround format update in native CI

The 0.71.0 main-branch native UI workflow did not locate the disabled Update EQ
label after saving a different surround format while playback remained active.
The fixture now verifies the displayed restart guidance, captures the state,
and OCR-locates the label in the button's existing interior. It retains the
click and the exact assertion that no update request is sent. The application
still stops and restarts playback using the newly saved format.

The corrected X11 and Wayland workflows each completed 34 commands and 17
requests, preserving the no-update assertion and the subsequent restart while
an automatic device read was queued. Both removed fixture state without errors
or physical writes.

### 2026-12-21 — Public Logilux 0.71.0 acceptance

All six native package checks, staging, publication and public download
verification passed on the released source commit 1845b0db. Independent
public downloads matched all eight payload checksums and all nine byte
comparisons. The site resolved the four exact package links for 0.71.0.
Four AppImage desktop workflows completed 93 commands and 160 requests
without errors, physical writes or retained fixture state. The AUR recipe
is present; registry publication was skipped. The independent main-branch
surround-format OCR failure is addressed by the follow-up fixture above.
[Acceptance](research/2026-12-21-0.71.0-release-acceptance.md).

### 2026-12-21 — Integrate the 0.72.0 candidate

The candidate integrates the stacked receiver catalogue, guarded modern
slot removal and protocol routing, guarded onboard G-SHIFT writes, extended
receiver endpoint discovery, Lua bank changes, camera HDR mapping and both
native OCR fixes. The 0.71.0 release acceptance and G522 fixture fixes from
main are preserved. The package and lockfile versions advance to 0.72.0,
with IPC 59 and the existing 0.71.0 publication request.

Review identified a stale M-key status after a failed, unsent selection.
Explicitly selecting the previously acknowledged bank now reports success
without another indicator command. The new journal contention check failed
on the unchanged logic and passed on actual guest hidraw on CachyOS, Debian,
Ubuntu 24.04 and Ubuntu 22.04. Each full gaming-key fixture also verified
lost-reply recovery and receiver identity.

The integrated workspace passed 1,334 tests (73 ignored integration
contracts), strict Clippy, native build, formatter and workflow lint. Six
exact 0.72.0 native X11/Wayland receiver-catalogue, playback restart and HDR
workflows completed 148 commands and 82 requests without errors, retained
state or physical writes. Published release gates for the integrated candidate
remain pending.

### 2026-12-21 — Retire uncertain modern removal command IDs

Review found that a delayed same-slot function 4 acknowledgement could be
accepted by a later attempt using the default software ID. The service now
uses the existing connection-bound HID++ journal to reserve an ID before
opening the removal command handle and retire an uncertain reply. The receiver
transaction also waits for the matching slot echo. Explicit retry requires a
new verified approval and an available ID; a reconnect clears the physical
connection's old reply state.

The expanded ordinary-user fixture reproduced the false acknowledgement on
unchanged logic, including across a service restart. The corrected build
rejected two uncertain attempts (the second received only the earlier reply)
and acknowledged the third exact response using distinct software IDs. The
full fixture passed on CachyOS, Debian and Ubuntu 24.04 and 22.04 for both
uncatalogued and overlapping modern receiver IDs. The workspace passed 1,334
tests (73 ignored integration contracts), strict Clippy and native build.
Four native X11 and Wayland removal and changed-inventory workflows completed
78 commands and 63 requests without fixture errors, retained state or physical
writes.
[Evidence](research/2026-12-21-modern-lightspeed-receiver-info.md#selected-slot-removal).

### 2026-12-21 — Normalize modern pairing target actions

The pinned reference's peripheral metadata supplies 21 exact existing
catalogue models with LS2 or LSX pairing families and one of three physical
pairing actions. Logilux shows the model-specific action near the top of the
Catalogue details and on the connected Device page. Family search includes
the target models. The Catalogue retains all 160 existing identities.

The embedded pairing protocol descriptor and REA/Ghidra verify that native
method 1 Standard selects the AccessoryBus normal open operation and method
3 Dual selects its LS2 open operation. Eleven selected instructions in two
bounded slices establish the dispatch and lock-change report selector. This
supports future receiver-window operations; a model family alone does not
establish full receiver compatibility or the stored-pairing state.

The workspace passed 1,335 tests (73 ignored), strict Clippy, native build,
formatter and workflow lint. The final two native X11 and Wayland workflows
completed 46 commands and 16 requests without errors, retained state or
physical writes. The initial workflow revealed that long USB identity lists
could hide the action below the fold; the final layout places it above them.
[Evidence](research/2026-12-21-modern-lightspeed-receiver-info.md#pairing-target-metadata-and-method-selection).

### Preview resolution selection (2026-12-21)

Added the camera-advertised resolution menu, read-only inventory through IPC 62,
exact native negotiation and per-camera selection. A live size change releases
its previous capture and starts a fresh owned session. Two isolated UVC kernel
guests verified both advertised sizes, rejection of an unavailable size and
restoration of the original format and rate. Native generated video verified
that the picture follows the explicit selection. Physical resolution and
user-selected frame-rate acceptance remain open.
[Evidence](research/2026-12-21-camera-preview-resolution.md).

### Preview frame-rate selection (2026-12-21)

Added size-specific driver interval inventory and exact rate selection through
IPC 63. Rate preferences survive reopening; switching resolution resets to
Auto. Changing rate during preview retires and restarts the owned capture.
Generated UVC verified exact driver rate readback, unsupported-rate rejection
and restoration. Native desktop acceptance exercises live changes, rate
availability by size and persistent preferences.
[Evidence](research/2026-12-21-camera-preview-frame-rate.md).

### Public 0.73.0 delivery (2026-12-21)

The stable release passed all six distribution/package targets and public
verification. Independent download and comparison verified all nine files
and the exact source tag. The product page links select all four current
package assets. Three privately generated released-AppImage desktop flows
completed 82 commands and 72 service requests without physical writes or
retained state. [Evidence](research/2026-12-21-0.73.0-release-acceptance.md).

### Compact BRIO and Show Mode hosted fixture corrections

The 0.74 development stack's hosted desktop checks exposed two fixture timing
and viewport assumptions. Compact BRIO now verifies that scrolling exposes a
lower image or exposure control while the preview and Refresh remain visible.
The Show Mode fixture waits for the actual verified write response before
injecting the conflicting external orientation, and waits for a new automatic
read response containing that orientation before checking the rendered warning.
This preserves the existing requirement for conflict-aware Discard and avoids
racing the slower hosted OCR capture. Both corrected flows passed on private
X11 and Wayland with no physical writes or retained private state.

### Verified onboard user-profile selection (2026-12-21)

Added the existing HID++ onboard-memory workflow for selecting a different
positively flagged user slot while onboard control is active. The observed
backup, original address and identity fence the runtime setter, which is
verified before reporting success. Device controls and the backup refresh
on success. Five kernel hidraw guests exercised selection and restoration
through the service, and verified the existing flash transaction independently.
Native X11 and Wayland exercised selection success, failure and retry.
[Evidence](research/2026-12-21-onboard-profile-selection.md).

### Stored onboard sensitivity and polling (2026-12-21)

Added the verified format-7 PRO X Superlight 2 DPI-stage and separate polling
rate layout to the existing onboard profile editor. A combined draft retains
G-SHIFT and sensitivity changes in one sector transaction and verifies the
entire readback, with the established disabled/unselected wired-slot and
reconnect guards. Five generated kernel checks verified combined changes and
restoration through the real hidraw service path.
[Evidence](research/2026-12-21-onboard-sensitivity.md).


### G203/G102 LIGHTSYNC onboard memory (2026-12-21)

Added the exact direct USB `046d:c092` single-slot format-4 geometry to the
guarded onboard editor. The existing active-slot transaction can change a
recognized name, scalar sensitivity and G-SHIFT records while the device reports
onboard mode. The captured sector and directory are replayed unchanged before
editing and the full original bytes are restored in the unit fixture.
[Evidence](research/2026-12-21-onboard-g203-lightsync.md).


### Original PRO X SUPERLIGHT onboard memory (2026-12-21)

Added the original PRO X SUPERLIGHT `046d:c094` direct USB identity and its
captured five-slot format-4 layout to the guarded onboard editor. The saved
factory sector verifies the scalar DPI/rate parser and five button records.
The existing combined name, sensitivity, G-SHIFT, selection and directory
transactions are available when the live direct endpoint and geometry match.
[Evidence](research/2026-12-21-onboard-pro-x-superlight.md).


### Active onboard write review (2026-12-21)

An unconfirmed current-slot write now retires any prior live HID++ values and
verification proof and schedules a read-only refresh. The service’s reconnect
reservation remains in effect. The guest exercises active macro ownership,
diversion recovery, script routing and pending native mapping recovery with
real service requests, checking that blocked enabled/active writes retain the
approval and that disabled-slot writes still complete and restore.
[Evidence](research/2026-12-21-onboard-active-write-review.md).


### Integrated onboard identity and recovery review (2026-12-21)

The direct wired flash approval now checks the actual USB parent vendor and
product in addition to the HID identity and exact advertised layout. The
current-slot recovery page retains the connection-bound read/copy controls if
automatic device refresh fails or returns no onboard mode.

### Measured surround LFE response (2026-12-21)

Repeated isolated native tone measurements established a strong low-bass
response and narrower attenuation near 140 Hz for the PRO X 2 render component.
Replaced the independent one-pole LFE path with a centered cascade of standard
biquads fitted to aggregate amplitudes. Both 5.1 and 7.1 share the response and
speaker levels continue to apply before rendering. An updated direct policy
marker and LADSPA labels identify the new renderer on upgrade.
[Evidence](research/2026-12-21-surround-lfe-response.md).


### 0.75.0 public release acceptance (2026-12-21)

Published the exact tested source and independently verified all nine public
files and the public tag. The extracted AppImage completed four private
onboard-memory desktop workflows with 109 commands and 73 service requests.
[Evidence](research/2026-12-21-0.75.0-release-acceptance.md).


### Measured surround speaker voicing (2026-12-21)

Three isolated native tone matrices measure the five non-LFE speaker groups.
Two broad standard peaking filters and one broadband gain per group improve
aggregate energy agreement while preserving the original public ear responses.
Separate validation tones confirm improvement on all five groups. Existing
room multipliers and independent speaker levels remain in the same mix.
[Evidence](research/2026-12-21-surround-speaker-voicing.md).

### HID++ LIGHTSYNC effect parameters (2026-12-21)

Added the saturation and direction fields already represented by saved
Lighting settings to the shared and per-zone HID++ editors and compatible
RAM effect encoders. Legacy Cycle zones still support full saturation; reduced
saturation requires an advertised saturated Cycle variant. All selected zones
are checked before the first write.
[Evidence](research/2026-12-21-hidpp-lighting-parameters.md).

### Surround renderer policy compatibility (2026-12-21)

Give the calibrated speaker renderer its own in-place policy marker and
LADSPA labels. An older loaded policy cannot claim the new renderer. Cover
previous-policy automatic fallback as a private service case in the release
audio workflow.
[Voicing verification](research/2026-12-21-surround-speaker-voicing.md).

### Parallel device compatibility checks (2026-12-21)

Separate the device controls, onboard profile and assignment desktop
workflows into independent hosted jobs that verify the same compiled native
QA artifact. The existing device and aggregate Linux status checks still
require all of the original tests. This reduces the serial critical path as
more compatibility cases are added.
