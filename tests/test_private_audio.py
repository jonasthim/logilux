"""Fail-closed configuration boundaries for owned audio QA servers."""
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import Mock
from private_audio import session_outcome, wireplumber_configuration
from in_place_audio import matching_clock_cycles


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


class GraphClock(unittest.TestCase):
    def group(self, driver, cycle, rate, target=None, *, status="finished", duration=256):
        rows = [
            {"type": "info", "count": cycle},
            {"type": "clock", "rate": f"1/{rate}", "cycle": cycle, "duration": duration},
            {"type": "driver", "id": driver, "name": "sink" if target is None else "driver",
             "status": status if target is None else "finished"},
        ]
        if target is not None:
            rows.append({"type": "follower", "id": target, "name": "sink", "status": status})
        return rows

    def test_driver_and_follower_clocks_use_only_selected_graph(self):
        rows = self.group(50, 1, 32000) + self.group(57, 2, 48000)
        rows += self.group(28, 3, 48000, 50) + self.group(28, 4, 48000, 50)
        self.assertEqual(matching_clock_cycles(rows, 50, "sink", 48000), {(28, 3), (28, 4)})
        self.assertEqual(matching_clock_cycles(rows, 50, "sink", 32000), {(50, 1)})
        self.assertEqual(matching_clock_cycles(rows, 50, "replacement", 48000), set())

    def test_ignores_duplicate_unfinished_zero_duration_and_incomplete_groups(self):
        rows = self.group(50, 1, 48000) * 2
        rows += self.group(50, 2, 48000, status="awake")
        rows += self.group(50, 3, 48000, duration=0)
        rows += [{"type": "info"}, {"type": "follower", "id": 50, "name": "sink", "status": "finished"}]
        unfinished_driver = self.group(28, 4, 48000, 50)
        unfinished_driver[2]["status"] = "awake"
        rows += unfinished_driver
        rows += self.group(28, 5, 32000, 50)
        rows += [{"type": "clock", "rate": "1/48000", "cycle": 6, "duration": 256},
                 {"type": "follower", "id": 50, "name": "sink", "status": "finished"}]
        self.assertEqual(matching_clock_cycles(rows, 50, "sink", 48000), {(50, 1)})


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
