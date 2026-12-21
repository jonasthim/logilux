# G HUB active onboard profile write reference

REA and Ghidra 12.1.4 analyzed bounded immutable slices of the acquired G HUB
agent, SHA-256
`fee879d9c091fd0d585e68dbb1b044ec9c35d3805b7e82978eda33cfa4bac9fc`.
The native diagnostic strings and executable references identify the
following functions.

| Function | Entry address | Slice SHA-256 |
| --- | --- | --- |
| `get_cached_active_profile_id` | `0x1422d95d0` | `f94b2d6fbe2ab5ff98535b321bb5abea750237a4bca1670c9451514cd1e8f075` |
| `set_cached_active_profile_header` | `0x1422de210` | `6f6d146fd57e8f476cb338f17ad92f194689176d020b2bb3fbca8e387125f127` |
| `write_profile_header_to_device` | `0x1422e0560` | `8b773cb35b91baa13f9efbbca1e5820d133fe5b544f04b66694b25ce64912c12` |
| Sector writer | `0x1422e0e20` | `f216b90f340f1c2437c43af378c88895e66ef9b8cc9f74eaa7c8992112482a67` |

The cached-active setter calls the active-ID getter at `0x1422de559`, looks up
that ID in the cached profile records, and calls the profile-header writer at
`0x1422de5bb`. The call's return value is checked before updating the cached
record. The header writer calls its checksum routine and stores the resulting
high and low bytes at the end of the sector. It converts the profile ID and
calls the sector-writing helper at `0x1422e0bdd`.

The helper validates the size before its first virtual call at `0x1422e0e5a`.
It allocates 16-byte chunks, initializes them from the all-`ff` constant at
`0x14434cf90`, copies at most 16 bytes per iteration and calls the chunk
writer at `0x1422e0ee6`. After the loop it calls the final virtual operation
at `0x1422e0f3d`. This matches the already implemented HID++ 0x8100 sector
write sequence.

| Observed native instruction | REA evidence |
| --- | --- |
| Active-ID lookup at `0x1422de559` | `ev_9625aea0fa1b9f9a162259ce45f78c39ce4d4853040048a87fe925b76a16e50c` |
| Active header write call at `0x1422de5bb` | `ev_49309dfb8f0ab40a954c089e014efc1c2a5571257dacc2e6a22c10fba6afddcf` |
| Sector write call at `0x1422e0bdd` | `ev_a3470e0ba7b422aa0c4fe60ffe10b4747a1b2421c183f7d988cf18064c083cc5` |
| Initial virtual call at `0x1422e0e5a` | `ev_407e9b33bfcc43fa8dcb3b7f14c43feb232c840ed834d3ddaea22356727bb8d9` |
| 16-byte loop bound at `0x1422e0ec0` | `ev_476b78cc8d8d1f6c98292610f11135fe4a7083a530f862355d4db09296025eb6` |
| Chunk virtual call at `0x1422e0ee6` | `ev_37fd0481076cb6fe3414a762d9b564a87bc70acf41f045c104d7e1323bb1f139` |
| Final virtual call at `0x1422e0f3d` | `ev_b8ee6110787e164681bc018f2b1e13d8a8902fbf7186cdf6a2eee52af87e2b7d` |

The independent OpenMouse driver likewise resolves the current profile sector
when no explicit target is provided and writes changed settings together in a
single sector transaction, followed by full-sector readback.
[Independent active-profile implementation](https://github.com/OpenMouse-Project/mouse-protocol/blob/95f7226c16b68b509493c32992392b0ca5f9730a/src/drivers/logitech/hidpp.ts#L1714-L1940).

These observations establish that G HUB supports writing the active profile
through the ordinary sector-writing path. Logilux currently restricts its
mutations to verified disabled and unselected slots. The active-profile
workflow still needs implementation, connection and selection validation,
explicit confirmation, full-sector and directory readback, failure recovery,
and physical acceptance. The native evidence does not establish when each
mouse adopts the changed sector into its running settings.
