#!/usr/bin/env python3
"""Bind actual custom runtime/build inputs and packed ELF bytes before publication."""
import argparse
import copy
import importlib.util
import json
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]


class Provenance(unittest.TestCase):
    def record(self, metadata=None, source=None, runtime=None):
        return self.verifier.build_record(runtime or self.runtime,
                                          copy.deepcopy(metadata or self.metadata),
                                          source or self.source)

    def section(self, name):
        # Independent binutils interpretation of the actual ELF fixture.
        for line in subprocess.check_output(['readelf', '-SW', str(self.runtime)], text=True).splitlines():
            match = re.match(r'\s*\[\s*\d+\]\s+(\S+)\s+\S+\s+\S+\s+([0-9a-f]+)\s+([0-9a-f]+)', line)
            if match and match[1] == name:
                return int(match[2], 16), int(match[3], 16)
        self.fail('fixture lacks ELF section ' + name)

    def mutated_image(self, offset, length, accept):
        with tempfile.TemporaryDirectory(prefix='logilux-provenance-image-') as name:
            data = bytearray(self.image.read_bytes())
            for index in range(offset, offset + length):
                data[index] ^= 0x33
            altered = Path(name) / 'changed.AppImage'
            altered.write_bytes(data)
            if accept:
                self.verifier.verify_image(altered, self.record(), self.source)
            else:
                with self.assertRaises(ValueError):
                    self.verifier.verify_image(altered, self.record(), self.source)

    def test_actual_build_and_packed_runtime_validate(self):
        record = self.record()
        self.assertEqual(record['kind'], 'logilux-built-runtime')
        self.assertNotIn('asset_id', record)
        self.verifier.verify_image(self.image, record, self.source)

    def test_modified_raw_runtime_is_rejected(self):
        with tempfile.TemporaryDirectory(prefix='logilux-provenance-runtime-') as name:
            altered = Path(name) / 'runtime'
            altered.write_bytes(self.runtime.read_bytes() + b'changed')
            with self.assertRaises(ValueError):
                self.record(runtime=altered)

    def test_modified_patch_or_declared_source_hash_is_rejected(self):
        with tempfile.TemporaryDirectory(prefix='logilux-provenance-source-') as name:
            source = Path(name) / 'inputs'
            shutil.copytree(self.source, source)
            patch = source / 'runtime.patch'
            patch.write_bytes(patch.read_bytes() + b'\nchanged\n')
            with self.assertRaises(ValueError):
                self.record(source=source)
        metadata = copy.deepcopy(self.metadata)
        metadata['source_inputs']['runtime.patch'] = '0' * 64
        with self.assertRaises(ValueError):
            self.record(metadata=metadata)

    def test_custom_build_cannot_claim_official_binary_asset_identity(self):
        metadata = copy.deepcopy(self.metadata)
        metadata['asset_id'] = 657374641
        with self.assertRaises(ValueError):
            self.record(metadata=metadata)
        record = self.record()
        record['asset_id'] = 657374641
        with self.assertRaises(ValueError):
            self.verifier.verify_image(self.image, record, self.source)

    def test_declared_build_digest_must_match_actual_runtime(self):
        metadata = copy.deepcopy(self.metadata)
        metadata['sha256'] = '0' * 64
        with self.assertRaises(ValueError):
            self.record(metadata=metadata)

    def test_embedded_code_mutation_is_rejected(self):
        offset, _ = self.section('.text')
        self.mutated_image(offset, 1, accept=False)

    def test_other_reserved_sections_are_not_silently_normalized(self):
        offset, _ = self.section('.upd_info')
        self.mutated_image(offset, 1, accept=False)

    def test_only_the_packers_digest_field_may_differ(self):
        offset, size = self.section('.digest_md5')
        self.assertEqual(size, 16)
        self.mutated_image(offset, size, accept=True)

    def test_wrong_upstream_commit_is_rejected(self):
        metadata = copy.deepcopy(self.metadata)
        metadata['upstream']['commit'] = '0' * 40
        with self.assertRaises(ValueError):
            self.record(metadata=metadata)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--runtime', type=Path, required=True)
    parser.add_argument('--metadata', type=Path, required=True)
    parser.add_argument('--image', type=Path, required=True)
    args = parser.parse_args()
    spec = importlib.util.spec_from_file_location('runtime_provenance', ROOT / 'scripts/appimage-runtime-provenance.py')
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    Provenance.verifier = module
    Provenance.runtime = args.runtime.resolve()
    Provenance.metadata = json.loads(args.metadata.read_text())
    Provenance.image = args.image.resolve()
    Provenance.source = ROOT / 'packaging/appimage-runtime'
    unittest.main(argv=['appimage-runtime-provenance'])
