#!/usr/bin/env python3
"""Exercise foreground profile selection against a private KWin Wayland session."""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

from application_profiles import ROOT, create_profile, request, wait_for
from native_session import NativeSession


def exercise(binary, out, state):
    runtime = state / "runtime"
    runtime.mkdir(mode=0o700)
    env = os.environ.copy()
    for key in ("DISPLAY", "WAYLAND_SOCKET", "XAUTHORITY", "SESSION_MANAGER", "DESKTOP_STARTUP_ID", "XDG_ACTIVATION_TOKEN", "SteamAppId", "SteamGameId", "STEAM_COMPAT_APP_ID"):
        env.pop(key, None)
    env.update(XDG_RUNTIME_DIR=str(runtime), XDG_SESSION_TYPE="wayland", WAYLAND_DISPLAY="logilux-focus",
               QT_QPA_PLATFORM="wayland", LIBGL_ALWAYS_SOFTWARE="1",
               PULSE_SERVER=f"unix:{runtime}/no-audio", PIPEWIRE_RUNTIME_DIR=str(runtime))
    for variable, folder in (("XDG_CONFIG_HOME", "config"), ("XDG_CACHE_HOME", "cache"), ("XDG_DATA_HOME", "data")):
        directory = state / folder
        directory.mkdir(mode=0o700)
        env[variable] = str(directory)

    children = []

    def spawn(name, command, overrides=None):
        with (out / f"{name}.log").open("w") as log:
            child = subprocess.Popen(command, env=env | (overrides or {}), stdout=log, stderr=log, start_new_session=True)
        children.append(child)
        return child

    def call(*args, check=True):
        return subprocess.run(args, env=env, capture_output=True, timeout=4, text=True, check=check)

    def compositor(name):
        child = spawn(name, ["kwin_wayland", "--virtual", "--no-lockscreen", "--no-global-shortcuts",
                             "--no-kactivities", "--socket", env["WAYLAND_DISPLAY"]])
        wait_for(lambda: (runtime / env["WAYLAND_DISPLAY"]).is_socket()
                 and call("qdbus6", "org.kde.KWin", "/Scripting", check=False).returncode == 0,
                 True, "private KWin ready")
        assert child.poll() is None
        return child

    def script_loaded(name):
        return call("qdbus6", "org.kde.KWin", "/Scripting",
                    "org.kde.kwin.Scripting.isScriptLoaded", name).stdout.strip() == "true"

    def leave_script_id_gap():
        script = state / "idle.js"
        script.write_text("// This fixture has no window or keyboard actions.\n")
        first, retained = "logilux-fixture-first", "logilux-fixture-retained"
        script_ids = [int(call("qdbus6", "org.kde.KWin", "/Scripting",
                               "org.kde.kwin.Scripting.loadScript",
                               str(script), name).stdout.strip()) for name in (first, retained)]
        assert script_ids[0] >= 0 and script_ids[1] > script_ids[0], script_ids
        call("qdbus6", "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting.unloadScript", first)
        wait_for(lambda: script_loaded(first), False, "earlier KWin script removed")
        assert script_loaded(retained)
        return retained, f"/Scripting/Script{script_ids[1]}"

    try:
        kwin = compositor("kwin")
        retained_script, retained_path = leave_script_id_gap()
        service_state = state / "service"
        service = spawn("daemon", [binary, "daemon", "--state-dir", service_state])
        wait_for((service_state / "service.sock").is_socket, True, "service socket")

        fallback = create_profile(service_state, "Desktop")
        request(service_state, "SelectProfile", {"id": fallback})
        konsole = Path(shutil.which("konsole")).resolve()
        linked = create_profile(service_state, "Terminal", str(konsole))
        state_path = service_state.resolve()
        script_names = [f"logilux-focus:{state_path}",
                        *(f"logilux-focus-slot-{index}:{state_path}" for index in range(1, 8))]

        def loaded():
            return any(script_loaded(name) for name in script_names)

        def verify_retained_script():
            assert script_loaded(retained_script)
            interfaces = call("qdbus6", "org.kde.KWin", retained_path).stdout
            assert "org.kde.kwin.Script.run" in interfaces, interfaces

        def observe(expected, detection="ready", persistent=None):
            def observed():
                snapshot = request(service_state, "Snapshot")["Snapshot"]
                return tuple(snapshot[key] for key in ("foreground_profile", "application_detection", "persistent_profile", "selected"))
            wait_for(observed, (expected, detection, persistent, fallback), "Wayland profile snapshot")

        observe(None)
        assert loaded()
        terminal = spawn("terminal", [konsole, "--separate", "-e", "sleep", "25"])
        observe(linked)
        names = [entry.split() for entry in call("busctl", "--user", "--no-legend", "--no-pager", "list").stdout.splitlines()]
        endpoint = next(fields[0] for fields in names if fields[0].startswith(":") and fields[1] == str(service.pid))
        call("qdbus6", endpoint, "/io/github/jonasthim/Logilux/ApplicationFocus",
             "io.github.jonasthim.Logilux.ApplicationFocus.Observe", "99999", "0")
        time.sleep(0.35)
        observe(linked)
        request(service_state, "SetPersistentProfile", {"id": fallback})
        observe(None, persistent=fallback)
        request(service_state, "SetPersistentProfile", {"id": None})
        observe(linked)
        request(service_state, "DeleteProfile", {"id": linked})
        observe(None, detection="unconfigured")
        wait_for(loaded, False, "last application link removed all Logilux scripts")
        verify_retained_script()
        linked = create_profile(service_state, "Terminal", str(konsole))
        observe(linked)

        steam = create_profile(service_state, "Steam game", "steam:730")
        steam_window = spawn("steam-terminal", [konsole, "--separate", "-e", "sleep", "25"],
                             {"SteamAppId": "730", "SteamGameId": "730", "STEAM_COMPAT_APP_ID": "730"})
        observe(steam)
        request(service_state, "Shutdown")
        assert service.wait(timeout=6) == 0
        wait_for(loaded, False, "focus scripts removed before service restart")
        verify_retained_script()
        service = spawn("restarted-daemon", [binary, "daemon", "--state-dir", service_state])
        wait_for(loaded, True, "service reloads KWin script before any client connects")
        observe(steam)
        NativeSession.stop_process(steam_window)
        observe(linked)

        NativeSession.stop_process(terminal)
        observe(None)
        NativeSession.stop_process(kwin)
        observe(None, detection="unavailable")
        compositor("restarted-kwin")
        terminal = spawn("new-terminal", [konsole, "--separate", "-e", "sleep", "25"])
        observe(linked)
        assert loaded()
        request(service_state, "Shutdown")
        assert service.wait(timeout=6) == 0
        wait_for(loaded, False, "focus script removed on service shutdown")
        return {"executable_path": True, "foreign_bus_callback_ignored": True, "exit_fallback": True,
                "persistent_override": True, "display_loss_fallback": True,
                "steam_id_selected_from_focused_process": True, "background_monitor_started_on_restart": True,
                "script_id_gap_recovered": True, "last_link_unloaded_script": True, "compositor_reconnect": True, "shutdown_unloaded_script": True}
    finally:
        for child in reversed(children):
            NativeSession.stop_process(child)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/logilux")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--private-bus", action="store_true", help=argparse.SUPPRESS)
    args = parser.parse_args()
    if not args.private_bus:
        os.execvp("dbus-run-session", ["dbus-run-session", "--", sys.executable, __file__, *sys.argv[1:], "--private-bus"])
    for tool in ("kwin_wayland", "konsole", "qdbus6", "busctl"):
        if not shutil.which(tool):
            parser.error(f"Install {tool} to run KWin acceptance")
    args.out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="logilux-kwin-focus-") as temporary:
        results = exercise(args.binary.resolve(), args.out.resolve(), Path(temporary))
    results["state_removed"] = not Path(temporary).exists()
    (args.out / "result.json").write_text(json.dumps(results, indent=2) + "\n")
    print(json.dumps(results))
