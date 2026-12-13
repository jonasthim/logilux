# Extended DPI range pages

HID++ feature `0x2202`, function 2, echoes the sensor, axis and page number
before a 13-byte range payload. A 16-bit range word can span two replies.
Logilux joins the payloads in sequence, validates each echo and requires a
terminator within the protocol’s 256-page address range. The existing DPI parser expands the resulting
stream. On a two-axis mouse, the existing setting still checks each axis
before writing and reads back both values after the write.
[Protocol reference](https://openlogi.org/hidpp/features/x2202-extended-adjustable-dpi#get-sensor-dpi-ranges-fn-2) and [Solaar’s page iteration](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/settings_templates.py#L1035-L1040).

The extended setter reuses the reported lift-off distance. The High value
is encoded as 3, which the previous implementation rejected. A published
PRO X Superlight 2 report describes this read failure and confirms write
and readback of the same raw value on that model.
[Device report](https://github.com/pwr-Solaar/Solaar/issues/3372).

```sh
cargo test --locked --no-default-features --test hidpp_controls
```

The generated replies exercise a split range endpoint, a write validated on
both axes with lift-off distance 3, a mismatched reply, 105 discrete settings across 17 pages, and a missing
terminator across all 256 pages. The failure cases reach zero setters. Physical mouse verification remains open.
