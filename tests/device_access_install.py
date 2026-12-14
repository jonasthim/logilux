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
    def exercise(self, exit_code, *, with_audio=False):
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
        env = dict(os.environ, HOME=str(root), XDG_CONFIG_HOME=str(root / 'config'),
                   SETUP_TRACE=str(trace), SETUP_EXIT_CODE=str(exit_code))
        if with_audio:
            (root / 'liblogilux_pipewire_dsp.so').write_bytes(b'Logilux DSP fixture')
        prefix = root / 'user prefix'
        args = ['sh', str(ROOT / 'scripts/install-user.sh'), '--prefix', str(prefix), '--binary', str(fake)]
        result = subprocess.run(args, env=env, text=True, capture_output=True)
        return prefix, trace, env, result
    def test_normal_install_requests_administrator_setup_and_uninstall_does_not_repeat_it(self):
        prefix, trace, env, result = self.exercise(0)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((prefix / 'bin/logilux-audio').read_text(), '#!/bin/sh\necho paired-helper\n')
        metadata = prefix / 'share/metainfo/io.github.jonasthim.logilux.appdata.xml'
        self.assertEqual(metadata.read_bytes(), (ROOT / 'packaging' / metadata.name).read_bytes())
        self.assertTrue(trace.exists(), 'ordinary installation never requested device setup')
        self.assertEqual(trace.read_text().splitlines(), ['device-access setup'])
        subprocess.run(['sh', str(ROOT / 'scripts/install-user.sh'), '--prefix', str(prefix), '--uninstall'], env=env, check=True, capture_output=True)
        self.assertFalse((prefix / 'bin/logilux').exists())
        self.assertFalse((prefix / 'bin/logilux-audio').exists())
        self.assertFalse(metadata.exists())
        self.assertEqual(trace.read_text().splitlines(), ['device-access setup'])
    def test_cancelled_setup_is_reported_as_incomplete_but_app_remains_for_gui_retry(self):
        prefix, trace, env, result = self.exercise(1)
        self.assertEqual(result.returncode, 1)
        self.assertTrue((prefix / 'bin/logilux').is_file())
        self.assertIn('Set up device access', result.stderr)
        self.assertEqual(trace.read_text().splitlines(), ['device-access setup'])
    def test_portable_audio_installs_replaces_and_removes_its_own_payload(self):
        prefix, trace, env, result = self.exercise(0, with_audio=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        root = Path(env['HOME'])
        audio = prefix / 'share/logilux/audio'
        environment = Path(env['XDG_CONFIG_HOME']) / 'environment.d/70-logilux-portable-audio.conf'
        self.assertEqual(environment.readlink(), audio / 'current/environment.conf')
        first = (audio / 'current').resolve()
        module = audio / 'current/ladspa/liblogilux_pipewire_dsp.so'
        self.assertEqual(module.read_bytes(), b'Logilux DSP fixture')
        policy = audio / 'current/share/wireplumber'
        for path in ('wireplumber.conf.d/51-logilux-eq.conf', 'scripts/logilux/eq-leases.lua'):
            self.assertEqual((policy / path).read_bytes(),
                             (ROOT / 'packaging/wireplumber' / Path(path).name).read_bytes())
        self.assertIn('${XDG_DATA_DIRS:-/usr/local/share:/usr/share}', environment.read_text())
        self.assertIn('${LADSPA_PATH:-', environment.read_text())
        (root / module.name).write_bytes(b'Replacement DSP fixture')
        install = ['sh', str(ROOT / 'scripts/install-user.sh'), '--prefix', str(prefix)]
        subprocess.run(install + ['--binary', str(root / 'fake-logilux')], env=env, check=True, capture_output=True)
        self.assertEqual(module.read_bytes(), b'Replacement DSP fixture')
        self.assertFalse(first.exists())
        subprocess.run(install + ['--uninstall'], env=env, check=True, capture_output=True)
        self.assertFalse(environment.is_symlink())
        self.assertFalse(audio.exists())
        self.assertEqual(trace.read_text().splitlines(), ['device-access setup'] * 2)

    def test_existing_audio_configuration_remains_owned_by_the_user(self):
        prefix, _, env, first = self.exercise(0, with_audio=True)
        self.assertEqual(first.returncode, 0, first.stderr)
        root = Path(env['HOME'])
        environment = Path(env['XDG_CONFIG_HOME']) / 'environment.d/70-logilux-portable-audio.conf'
        environment.unlink()
        environment.write_text('# User audio configuration\n')
        script = ['sh', str(ROOT / 'scripts/install-user.sh'), '--prefix', str(prefix)]
        conflict = subprocess.run(script + ['--binary', str(root / 'fake-logilux')], env=env, capture_output=True, text=True)
        self.assertNotEqual(conflict.returncode, 0)
        self.assertIn('different portable audio installation or configuration', conflict.stderr)
        subprocess.run(script + ['--uninstall'], env=env, check=True, capture_output=True)
        self.assertEqual(environment.read_text(), '# User audio configuration\n')
if __name__ == '__main__':
    unittest.main()
