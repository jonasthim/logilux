#!/usr/bin/env python3
"""Verify Logilux against a private, software-rendered GNOME Wayland session."""

import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

from application_profiles import ROOT, create_profile, request, wait_for
from native_session import NativeSession

ASSETS = ROOT / "assets/gnome-focus"
UUID = json.loads((ASSETS / "metadata.json").read_text())["uuid"]
ENDPOINT = "/io/github/jonasthim/Logilux/GnomeFocus"
METHOD = "io.github.jonasthim.Logilux.GnomeFocus.GetFocusedProcessV1"
DISPLAY = "logilux-gnome"
FIXTURE_UUID = "logilux-qa-focus@fixture.local"
FIXTURE_EXTENSION = """
import Gio from 'gi://Gio';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
export default class FixtureFocus extends Extension {
    enable() {
        this._endpoint = Gio.DBusExportedObject.wrapJSObject(
            '<node><interface name="io.github.jonasthim.Logilux.FixtureFocus">' +
            '<method name="Focus"><arg type="u" direction="in"/><arg type="b" direction="out"/>' +
            '</method></interface></node>', this);
        this._endpoint.export(Gio.DBus.session, '/io/github/jonasthim/Logilux/FixtureFocus');
    }
    disable() {
        this._endpoint?.unexport();
        this._endpoint = null;
    }
    Focus(pid) {
        const window = global.get_window_actors().map(actor => actor.meta_window).find(candidate =>
            candidate.get_pid() === pid && ['Logilux profile fixture', 'Logilux Xwayland fixture']
                .includes(candidate.get_title()));
        if (!window)
            return false;
        Main.overview.hide();
        Main.activateWindow(window);
        return true;
    }
}
"""
GTK_WINDOW = """
import gi
gi.require_version("Gtk", "4.0")
from gi.repository import Gio, Gtk
app = Gtk.Application(flags=Gio.ApplicationFlags.NON_UNIQUE)
app.connect("activate", lambda app: Gtk.ApplicationWindow(
    application=app, title="Logilux profile fixture", default_width=320, default_height=180
).present())
app.run([])
"""


def private_environment(state):
    env = os.environ.copy()
    for key in ("DISPLAY", "XAUTHORITY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET", "DBUS_SESSION_BUS_ADDRESS",
                "DBUS_STARTER_ADDRESS", "DBUS_STARTER_BUS_TYPE", "DBUS_SYSTEM_BUS_ADDRESS",
                "SESSION_MANAGER", "XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID",
                "SteamAppId", "SteamGameId", "STEAM_COMPAT_APP_ID"):
        env.pop(key, None)
    for key, name in (("HOME", "home"), ("XDG_RUNTIME_DIR", "run"), ("XDG_CONFIG_HOME", "config"),
                      ("XDG_CACHE_HOME", "cache"), ("XDG_DATA_HOME", "data")):
        directory = state / name
        directory.mkdir(mode=0o700)
        env[key] = str(directory)
    env.update(XDG_SESSION_TYPE="wayland", XDG_CURRENT_DESKTOP="ubuntu:GNOME",
               LIBGL_ALWAYS_SOFTWARE="1", GSK_RENDERER="cairo", PYTHONDONTWRITEBYTECODE="1",
               PULSE_SERVER=f"unix:{state}/no-audio", PIPEWIRE_RUNTIME_DIR=str(state / "run"))
    return env


