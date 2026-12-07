# G HUB installer reconnaissance — 2026-12-07

Scope: supplied installer and its embedded setup program only. This is not a completed application reverse-engineering report.

## Artifact identities

| Artifact | Bytes | SHA-256 |
| --- | ---: | --- |
| lghub_installer(1).exe | 71348656 | 474e331fd69c62b04af1aaa931d2d22e82707de96400ee2dd8eae4be3ddd2695 |
| .analysis/vendor/lghub_setup.exe | 70836656 | a9fdbca81600ae4894de56b1b6050605e7e70070a1da3471fd5d56716a5c80cb |

Outer version resource reported 2026.8.1032159. Embedded managed assembly version is 2026.8.2159.0. These are installer observations; the application release payload still needs pinning.

## Evidence ledger

- `ev_94ee266977b70503e8ff0075ecb342785321faf75d818c083c38b21652b24c4e`: REA inspect_artifact identifies the original as PE. Its generic graph has one node and no child container entries; that limitation does not prove there are no embedded PE resources.
- `ev_fac8de7a3eb5c3c1fdd64e522f9093e8de0de55eacb90f031224336ef461ee13`: REA inspect_pe_resources, max_file_bytes=83886080, locates RT_RCDATA type 10/name 101/language 1033 at offset 497068 for 70836656 bytes, with the embedded SHA-256 above. Extraction used this range and verified this hash before writing.
- `ev_a7258d060306554be8bb0c5350208c7a2798ada8ef03183bc37bba4342604591`: REA inspect_managed_artifact identifies .NET Framework 4.7.2 CIL, x86-64, MVID 6aa618cf-c05b-48a5-9d77-956682d7c44c. Metadata inspection is static; no CLR target execution, C# recovery or dependency resolution is established by this record. Complete CLI output was produced, but was not retained as a canonical Evidence JSON file; these IDs and excerpts are an investigation log, not a portable Evidence bundle.
- `ev_d3a5ca477b0bdb6418f6ae9c5c81ba353bf7907920e9857ac381da97544a98c2`: REA inspect_managed_members selected Logi.Core, Logi.Engine and Logi.Params. Type tokens are 0x02000027, 0x02000033 and 0x0200005f respectively. Observed literals include logi_installer_shared.dll and native entry points check_for_updates, download_updates, update and set_pipeline_configuration. Selected string coverage is partial, not assembly-wide behavioral proof.

ILSpy 11.0.0.9375 independently recovered Logi.Core and Logi.Params. Core embeds/extracts logi_installer_shared.dll, logi_codecs_shared.dll and logi_crashpad_handler.exe; it verifies extracted resource hashes before LoadLibraryExW. This code has not been executed.

A string scan found public pipeline URL candidates https://updates.ghub.logitechg.com, https://pipeline.logitech.io and channel-like strings public/ghub14. Strings alone do not prove an exact request path or live endpoint. Web retrieval of the update root and /current.json was unsuccessful; no application payload was downloaded.

## Host observations

Sysfs reports PRO X 2 LIGHTSPEED 046d:0af7 and StreamCam 046d:0893. The current sandbox exposes no /dev/hidraw nodes. No HID, pairing, firmware, audio-routing, or host-service changes were made.

## Next evidence required

1. Extract/inspect the native installer component and trace the exact public payload metadata request.
2. Acquire and pin the corresponding full G HUB application payload.
3. Inventory frontend/backend boundaries, device models, settings schemas and shipped feature definitions with REA.
4. Recover exact hardware and DSP contracts, using an owned Windows reference environment for the gaps static analysis cannot close.
