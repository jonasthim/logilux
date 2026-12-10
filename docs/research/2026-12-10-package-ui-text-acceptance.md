# Package smoke-test label matching

Release-package run `48472363646`, job `148899509526`, fails on the Ubuntu
22.04 installed-app smoke test at head `8cc3f6a`. Rust/build/private-audio steps
passed. The OCR result contains `Signalcleanup`, while the literal assertion
requires `Signal cleanup`. The captured OCR also identifies Noise gate and
Limiter controls on the expected cleanup page. This is a label segmentation
mismatch, not evidence that the controls are absent.

The five-command [release fixture](../../tests/release_ui.jsonl) now locates and
clicks **Signal cleanup** with the existing exact OCR target matcher, replacing
the fixed-coordinate click. That matcher ignores whitespace segmentation and
case when explicitly requested, while requiring the complete label on one OCR
line. Existing tests reject extra suffixes, wrong case without opt-in and
cross-line targets. The following page assertion still requires both Noise gate
and Limiter. The label is therefore verified by the click target itself; its
redundant literal-space assertion is removed.

The recorded `Signalcleanup` text reproduces the old literal assertion's failure
and matches the exact target helper; `Signalcleanupelse` does not match. All
three existing matcher unit tests pass. Actual five-command source desktop
flows pass on private X11 and Weston Wayland, with no writes/errors and removed
state.

The failed run's `logilux-packaging-debug` artifact (ID `16366841615`) was
downloaded for a concrete packaged check. Its built 0.12.0 `.deb` and AppImage
then pass the original Ubuntu 22.04 block from `validate-packages.sh` in a
disposable container using the corrected fixture. This covers native/AppImage
GUI checks, existing-policy repair cancellation, retained executable/helper
lifetime, package removal, missing-policy cancellation and portable policy
installation/mask checks. Artifact executable modes were restored locally after
download; payload bytes were unchanged. No host package, policy, audio or user
state was changed.

The two Rust runs at `8cc3f6a` (`48472247006`, `48472363610`) passed. The package
failure remains a recorded failure; final-head CI must run after this fixture
correction. Product Rust, Cargo files and workflows are unchanged from the
reviewed implementation. No additional whole-component review was dispatched.

Retained evidence: `.analysis/gating-package-8cc-failure.log`,
`target/gating-package-failure-8cc`, `target/gating-package-ui-{x11,wayland}` and
`target/gating-package-ubuntu22-validation.log`. The private container and its
state were removed after successful completion.