def exercise(binary, out, state):
    env = os.environ.copy()
    # GNOME Shell expects a system bus at startup. Keep that traffic on the
    # private bus as well. This container has no system services to activate.
    env["DBUS_SYSTEM_BUS_ADDRESS"] = env["DBUS_SESSION_BUS_ADDRESS"]
    runtime = Path(env["XDG_RUNTIME_DIR"])
    extensions = Path(env["XDG_DATA_HOME"]) / "gnome-shell/extensions"
    shutil.copytree(ASSETS, extensions / UUID)
    helper = extensions / FIXTURE_UUID
    helper.mkdir()
    versions = json.loads((ASSETS / "metadata.json").read_text())["shell-version"]
    (helper / "metadata.json").write_text(json.dumps({
        "uuid": FIXTURE_UUID, "name": "Logilux QA",
        "description": "Focus generated test windows", "shell-version": versions,
    }))
    (helper / "extension.js").write_text(FIXTURE_EXTENSION)
    children = []

    def call(*args, check=True):
        return subprocess.run(args, env=env, capture_output=True, timeout=4, text=True, check=check)

    def spawn(name, command, overrides=None):
        with (out / f"{name}.log").open("w") as log:
            child = subprocess.Popen(command, env=env | (overrides or {}), stdout=log, stderr=log,
                                     start_new_session=True)
        children.append(child)
        return child

    def sample():
        return call("gdbus", "call", "--session", "--dest", "org.gnome.Shell", "--object-path",
                    ENDPOINT, "--method", METHOD, check=False)

    def shell(name):
        child = spawn(name, ["gnome-shell", "--headless", "--wayland", "--virtual-monitor",
                             "1280x800", "--wayland-display", DISPLAY])
        wait_for(lambda: child.poll() is None and (runtime / DISPLAY).is_socket()
                 and sample().returncode == 0, True, "private GNOME Shell and extension ready")
        # A fresh user session can open on the overview before the first window.
        call("gdbus", "call", "--session", "--dest", "org.gnome.Shell", "--object-path",
             "/org/gnome/Shell", "--method", "org.freedesktop.DBus.Properties.Set",
             "org.gnome.Shell", "OverviewActive", "<false>")
        return child

    def daemon(service_state, name, display=DISPLAY):
        child = spawn(name, [binary, "daemon", "--state-dir", service_state],
                      {"WAYLAND_DISPLAY": display})
        wait_for((service_state / "service.sock").is_socket, True, "service socket")
        return child

    service_state = state / "service"

    def observe(expected, detection="ready", persistent=None, path=service_state):
        def observed():
            snapshot = request(path, "Snapshot")["Snapshot"]
            return tuple(snapshot[key] for key in ("foreground_profile", "application_detection",
                                                   "persistent_profile"))
        wait_for(observed, (expected, detection, persistent), "GNOME profile snapshot")

    def gtk(name, **extra):
        return spawn(name, [sys.executable, "-c", GTK_WINDOW],
                     {"WAYLAND_DISPLAY": DISPLAY, "GDK_BACKEND": "wayland"} | extra)

    def focus(child):
        def accepted():
            return call("gdbus", "call", "--session", "--dest", "org.gnome.Shell", "--object-path",
                        "/io/github/jonasthim/Logilux/FixtureFocus", "--method",
                        "io.github.jonasthim.Logilux.FixtureFocus.Focus", str(child.pid),
                        check=False).stdout.strip() == "(true,)"
        wait_for(accepted, True, f"fixture window for process {child.pid}")
        wait_for(lambda: bool(re.search(rf"uint32 {child.pid}\b", sample().stdout)),
                 True, "extension reports the focused window PID")

    try:
        call("gsettings", "set", "org.gnome.shell", "disable-user-extensions", "false")
        call("gsettings", "set", "org.gnome.shell", "enabled-extensions", f"['{UUID}', '{FIXTURE_UUID}']")
        compositor = shell("shell")
        service = daemon(service_state, "daemon")
        fallback = create_profile(service_state, "Desktop")
        request(service_state, "SelectProfile", {"id": fallback})
        linked = create_profile(service_state, "Native app", str(Path(sys.executable).resolve()))
        steam = create_profile(service_state, "Example game", "steam:730")
        xterm = Path(shutil.which("xterm")).resolve()
        linked_x11 = create_profile(service_state, "Xwayland app", str(xterm))
        observe(None)

        terminal = gtk("gtk-window")
        focus(terminal)
        observe(linked)
        call("gdbus", "call", "--session", "--dest", "org.gnome.Shell", "--object-path",
             "/org/gnome/Shell", "--method", "org.freedesktop.DBus.Properties.Set",
             "org.gnome.Shell", "OverviewActive", "<true>")
        observe(None)
        focus(terminal)
        observe(linked)
        request(service_state, "SetPersistentProfile", {"id": fallback})
        observe(None, persistent=fallback)
        request(service_state, "SetPersistentProfile", {"id": None})
        observe(linked)
        call("gnome-extensions", "disable", UUID)
        observe(None, detection="unavailable")
        assert sample().returncode != 0
        call("gnome-extensions", "enable", UUID)
        observe(linked)

        other_state = state / "other-service"
        other = daemon(other_state, "other-display-daemon", "unrelated-gnome-display")
        create_profile(other_state, "Native app", str(Path(sys.executable).resolve()))
        observe(None, detection="unavailable", path=other_state)
        request(other_state, "Shutdown")
        assert other.wait(timeout=6) == 0

        NativeSession.stop_process(terminal)
        observe(None)
        game = gtk("steam-window", SteamAppId="730", SteamGameId="730")
        focus(game)
        observe(steam)
        NativeSession.stop_process(game)
        observe(None)

        # Mutter assigns the first free display number to its public Xwayland
        # socket and can reserve another for compatibility services.
        auth = next(runtime.glob(".mutter-Xwaylandauth.*"))
        display = min(int(path.name[1:]) for path in Path("/tmp/.X11-unix").glob("X[0-9]*"))
        xenv = {"DISPLAY": f":{display}", "XAUTHORITY": str(auth)}
        xwindow = spawn("xterm-window", [xterm, "-title", "Logilux Xwayland fixture", "-e", "sleep", "60"], xenv)
        focus(xwindow)
        observe(linked_x11)
        NativeSession.stop_process(xwindow)
        observe(None)

        NativeSession.stop_process(compositor)
        observe(None, detection="unavailable")
        shell("restarted-shell")
        focus(gtk("reconnected-window"))
        observe(linked)
        request(service_state, "Shutdown")
        assert service.wait(timeout=6) == 0
        return {"wayland_pid": True, "xwayland_pid": True, "overview_fallback": True, "steam_priority": True,
                "persistent_override": True, "other_display_rejected": True, "extension_toggle": True,
                "window_exit_fallback": True, "shell_reconnect": True}
    finally:
        for child in reversed(children):
            NativeSession.stop_process(child)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--private-state", type=Path, help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.private_state is not None:
        assert Path(os.environ["HOME"]).parent == args.private_state
        result = exercise(args.binary.resolve(), args.out.resolve(), args.private_state)
        (args.out / "result.json").write_text(json.dumps(result, indent=2) + "\n")
    else:
        if any(Path("/tmp/.X11-unix").glob("X[0-9]*")):
            parser.error("Use the disposable GNOME container with a private Xwayland socket directory")
        args.out.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(prefix="logilux-gnome-focus-") as private:
            state = Path(private)
            subprocess.run(["dbus-run-session", "--", sys.executable, __file__, *sys.argv[1:],
                            "--private-state", private], env=private_environment(state), check=True)
        receipt = args.out / "result.json"
        result = json.loads(receipt.read_text()) | {"state_removed": not state.exists()}
        receipt.write_text(json.dumps(result, indent=2) + "\n")
        print(json.dumps(result))
