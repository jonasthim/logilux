#!/usr/bin/env python3
"""Exercise saved application links through a private X11 desktop and daemon."""

import argparse
from contextlib import suppress
import json
import os
from pathlib import Path
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import uuid

from Xlib import X, Xatom, display, error, protocol

from native_session import NativeSession

ROOT = Path(__file__).resolve().parents[1]
VERSION = re.search(r'^version = "([0-9.]+)"', (ROOT / "Cargo.toml").read_text(), re.M)[1]
PROTOCOL = int(re.search(r"^pub const VERSION: u32 = ([0-9]+);", (ROOT / "src/protocol.rs").read_text(), re.M)[1])
PROFILE_SCHEMA = int(re.search(r"^pub const PROFILE_SCHEMA: u32 = ([0-9]+);", (ROOT / "src/model.rs").read_text(), re.M)[1])


def window(forged_pid):
    connection = display.Display()
    try:
        root = connection.screen().root
        client = root.create_window(50, 50, 180, 90, 0, X.CopyFromParent)
        client.set_wm_name("Logilux application profile fixture")
        client.change_property(connection.intern_atom("_NET_WM_PID"), Xatom.CARDINAL, 32, [forged_pid])
        client.map()
        connection.sync()
        print(client.id, flush=True)
        while True:
            connection.next_event()
    except error.ConnectionClosedError:
        pass
    finally:
        with suppress(error.ConnectionClosedError):
            connection.close()


def wait_for(get, expected, description):
    deadline = time.monotonic() + 8
    while True:
        actual = get()
        if actual == expected:
            return actual
        if time.monotonic() >= deadline:
            raise AssertionError((description, expected, actual))
        time.sleep(0.06)


def request(state, op, data=None):
    wire = {"id": 1, "version": PROTOCOL, "client_version": VERSION, "request": {"op": op}}
    if data is not None:
        wire["request"]["data"] = data
    with socket.socket(socket.AF_UNIX) as channel:
        channel.settimeout(4)
        channel.connect(str(state / "service.sock"))
        channel.sendall(json.dumps(wire).encode() + b"\n")
        reply = json.loads(channel.makefile("rb").readline())
    assert reply["id"] == 1 and "Ok" in reply["result"], reply
    return reply["result"]["Ok"]


def create_profile(state, name, executable=None):
    ident = str(uuid.uuid4())
    profile = {"id": ident, "name": name, "application": executable, "schema_version": PROFILE_SCHEMA,
               "revision": 0, "persistent": False, "devices": {}, "bindings": {}}
    request(state, "SaveProfile", {"profile": profile, "expected_revision": 0})
    return ident


