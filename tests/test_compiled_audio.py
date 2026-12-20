"""The native release gate must reject successful empty or unrelated test binaries."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from types import SimpleNamespace
from unittest.mock import patch
import compiled_audio


class CompiledGate(unittest.TestCase):
    def run_stub(self, output, *, build_layout=False, include_profiles=True, in_place=False,
                 policy=False, playback_recovery=None, in_place_case=None):
        with tempfile.TemporaryDirectory(prefix='compiled-audio-gate-') as name:
            root = Path(name)
            deps = root / ('debug/build/logilux/owned-fixture/out' if build_layout else 'debug/deps')
            deps.mkdir(parents=True)
            artifacts = []
            for suite in compiled_audio.SUITES:
                if suite == 'linked_audio_profiles' and not include_profiles:
                    continue
                path = deps / suite
                names = (compiled_audio.EXPECTED_IN_PLACE.get(suite, []) if in_place
                         else compiled_audio.EXPECTED.get(suite, []))
                if playback_recovery is not None:
                    names = ([compiled_audio.PLAYBACK_RECOVERY[playback_recovery]]
                             if suite == 'playback_service' else [])
                if in_place_case is not None:
                    names = [in_place_case] if suite == compiled_audio.IN_PLACE_CASES[in_place_case] else []
                listing = '\n'.join(name + ': test' for name in names)
                run_output = output or f"test result: ok. {len(names)} passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s"
                path.write_text('#!/usr/bin/env python3\nimport sys\nprint(' + repr(listing) + " if '--list' in sys.argv else " + repr(run_output) + ')\n')
                path.chmod(0o700)
                if suite == 'linked_audio_profiles':
                    target = {'kind': ['lib'], 'name': 'logilux'}
                elif suite == compiled_audio.RETIREMENT_SUITE:
                    target = {'kind': ['bin'], 'name': 'logilux-audio'}
                else:
                    target = {'kind': ['test'], 'name': suite}
                artifacts.append({'reason': 'compiler-artifact', 'target': target, 'profile': {'test': True}, 'executable': str(path)})
            for executable in ('logilux', 'logilux-audio'):
                (root / 'debug' / executable).write_bytes(b'owned fixture')
            manifest = root / 'artifacts.jsonl'
            manifest.write_text('\n'.join(map(json.dumps, artifacts)))
            receipt = root / 'receipt.json'
            command = ['python3', str(Path(compiled_audio.__file__)), '--artifacts', str(manifest),
                       '--build-root', str(root), '--receipt', str(receipt)]
            if in_place:
                command.append('--in-place')
            if playback_recovery is not None:
                command += ['--playback-recovery', playback_recovery]
            if in_place_case is not None:
                command += ['--in-place-case', in_place_case]
            result = subprocess.run(command, env={**os.environ, 'LOGILUX_PRIVATE_AUDIO': '1',
                                    'LOGILUX_PRIVATE_EQ_LEASES': '1' if policy else '0',
                                    'XDG_RUNTIME_DIR': '/tmp/logilux-audio-qa-gate'}, capture_output=True, text=True)
            return result

    def test_zero_tests_cannot_pass_the_release_gate(self):
        result = self.run_stub('running 0 tests\n\ntest result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s')
        self.assertNotEqual(result.returncode, 0, result.stdout)

    def test_unrelated_tests_cannot_substitute_for_audio_acceptance(self):
        result = self.run_stub('unrelated: test\n\nrunning 1 test\ntest unrelated ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s')
        self.assertNotEqual(result.returncode, 0, result.stdout)

    def test_cargo_build_directory_artifacts_inside_the_selected_root_are_valid(self):
        result = self.run_stub(None, build_layout=True)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_linked_profile_tests_are_required_in_the_compiled_inventory(self):
        result = self.run_stub(None, include_profiles=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Missing compiled tests", result.stderr)
        self.assertIn("linked_audio_profiles", result.stderr)

    def test_incomplete_execution_of_a_correct_inventory_is_rejected(self):
        with self.assertRaises(AssertionError):
            compiled_audio.validate_summary('test result: ok. 0 passed; 0 failed; 0 ignored;', 5)

    def test_in_place_gate_runs_only_with_its_policy_fixture(self):
        without_policy = self.run_stub(None, in_place=True)
        self.assertNotEqual(without_policy.returncode, 0)
        self.assertIn('Use --in-place with the private WirePlumber policy', without_policy.stderr)
        result = self.run_stub(None, in_place=True, policy=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        receipts = [json.loads(line) for line in result.stdout.splitlines()
                    if line.startswith('{"suite":')]
        self.assertCountEqual([row['suite'] for row in receipts],
                              ['playback_route', 'playback_service', 'voice_route', compiled_audio.RETIREMENT_SUITE])

    def test_each_playback_recovery_case_uses_its_own_policy_fixture(self):
        fallback = self.run_stub(None, playback_recovery='stereo')
        self.assertNotEqual(fallback.returncode, 0)
        self.assertIn('--playback-recovery requires --in-place', fallback.stderr)
        for layout, test in compiled_audio.PLAYBACK_RECOVERY.items():
            with self.subTest(layout=layout):
                result = self.run_stub(None, in_place=True, policy=True, playback_recovery=layout)
                self.assertEqual(result.returncode, 0, result.stderr)
                receipts = [json.loads(line) for line in result.stdout.splitlines()
                            if line.startswith('{"suite":')]
                self.assertEqual(len(receipts), 1)
                self.assertEqual(receipts[0]['tests'], [test])

    def test_each_in_place_case_can_be_selected_exactly(self):
        for test in compiled_audio.IN_PLACE_CASES:
            with self.subTest(test=test):
                result = self.run_stub(None, in_place=True, policy=True, in_place_case=test)
                self.assertEqual(result.returncode, 0, result.stderr)
                receipts = [json.loads(line) for line in result.stdout.splitlines()
                            if line.startswith('{"suite":')]
                self.assertEqual([row['tests'] for row in receipts], [[test]])

    def test_isolated_driver_requires_every_case_and_preserves_a_failure(self):
        with tempfile.TemporaryDirectory() as name:
            root = Path(name)
            reference = root / 'reference.json'
            inputs = {'app': 'same'}
            reference.write_text(json.dumps({'inputs': inputs}))
            args = SimpleNamespace(artifacts=root / 'artifacts.jsonl', build_root=root,
                                   receipt=root / 'results' / 'compiled-inputs.json',
                                   compare_receipt=reference)
            seen = []
            failed = next(iter(compiled_audio.IN_PLACE_CASES))

            def run(command):
                test = command[command.index('--in-place-case') + 1]
                seen.append(test)
                directory = Path(command[command.index('--out') + 1])
                self.assertEqual(directory.name, test)
                self.assertIn('--wireplumber-eq-leases', command)
                self.assertEqual(command[command.index('--timeout') + 1], '240')
                directory.mkdir(parents=True)
                if test == failed:
                    return SimpleNamespace(returncode=1)
                result = {'suite': compiled_audio.IN_PLACE_CASES[test], 'exit_code': 0,
                          'expected': 1, 'tests': [test], 'passed': 1}
                (directory / 'compiled-inputs.json').write_text(json.dumps({'inputs': inputs, 'results': [result]}))
                return SimpleNamespace(returncode=0)

            with patch.object(compiled_audio.subprocess, 'run', side_effect=run):
                with self.assertRaisesRegex(AssertionError, 'Isolated direct audio cases failed'):
                    compiled_audio.run_isolated_in_place(args)
            self.assertCountEqual(seen, compiled_audio.IN_PLACE_CASES)
            results = json.loads(args.receipt.read_text())['results']
            self.assertCountEqual([row['test'] for row in results], seen)
            self.assertEqual([row['test'] for row in results if row['exit_code']], [failed])

    def test_binary_or_helper_hash_mismatch_is_rejected(self):
        with self.assertRaises(AssertionError):
            compiled_audio.compare_inputs({'logilux-audio': {'sha256': 'changed'}}, {'inputs': {'logilux-audio': {'sha256': 'original'}}})

    def test_complete_execution_and_identical_inputs_are_accepted(self):
        compiled_audio.validate_summary('test result: ok. 5 passed; 0 failed; 0 ignored;', 5)
        compiled_audio.compare_inputs({'app': 'same'}, {'inputs': {'app': 'same'}})


if __name__ == '__main__':
    unittest.main()
