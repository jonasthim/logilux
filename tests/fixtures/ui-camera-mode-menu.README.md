# Camera menu OCR regression fixture

This is generated video, fabricated devices and private profiles from native
Wayland CI, not a physical camera or user screen. Source commit
`b69e3f322587a54526957682115d020c124bbd7c`, Rust CI run
[48547002982](https://github.com/jonasthim/logilux/actions/runs/48547002982),
`camera-live-modes-wayland/click-target.png`.

The automatic-exposure menu is open and Manual Mode is visible. Full-page
Tesseract segmentation merges its row with the underlying controls; sparse-text
segmentation recognizes the exact target. `test_native_text.py` requires the exact
words and coordinates within the visible menu item. This adds an OCR fallback,
without weakening hardware-state, operation-count or cleanup assertions.

SHA256: `5f38b03c88fbcfd65d0fba3f189f0becb3f132e779aadd3a1c2b5feb8d1acc4f`.
