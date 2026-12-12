# LIGHTSPEED pairing reference

G HUB uses receiver-specific compatibility lists for replacement receivers
and for pairing a second device to a keyboard receiver. Logitech publishes
the supported products for the two-device workflow.
[Device pairing tool](https://support.logi.com/hc/en-gb/articles/4410826049303-Using-the-Device-Pairing-Tool-in-G-HUB)
· [Two-device pairing compatibility](https://support.logi.com/hc/en-gb/articles/7707694960663-Connect-two-LIGHTSPEED-devices-to-one-receiver-using-the-Device-Pairing-Tool).

## Windows reference

Static inspection of `lghub_agent.exe` from G HUB 2026.8.1032159 located a
dedicated HID++ feature factory for LIGHTSPEED pairing. The executable's
SHA-256 is `fee879d9c091fd0d585e68dbb1b044ec9c35d3805b7e82978eda33cfa4bac9fc`.
The preferred image base is `0x140000000`. The table uses image-relative
addresses so the findings can be checked against the matching binary.

The registration at `0x8a5530` binds feature ID `0x1894` to the factory at
`0x1f47230`. Its constructor installs the pairing interface table at
`0x417de08`. Runtime type names and the reply checks distinguish these
operations.

| Function | Operation | Entry RVA | Observed boundary |
|---|---|---|---|
| 0 | Read capabilities | `0x1f3e2f0` | At least one payload byte |
| 1 | Read receiver information | `0x1f3e520` | Request has no payload |
| 2 | Open the pairing window | `0x1f3e750` | Separate completion parser |
| 3 | Close the pairing window | `0x1f3ea80` | Separate completion path |
| 4 | Remove a pairing | `0x1f3ed50` | Separate completion parser |
| 5 | Read the paired device name | `0x1f3efb0` | At least 16 payload bytes, with matching slot in byte 0 |
| 6 | Read paired device information | `0x1f3f210` | At least 13 payload bytes, with matching slot in byte 0 |
| 7 | Read extended pairing information | `0x1f3f470` | At least 10 payload bytes, with matching slot in byte 0 |

The handlers that verify the slot for functions 5, 6 and 7 begin at
`0x1f450a0`, `0x1f45350` and `0x1f44ed0` respectively. The lock-change event
handler at `0x1f3e0f0` checks for three payload bytes. These observations
come from the executable's dispatch and reply-handling paths.

## Linux implementation boundary

Solaar uses a separate HID++1 receiver-register path for the LIGHTSPEED
receivers in its USB table. The choice of protocol therefore needs to come
from the selected receiver's supported interface. The feature method names
establish which operations to trace. Verified product/slot eligibility, the
empty-slot response, pairing completion and cancellation still need receiver
reports for a write-capable workflow.
[Solaar receiver table](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/base_usb.py#L171-L178)
· [Solaar receiver register implementation](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/receiver.py#L331-L347)
· [Solaar LIGHTSPEED receiver class](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/receiver.py#L545-L554).

The connected equipment for this inspection was a StreamCam and a PRO X 2
audio receiver. Pairing traffic and physical acceptance remain open.
