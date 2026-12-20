# PRO X 2 room and stereo mode reference

The retained PRO X 2 render component (SHA-256
`c56348dc9857f35385808c0208e4c0a62b32adaa56baae7e3487a65c77894d0b`)
contains the room and stereo option names. A read-only REA/Ghidra 12.1.4
session inspected the mode-name table at `0x180048ea0`, event handler at
`0x1800525b0`, stream configuration at `0x1800531c0` and property reader at
`0x18005e0d0`. The table keys correspond to the integer room and stereo
selectors. The property reader passes the integer Windows settings through,
defaulting the room to 1 and stereo to 0; the stream configuration selects
the corresponding value for its channel count.

| Room selector | Name | Stereo selector | Name |
| ---: | --- | ---: | --- |
| 0 | Entertainment | 0 | Off |
| 1 | Gaming | 1 | Super Stereo Front |
| 2 | Sports | 2 | Super Stereo Wide |
| | | 3 | Traditional |

The configuration descriptor separately numbers the published HX2E room
choices 11–13 and stereo choices 11–14. These are configuration-level
enumerations and differ from the internal renderer selector numbering.
[Logitech's public control description](https://support.logi.com/hc/en-gb/articles/13086293456151-How-to-customize-surround-sound-with-Logitech-G-HUB).

The previous [render reference](2026-12-11-pro-x2-spatial-reference.md)
tested every channel at the default selector and only the first channel
for alternative selectors. The new isolated Wine matrix exercises every
input slot in all four stereo and three multichannel modes, with fresh
renderers, 256-frame blocks, 48 kHz, and two impulse amplitudes (0.25
and 0.125). Both 100-case runs produced identical receipts and every
buffer guard remained intact. The sandboxes had no hardware, audio server
or network access.

SHA-256 of both matrix receipts:
`fb7e1e3e50567d827f35f7e82f5c7ca6f8a29883e6dcb2b3b5c49e9860b4cf96`.

The following amplitude ratios are square roots of summed two-ear impulse
energy ratios, with left/right counterparts grouped and Gaming as the
reference. They describe the measured channel balance, without recovering
the vendor impulse response or copying its DSP coefficients.

| Original input | Entertainment 5.1 | Entertainment 7.1 | Sports vs Gaming (both layouts) |
| --- | ---: | ---: | ---: |
| Front pair | 0.795 | 0.795 | 1 |
| Center | 0.795 | 0.795 | 1.526 |
| LFE | 1 | 1 | 1 |
| Rear pair | 1.467 | 1.484 | 1 |
| Side pair | — | 1.438 | 1 |

Gaming and Sports produce matching output-word fingerprints for each
input except the center in both 5.1 and 7.1. The Sports center has
higher energy and more even ear balance. Entertainment has a different
front/rear balance. These measured relative amplitudes can inform an
independent room implementation using the existing SADIE renderer; they
are not proof of full room impulse response or physical acoustic equivalence.

For stereo, Off has no opposite-ear response in these impulses, Front and
Wide both produce clear cross-ear signal with different relative energy,
and Traditional produces very little cross-ear signal while coloring
and increasing the near-ear response. These impulse measurements established the
initial target for independent stereo implementation and route verification. No physical listening or
real Windows device-property editing was performed in this increment.

REA receipt SHA-256 values:

- Mode table: `3a191bf06e457a13ae536bb12acc2668ff36265a7f026f5207522a4452c39389`
- Property reader: `7b0a79ab9127d05f14f7e92d60d64e15178b11ed664fde174aa7e8cd600debe7`
- Event handler: `9491b86858bb5e931cb77e42215230760bf36bcda0439f5eee22b1756de34506`
- Streams configuration: `71dac84a83fb50d53c6145379517072706d7c1e98bbe5dac9df938f6665ecde1`

## Independent room integration

Logilux retains the existing SADIE renderer as Gaming and derives symmetric
Entertainment and Sports input weights from the measured ratios above,
rounded to three decimals. The listener still controls each speaker's
individual level independently. The renderer applies the product of those
two gains before binaural convolution and the LFE filter. Stereo playback
keeps its existing behavior, and room choice is stored even when a stereo
format is selected. The linked profile and manual Update flows carry room
choice, speaker levels and EQ as one mix.

The direct WirePlumber graph includes a separate numeric room port whose
readback participates in revision confirmation. The new marker and LADSPA
labels distinguish the room-aware policy from the preceding speaker-level
policy. The export path uses the same Rust renderer.

The workspace passed 1,251 tests (71 ignored), formatting and strict Clippy.
The room impulse fixture verifies the input-weight ratios in both layouts,
including unity Gaming and a muted center in Sports. The profile fixture
checks the default for older data, persistence and rejection of invalid
speaker levels. The LADSPA fixture verifies an independent live room and
level change across all six supported rates.

Six private audio sessions on PipeWire 1.6.12 and WirePlumber 0.5.21 verified
saved Entertainment startup, relative rear and center amplitudes, live Sports
and Gaming updates, unchanged unaffected channels, side-channel 5.1, graph
clock changes, and the previous room and speaker levels after a rejected
update or policy restart. The direct and export tests measure PCM on the
same owned output through the saved revision flow. All six sessions passed
with zero hardware devices, unchanged defaults and owned runtime cleanup.

The follow-up integrated build passed 1,254 workspace tests (71 ignored),
formatting and strict Clippy. The linked-playback fixture measures the center
channel in Gaming, switches to Sports with identical EQ and speaker levels,
and restores Gaming after focus leaves without replacing the export or target.
The 5.1 and 7.1 direct policy-restart fixtures and the graph-rate fixture
measure the Sports center boost with EQ held constant, then verify the applied
center amplitude after recovery. Four isolated sessions passed, including all
six supported graph rates, with unchanged defaults and zero hardware devices.
The previous-profile fixture explicitly checks the room field is absent.

Four native X11 and Weston Wayland room and speaker-level workflows
completed 164 commands and 93 service requests, including profile Save,
Update, and switching to a new format after Stop. All completed without
errors, physical writes or retained fixture state.

![Synthetic headset room selection](../images/surround-room-presets/surround-room-presets.png)

## Stereo presentation frequency measurements

Two fresh isolated reference runs exercised 80 stereo cases each, covering
both input slots, all four selectors and ten single-tone frequencies at
48 kHz. Each 0.1-amplitude signal used 256-frame blocks, with aggregate energy
measured over the final 16,384 frames after settling. Both runs completed
with intact guards and identical receipt SHA-256
`e95a837f02a63c3354c0a488553dce8575fa11eed26e49de7f207ac615f44d46`.
The following near/far amplitude ratios are relative to Off and grouped by
left/right counterpart. No sample arrays or vendor filter coefficients are
included in Logilux.

| Frequency (Hz) | Front near/far | Wide near/far | Traditional near/far |
| ---: | ---: | ---: | ---: |
| 63 | 0.736 / 0.586 | 0.784 / 0.591 | 1.105 / 0.000 |
| 125 | 0.608 / 0.322 | 0.961 / 0.754 | 1.194 / 0.000 |
| 250 | 0.665 / 0.533 | 0.494 / 0.390 | 0.796 / 0.000 |
| 500 | 0.619 / 0.397 | 0.689 / 0.226 | 0.793 / 0.000 |
| 1,000 | 0.681 / 0.398 | 1.140 / 0.636 | 0.768 / 0.000 |
| 2,000 | 1.045 / 0.344 | 0.976 / 0.130 | 0.768 / 0.000 |
| 4,000 | 0.822 / 0.267 | 0.864 / 0.314 | 0.768 / 0.000 |
| 8,000 | 0.592 / 0.102 | 0.412 / 0.065 | 0.768 / 0.000 |
| 12,000 | 1.061 / 0.231 | 0.802 / 0.233 | 0.768 / 0.000 |
| 16,000 | 0.304 / 0.227 | 0.347 / 0.136 | 0.768 / 0.000 |

Traditional's steady-state opposite-ear signal is below the displayed
precision, despite a small nonzero transient in the earlier impulses. The
low-frequency response is elevated relative to its broad high-frequency
attenuation. The independent Rust renderer uses the existing octave EQ with
fitted low-band settings and a 0.768 gain. Front and Wide use the public
SADIE-II ±30° and ±90° speaker positions, respectively, and their separately
fitted near/far gain ratios. These are aggregate measurements and independent
approximations of the presentation controls. Full perceptual equivalence
requires physical listening and additional reference measurements.

The stereo renderer is shared between the two-channel LADSPA effect on the
regular output and the fallback playback processor. The policy marker identifies
the new stereo graph, and its presentation control is included in the live
revision readback and in policy recovery. The multichannel helper keeps its
existing control frame, which contains only the active surround controls.
The direct pipe-sink fixture measures the rendered signal after the physical-output
adapter simulated by PipeWire. The fallback route delivers processed PCM to an
associated null sink, where its monitor verifies Front, Wide, Traditional and
Off. Ubuntu 22.04 PipeWire 0.3.48 ignores the association properties of the
pipe sink; a private container probe confirmed that the null sink preserves
those properties. The corrected fallback test passed on PipeWire 1.6.12.
The direct and fallback tests preserve the running output and target. The
renderer bounds finite overloads in convolution history and active modes,
including transitions from a stable, sample-transparent Off mode. Three
further private regressions confirm the acknowledged stereo mode through a
WirePlumber restart, live multichannel updates, and 5.1 policy recovery. All
five sessions passed with zero hardware devices and unchanged defaults. The final workspace passed 1,259 tests (73 ignored), formatting and strict Clippy. X11 and Wayland completed 76 commands and 43 service requests with no errors, physical writes or retained fixture state.

![Synthetic Stereo presentation selector](../images/stereo-presentation/stereo-presentation.png)
