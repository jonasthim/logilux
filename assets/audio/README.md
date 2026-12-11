# SADIE II D2 filters

`sadie-ii-d2-48k.f32le` contains nine horizontal, binaural impulse responses
from the SADIE II database. The source is Copyright 2018, University of
York, under Apache-2.0. See the [third-party notices](../../THIRD_PARTY_NOTICES.md)
and [dataset release](https://zenodo.org/records/12092466).

The input is `D2_48K_24bit_256tap_FIR_SOFA.sofa` from the D2 HRIR archive.
Its SHA-256 is `bb4f3d4126e686f438c4dcd8c11541e62393c0d90db1da6f17d1dd13d01c8ef7`.
The selected rows correspond to azimuths +30, −30, 0, +110, −110, +90,
−90, +150 and −150 degrees. The corresponding left and right receivers
each retain 256 taps at 48 kHz. The checked-in subset omits metadata and
unselected rows and converts the SOFA coefficients to little-endian binary32.

From the directory containing the source SOFA, use HDF5's `h5dump` and
Python to reproduce the bank.

```sh
h5dump -d Data.IR -b LE -o d2-taps.f64le D2_48K_24bit_256tap_FIR_SOFA.sofa
python3 - <<'PY'
from pathlib import Path
from struct import pack, unpack_from

source = Path("d2-taps.f64le").read_bytes()
row_size = 2 * 256
rows = (760, 8064, 12, 2701, 6122, 2211, 6611, 3664, 5160)
Path("sadie-ii-d2-48k.f32le").write_bytes(b"".join(
    pack("<512f", *unpack_from("<512d", source, row * row_size * 8))
    for row in rows
))
PY
sha256sum sadie-ii-d2-48k.f32le
```

The expected SHA-256 is
`68e4f6c5ce0b0249cbf5c778c1f471836a0ac33e0aa57c76eaae8201e86e7d44`.
