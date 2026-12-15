# Protocol and artifact provenance

The product is original Rust. Reverse-engineering inputs and vendor artifacts remain under ignored `.analysis/`; no installer, vendor program, artwork, encrypted resource or JavaScript bundle is distributed.

## Vendor surface and catalogue

Input installer SHA256474e331fd69c62b04af1aaa931d2d22e82707de96400ee2dd8eae4be3ddd2695. Public release metadata identifies G HUB2026.8.1032159/build894860. The core depot SHA2566965e7fcd44fcbfff5c9919fd67e26ae5830857d85b4fee49a0b9b6ab33893c6 contained511 regular files. App ASAR SHA256b0fba6acecfb5206cb8951006a1d01b1b1855bc10be7471e76c6e7b39d50157d; UI bundle SHA25697aa2cc230b39c75b0248b79907be067bbac3ffb65a81309cfc79a69b20b563b.

REA CLI6.7.0 analyzed desktop IPC boundaries (evidence ev_2df64d6fb1b1f3013c721962b7a7a912898db5229a8686a3d9ac3ed1db42c3a4). Two full UI analysis attempts exhausted their heaps; those failures are retained and are not semantic evidence. A separate inert Babel AST projection recovered route/slice/feature facts without executing vendor JavaScript (local_ui_83e3fbbf331ee1fd45ed8ff88bd44e13fe3fe2cb006a11886ba87ff21133caa2).

Public-key capsule decoding verified plaintext SHA256 before JSON parsing:54 decoded files plus13 plain definitions yielded150 unique model records. Twelve encrypted files lacked matching public keys and were left unresolved. `data/device-catalog.json` contains normalized functional identifiers, USB IDs, names, categories and capability names with source provenance. It does not contain proprietary implementations.

The Catalogue can also match documented product names. The BRIO 4K Stream
Edition search alias resolves to the existing model identified by USB ID
`046d:086b`. [Logitech product specifications](https://support.logi.com/hc/en-001/articles/360023463373-BRIO-4K-Stream-Edition-Technical-Specifications).

## Centurion / PRO X2

Pinned references: [HeadsetControl4303f5744de9cbeaee87c5ba85e8f37968865b5a](https://github.com/Sapd/HeadsetControl/tree/4303f5744de9cbeaee87c5ba85e8f37968865b5a), [Solaar e7304c4c451cc9bb4f206a914844525e67856a28](https://github.com/pwr-Solaar/Solaar/tree/e7304c4c451cc9bb4f206a914844525e67856a28), [Logitech cpg-docs f9107a4e3190d798f9be8c5d596f255f5e5741d2](https://github.com/Logitech/cpg-docs/tree/f9107a4e3190d798f9be8c5d596f255f5e5741d2).

Native HID interface046d:0af7 uses64-byte report51 and discovered bridge/feature indices. Requests match complete feature/function/software ID; a bridge transport ACK is not setting success. A failed transaction invalidates its session, preventing delayed identical discovery replies from being reused for later writes. Reopening creates a fresh hidraw client queue.

Hardware getter observations: battery74%, sidetone100%, sleep14minutes at the initial read. EQ0636version1 exposes5bands:80/240/750/2200/6600Hz, rawQ2, gains7/4/0/3/6. These are historical observations, not defaults. Read-only comparison confirmed that requests with selector `0x00` returned
prefix `0x80` and requests with selector `0x80` returned prefix `0x00` on this
receiver. The five band values were identical. The driver uses the normal
G HUB route's `0x80` getter for the live snapshot and write verification.

Onboard EQ preserves observed frequency/Q and uses the public reference math (Qraw2 asQ2.0), coefficient headroom1.19, dual48kHz/16kHz sections and swapped16-bit-word fixed-point serialization. Physical Q and opaque header semantics remain unverified. Setter slot00 only; flash80 is not exposed. Full flat/shooter payloads were independently evaluated in pinned C++/Python reference implementations before the Rust encoder and retained as literal test fixtures. Those implementations may share upstream derivation, so agreement checks translation/serialization, not independently established vendor behavior.

Flat253-byte binary SHA256 ec148110f0f53baf59ab3944f4a394d36956ee0750492c6528e6402af171f575; shooter0ad43ccfb573427c059af4201ac14b65a4283301e41611c1ebcfcb4ce9607028. No golden setter frames were transmitted. No headset settings were changed during QA.

A receiver-level error includes the bridge index and SendFragment function
with the transaction software ID. A matching rejection permits one direct
receiver status read within the original request deadline. A confirmed zero
headset count reports a disconnect. An unanswered, incomplete or connected
status leaves the original receiver error. The failed session closes to
further headset operations. Other bridges, functions and software IDs are ignored. [PRO X 2 transaction evidence](2026-12-11-pro-x2-eq-transactions.md).

## Camera / input

StreamCam046d:0893 advertises17 controls on capture node video0; metadata-only video1 is excluded. Read-only inspection verified actual driver ranges (including pan/tilt±36000 step3600 and exposure menu holes). Kernel flags govern writable state; metadata flag1000 is not read-only. No capture or setting writes performed during QA.

The native V4L2 ABI is Linux x86-64. [Linux uinput documentation](https://docs.kernel.org/input/uinput.html) describes asynchronous userspace device discovery. The macro output is retained between successful runs, with a cancellable1-second first-use grace; errors/panics destroy its worker-owned handle as a release fallback. Grace time does not prove a specific compositor has opened it. Actual compositor input acceptance remains pending.
