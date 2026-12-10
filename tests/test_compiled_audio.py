"""The native release gate must reject successful empty or unrelated test binaries."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
import compiled_audio


class CompiledGate(unittest.TestCase):
    def run_stub(self, output):
        with tempfile.TemporaryDirectory(prefix='compiled-audio-gate-') as name:
            root = Path(name)
            deps = root / 'debug/deps'
            deps.mkdir(parents=True)
            artifacts = []
            for suite in compiled_audio.SUITES:
                path = deps / suite
                path.write_text('#!/usr/bin/env python3\nprint(' + repr(output) + ')\n')
                path.chmod(0o700)
                artifacts.append({'reason': 'compiler-artifact', 'target': {'kind': ['test'], 'name': suite}, 'executable': str(path)})
            for executable in ('logilux', 'logilux-audio'):
                (root / 'debug' / executable).write_bytes(b'owned fixture')
            manifest = root / 'artifacts.jsonl'
            manifest.write_text('\n'.join(map(json.dumps, artifacts)))
            receipt = root / 'receipt.json'
            result = subprocess.run(['python3', str(Path(compiled_audio.__file__)), '--artifacts', str(manifest), '--build-root', str(root), '--receipt', str(receipt)], env={**os.environ, 'LOGILUX_PRIVATE_AUDIO': '1', 'XDG_RUNTIME_DIR': '/tmp/logilux-audio-qa-gate'}, capture_output=True, text=True)
            return result

    def test_zero_tests_cannot_pass_the_release_gate(self):
        result = self.run_stub('running 0 tests\n\ntest result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s')
        self.assertNotEqual(result.returncode, 0, result.stdout)

    def test_unrelated_tests_cannot_substitute_for_audio_acceptance(self):
        result = self.run_stub('unrelated: test\n\nrunning 1 test\ntest unrelated ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s')
        self.assertNotEqual(result.returncode, 0, result.stdout)

    def test_incomplete_execution_of_a_correct_inventory_is_rejected(self):
        with self.assertRaises(AssertionError):
            compiled_audio.validate_summary('test result: ok. 0 passed; 0 failed; 0 ignored;', 5)

    def test_binary_or_helper_hash_mismatch_is_rejected(self):
        with self.assertRaises(AssertionError):
            compiled_audio.compare_inputs({'logilux-audio': {'sha256': 'changed'}}, {'inputs': {'logilux-audio': {'sha256': 'original'}}})

    def test_complete_execution_and_identical_inputs_are_accepted(self):
        compiled_audio.validate_summary('test result: ok. 5 passed; 0 failed; 0 ignored;', 5)
        compiled_audio.compare_inputs({'app': 'same'}, {'inputs': {'app': 'same'}})


if __name__ == '__main__':
    unittest.main()