def exercise(binary, out, state):
    session = NativeSession(out, state, "x11", desktop=True)
    children = []
    connection = None
    try:
        session.start()
        env = session.app_env | {"PULSE_SERVER": f"unix:{state}/no-audio", "PIPEWIRE_RUNTIME_DIR": str(state)}
        for key in ("SteamAppId", "SteamGameId", "STEAM_COMPAT_APP_ID"):
            env.pop(key, None)
        def start_service(log_name):
            with (out / log_name).open("w") as log:
                service = subprocess.Popen([binary, "daemon", "--state-dir", state], env=env,
                                           stdout=log, stderr=log, start_new_session=True)
            children.append(service)
            wait_for((state / "service.sock").is_socket, True, "service socket")
            return service

        service = start_service("daemon.log")
        connection = display.Display(session.display)
        active = connection.intern_atom("_NET_ACTIVE_WINDOW")
        root = connection.screen().root

        def launch(folder, forged_pid, steam_app=None):
            executable = state / folder / "same-name"
            if not executable.exists():
                executable.parent.mkdir()
                shutil.copy2(Path(sys.executable).resolve(), executable)
            launch_env = env if steam_app is None else env | {
                key: str(steam_app) for key in ("SteamAppId", "SteamGameId", "STEAM_COMPAT_APP_ID")}
            child = subprocess.Popen([executable, __file__, "--window", str(forged_pid)], env=launch_env,
                                     stdout=subprocess.PIPE, start_new_session=True, text=True)
            children.append(child)
            with child.stdout:
                wid = int(child.stdout.readline())
            return child, executable, wid

        def focused():
            value = root.get_full_property(active, Xatom.WINDOW)
            return int(value.value[0]) if value is not None and len(value.value) else None

        def focus(wid):
            message = protocol.event.ClientMessage(window=wid, client_type=active,
                                                   data=(32, [2, X.CurrentTime, 0, 0, 0]))
            root.send_event(message, event_mask=X.SubstructureRedirectMask | X.SubstructureNotifyMask)
            connection.flush()
            wait_for(focused, wid, "window manager focus")

        def snapshot():
            return request(state, "Snapshot")["Snapshot"]

        def observe(foreground, persistent=None, detection="ready"):
            def observed():
                state_now = snapshot()
                return tuple(state_now.get(key) for key in ("application_detection", "foreground_profile", "persistent_profile", "selected"))
            wait_for(observed, (detection, foreground, persistent, fallback), "profile snapshot")

        first, first_path, first_window = launch("first", os.getpid())
        second, second_path, second_window = launch("second", first.pid)
        _, _, unrelated_window = launch("unrelated", first.pid)
        fallback = create_profile(state, "Desktop")
        request(state, "SelectProfile", {"id": fallback})
        first_id = create_profile(state, "First app", str(first_path))
        second_id = create_profile(state, "Second app", str(second_path))

        focus(first_window)
        observe(first_id)
        script = next(profile for profile in snapshot()["profiles"] if profile["id"] == first_id)
        script["script"] = {"enabled": True, "source": 'local n = 0\nfunction OnEvent(event) n = n + 1; OutputLogMessage("%s %d\\n", event, n) end'}
        request(state, "SaveProfile", {"profile": script, "expected_revision": script["revision"]})

        def script_status():
            info = snapshot().get("script_status") or {}
            return info.get("profile_id"), info.get("phase"), info.get("log"), info.get("error")

        active_script = (first_id, "active", "PROFILE_ACTIVATED 1\n", None)
        stopped_script = (first_id, "stopped", "PROFILE_ACTIVATED 1\nPROFILE_DEACTIVATED 2\n", None)
        wait_for(script_status, active_script, "foreground Lua activation")
        focus(second_window)
        observe(second_id)
        wait_for(script_status, stopped_script, "foreground Lua deactivation")
        focus(first_window)
        wait_for(script_status, active_script, "foreground Lua new interpreter")
        request(state, "SetPersistentProfile", {"id": fallback})
        wait_for(script_status, stopped_script, "persistent fallback stops the Lua script")
        request(state, "SetPersistentProfile", {"id": None})
        wait_for(script_status, active_script, "releasing persistent fallback activates the script")
        script = next(profile for profile in snapshot()["profiles"] if profile["id"] == first_id)
        script["script"]["enabled"] = False
        request(state, "SaveProfile", {"profile": script, "expected_revision": script["revision"]})
        wait_for(script_status, stopped_script, "disabling Lua stops the interpreter")
        focus(second_window)
        observe(second_id)
        focus(unrelated_window)
        observe(None)
        focus(first_window)
        request(state, "SetPersistentProfile", {"id": fallback})
        observe(None, fallback)
        request(state, "SetPersistentProfile", {"id": None})
        observe(first_id)
        duplicate = create_profile(state, "Duplicate app link", str(first_path))
        observe(None)
        request(state, "DeleteProfile", {"id": duplicate})
        observe(first_id)

        game_one = create_profile(state, "Steam game one", "steam:730")
        game_two = create_profile(state, "Steam game two", "steam:440")
        first_game, shared_path, first_game_window = launch("first", os.getpid(), 730)
        second_game, second_game_path, second_game_window = launch("first", first_game.pid, 440)
        assert shared_path == first_path == second_game_path
        focus(first_game_window)
        observe(game_one)
        focus(second_game_window)
        observe(game_two)
        NativeSession.stop_process(second_game)
        NativeSession.stop_process(first_game)
        focus(first_window)
        observe(first_id)

        _, _, startup_window = launch("first", os.getpid(), 730)
        focus(startup_window)
        request(state, "Shutdown")
        assert service.wait(timeout=6) == 0
        service = start_service("restarted-daemon.log")

        def focus_worker_running():
            for name in Path(f"/proc/{service.pid}/task").glob("*/comm"):
                with suppress(FileNotFoundError):
                    if name.read_text().strip() == "logilux-applica":
                        return True
            return False

        wait_for(focus_worker_running, True, "daemon starts foreground monitoring before any request")
        observe(game_one)

        def save_mouse_settings(ident, dpi, enabled=False):
            profile = next(profile for profile in snapshot()["profiles"] if profile["id"] == ident)
            profile["apply_on_activation"] = enabled
            profile["devices"]["fixture-profile-mouse"] = {
                "dpi": [400, 800, 1600], "active_dpi": dpi, "report_rate": 1000,
                "lighting": {"effect": "Static", "color": [0, 190, 224], "brightness": 100, "period_ms": 3000},
                "headset": {"sidetone": 40, "sleep_minutes": 15, "volume": 80,
                            "microphone_gain": 80, "microphone_muted": False},
                "eq": [0.0] * 10,
            }
            request(state, "SaveProfile", {"profile": profile, "expected_revision": profile["revision"]})

        save_mouse_settings(fallback, 1)
        save_mouse_settings(game_one, 2, True)

        def scheduled_write_visible():
            return any("Profile device settings: DPI:" in item for item in snapshot()["diagnostics"])

        wait_for(scheduled_write_visible, True, "foreground scheduled the opted-in device change")
        focus(unrelated_window)
        observe(None)
        wait_for(scheduled_write_visible, False, "leaving the game dropped the unavailable write")

        NativeSession.stop_process(second)
        NativeSession.stop_process(first)
        focus(unrelated_window)
        observe(None)
        connection.close()
        connection = None
        session.close()
        observe(None, detection="unavailable")
        request(state, "Shutdown")
        assert service.wait(timeout=6) == 0
        return {"executable_path": True, "same_basename": True, "forged_client_pid_ignored": True,
                "unrelated_app_fallback": True, "persistent_override": True, "ambiguous_link_fallback": True,
                "steam_titles_share_executable": True, "background_monitor_started_on_restart": True,
                "foreground_device_settings_scheduled": True, "foreground_lua_script": True,
                "exited_app_fallback": True, "display_loss_fallback": True}
    finally:
        if connection is not None:
            connection.close()
        for child in reversed(children):
            NativeSession.stop_process(child)
        session.close()


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--window":
        window(int(sys.argv[2]))
    else:
        parser = argparse.ArgumentParser(description=__doc__)
        parser.add_argument("--binary", type=Path, default=ROOT / "target/release/logilux")
        parser.add_argument("--out", type=Path, required=True)
        args = parser.parse_args()
        args.out.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(prefix="logilux-focus-") as temporary:
            results = exercise(args.binary.resolve(), args.out.resolve(), Path(temporary))
        results["state_removed"] = not Path(temporary).exists()
        (args.out / "result.json").write_text(json.dumps(results, indent=2) + "\n")
        print(json.dumps(results))
