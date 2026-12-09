#!/usr/bin/env python3
"""Run the real user installer with an inert setup binary; never touch host policy."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
ROOT = Path(__file__).resolve().parents[1]
class Installer(unittest.TestCase):
    def test_missing_helper_rejects_upgrade_before_replacing_existing_files(self):
        with tempfile.TemporaryDirectory(prefix='logilux missing helper ') as tmp:
            root = Path(tmp)
            binary = root / 'logilux'
            binary.write_text('#!/bin/sh\nexit 0\n')
            binary.chmod(0o755)
            prefix = root / 'installed'
            (prefix / 'bin').mkdir(parents=True)
            old = prefix / 'bin/logilux'
            old.write_text('existing app')
            result = subprocess.run(['sh', str(ROOT / 'scripts/install-user.sh'), '--prefix', str(prefix), '--binary', str(binary)], capture_output=True, text=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn('logilux-audio is missing', result.stderr)
            self.assertEqual(old.read_text(), 'existing app')
            self.assertFalse((prefix / 'bin/logilux-audio').exists())
    def exercise(self, exit_code):
        temporary = tempfile.TemporaryDirectory(prefix='logilux installer ')
        self.addCleanup(temporary.cleanup)
        root = Path(temporary.name)
        fake = root / 'fake-logilux'
        fake.write_text('#!/bin/sh\nprintf "%s\\n" "$*" >> "$SETUP_TRACE"\nexit "$SETUP_EXIT_CODE"\n')
        fake.chmod(0o755)
        helper = root / 'logilux-audio'
        helper.write_text('#!/bin/sh\necho paired-helper\n')
        helper.chmod(0o755)
        trace = root / 'trace'
        env = dict(os.environ, SETUP_TRACE=str(trace), SETUP_EXIT_CODE=str(exit_code))
        prefix = root / 'user prefix'
        args = ['sh', str(ROOT / 'scripts/install-user.sh'), '--prefix', str(prefix), '--binary', str(fake)]
        result = subprocess.run(args, env=env, text=True, capture_output=True)
        return prefix, trace, env, result
    def test_normal_install_requests_administrator_setup_and_uninstall_does_not_repeat_it(self):
        prefix, trace, env, result = self.exercise(0)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((prefix / 'bin/logilux-audio').read_text(), '#!/bin/sh\necho paired-helper\n')
        self.assertTrue(trace.exists(), 'ordinary installation never requested device setup')
        self.assertEqual(trace.read_text().splitlines(), ['device-access setup'])
        subprocess.run(['sh', str(ROOT / 'scripts/install-user.sh'), '--prefix', str(prefix), '--uninstall'], env=env, check=True, capture_output=True)
        self.assertFalse((prefix / 'bin/logilux').exists())
        self.assertFalse((prefix / 'bin/logilux-audio').exists())
        self.assertEqual(trace.read_text().splitlines(), ['device-access setup'])
    def test_cancelled_setup_is_reported_as_incomplete_but_app_remains_for_gui_retry(self):
        prefix, trace, env, result = self.exercise(1)
        self.assertEqual(result.returncode, 1)
        self.assertTrue((prefix / 'bin/logilux').is_file())
        self.assertIn('Set up device access', result.stderr)
        self.assertEqual(trace.read_text().splitlines(), ['device-access setup'])
if __name__ == '__main__':
    unittest.main()
