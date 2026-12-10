"""Fail-closed configuration boundaries for owned audio QA servers."""
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import Mock
from private_audio import session_outcome, wireplumber_configuration


class SessionOutcome(unittest.TestCase):
    def test_records_unavailable_defaults_and_exited_server(self):
        query = Mock(side_effect=subprocess.CalledProcessError(1, ["pactl", "get-default-sink"]))
        outcome = session_outcome(query, ["sink", "source"], {"pulse": Mock(poll=lambda: -11)})
        self.assertIsNone(outcome["defaults_unchanged"])
        self.assertIn("get-default-sink", outcome["defaults_error"])
        self.assertEqual(outcome["server_exit_codes"], {"pulse": -11})

    def test_distinguishes_changed_defaults_from_unavailable_defaults(self):
        query = Mock(side_effect=["sink", "new-source"])
        outcome = session_outcome(query, ["sink", "source"], {"pulse": Mock(poll=lambda: None)})
        self.assertIs(outcome["defaults_unchanged"], False)
        self.assertIsNone(outcome["defaults_error"])


class Configuration(unittest.TestCase):
    def tree(self, root, legacy=False):
        share = root / 'share'
        share.mkdir()
        if legacy:
            # Component and enable-call syntax inspected in Ubuntu22.04's WP0.4.8.
            (share / 'wireplumber.conf').write_text('wireplumber.components = [\n'
                '{ name = main.lua, type = config/lua }\n'
                '{ name = policy.lua, type = config/lua }\n'
                '{ name = bluetooth.lua, type = config/lua }\n]\n')
            for name in ('main', 'policy', 'bluetooth'):
                (share / f'{name}.lua.d').mkdir()
            (share / 'main.lua.d/90-enable-all.lua').write_text(
                'load_module("metadata")\ndefault_access.enable()\nalsa_monitor.enable()\nv4l2_monitor.enable()\n'
                'device_defaults.enable()\nstream_defaults.enable()\n')
            (share / 'bluetooth.lua.d/90-enable-all.lua').write_text('bluez_monitor.enable()\n')
        else:
            (share / 'wireplumber.conf').write_text('wireplumber.profiles = { main = {\n'
                'hardware.audio = required\nhardware.bluetooth = required\nhardware.video-capture = required\n} }\n')
        return share

    def test_profiles_disable_every_hardware_monitor_without_modifying_system_configuration(self):
        with tempfile.TemporaryDirectory() as name:
            root = Path(name); share = self.tree(root)
            original = (share / 'wireplumber.conf').read_bytes()
            mode, proofs = wireplumber_configuration(root / 'owned', share)
            prepared = (root / 'owned/wireplumber.conf').read_text()
            self.assertEqual(mode, 'profiles')
            self.assertEqual(proofs, [])
            self.assertNotIn('= required', prepared)
            self.assertEqual(prepared.count('= disabled'), 3)
            self.assertEqual((share / 'wireplumber.conf').read_bytes(), original)

    def test_legacy_requires_explicit_isolation_and_removes_monitor_startup_calls(self):
        with tempfile.TemporaryDirectory() as name:
            root = Path(name); share = self.tree(root, legacy=True)
            with self.assertRaises(RuntimeError):
                wireplumber_configuration(root / 'refused', share)
            mode, proofs = wireplumber_configuration(root / 'owned', share, allow_legacy=True)
            self.assertEqual(mode, 'legacy-lua')
            self.assertEqual(len(proofs), 2)
            for directory in ('main', 'bluetooth'):
                text = (root / f'owned/{directory}.lua.d/90-enable-all.lua').read_text()
                self.assertNotIn('_monitor.enable()', text)
            self.assertIn('default_access.enable()', (root / 'owned/main.lua.d/90-enable-all.lua').read_text())
            self.assertIn('alsa_monitor.enable()', (share / 'main.lua.d/90-enable-all.lua').read_text())

    def test_unknown_profile_and_legacy_monitor_layouts_are_rejected(self):
        for legacy in (False, True):
            with self.subTest(legacy=legacy), tempfile.TemporaryDirectory() as name:
                root = Path(name); share = self.tree(root, legacy=legacy)
                path = share / ('main.lua.d/90-enable-all.lua' if legacy else 'wireplumber.conf')
                text = path.read_text()
                path.write_text(text + '\nnew_hardware_monitor.enable()\n' if legacy else text.replace('hardware.video-capture', 'future.camera'))
                with self.assertRaises(RuntimeError):
                    wireplumber_configuration(root / 'owned', share, allow_legacy=True)
        with tempfile.TemporaryDirectory() as name:
            root = Path(name); share = self.tree(root)
            with (share / 'wireplumber.conf').open('a') as stream:
                stream.write('\nhardware.future-input = required\n')
            with self.assertRaises(RuntimeError):
                wireplumber_configuration(root / 'owned', share)


if __name__ == '__main__':
    unittest.main()
