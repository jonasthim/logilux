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
and increasing the near-ear response. The stereo modes need independent
implementation and stereo route verification. No physical listening or
real Windows device-property editing was performed in this increment.

REA receipt SHA-256 values:

- Mode table: `3a191bf06e457a13ae536bb12acc2668ff36265a7f026f5207522a4452c39389`
- Property reader: `7b0a79ab9127d05f14f7e92d60d64e15178b11ed664fde174aa7e8cd600debe7`
- Event handler: `9491b86858bb5e931cb77e42215230760bf36bcda0439f5eee22b1756de34506`
- Streams configuration: `71dac84a83fb50d53c6145379517072706d7c1e98bbe5dac9df938f6665ecde1`
