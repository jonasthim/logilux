#!/usr/bin/env python3
"""Run an explicit QA command against owned audio servers, without host hardware."""
import argparse
import json
import os
from pathlib import Path
import select
import signal
import subprocess
import tempfile
import time


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=Path("target/private-audio"))
    parser.add_argument("--timeout", type=float, default=180)
    parser.add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    command = args.command[1:] if args.command[:1] == ["--"] else args.command
    if not command:
        parser.error("provide a test command after --")
    args.out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="logilux-audio-qa-") as name:
        root = Path(name)
        root.chmod(0o700)
        for part in ("runtime", "config", "state", "cache", "wp"):
            (root / part).mkdir(mode=0o700)
        config = Path("/usr/share/wireplumber/wireplumber.conf").read_text()
        for hardware in ("hardware.audio", "hardware.bluetooth", "hardware.video-capture"):
            expected = f"{hardware} = required"
            if expected not in config:
                raise RuntimeError(f"Unknown WirePlumber configuration: {expected}")
            config = config.replace(expected, f"{hardware} = disabled")
        (root / "wp/wireplumber.conf").write_text(config)
        env = dict(os.environ, XDG_RUNTIME_DIR=str(root / "runtime"),
                   PIPEWIRE_RUNTIME_DIR=str(root / "runtime"), PIPEWIRE_REMOTE="pipewire-0",
                   PULSE_SERVER="unix:" + str(root / "runtime/pulse/native"),
                   PULSE_RUNTIME_PATH=str(root / "runtime/pulse"),
                   XDG_CONFIG_HOME=str(root / "config"), XDG_STATE_HOME=str(root / "state"),
                   XDG_CACHE_HOME=str(root / "cache"), WIREPLUMBER_CONFIG_DIR=str(root / "wp"),
                   LOGILUX_PRIVATE_AUDIO="1")
        # Do not let inherited host client/session configuration select a server.
        for key in ("PIPEWIRE_CONFIG_DIR", "PIPEWIRE_CONFIG_NAME", "PIPEWIRE_NODE",
                    "PIPEWIRE_PROPS", "PULSE_CLIENTCONFIG", "PULSE_COOKIE",
                    "WIREPLUMBER_PROFILE", "DBUS_SESSION_BUS_ADDRESS"):
            env.pop(key, None)
        children, logs = [], []

        def spawn(argv, address=False):
            log = (args.out / (Path(argv[0]).name + ".log")).open("w")
            logs.append(log)
            child = subprocess.Popen(argv, env=env, stdout=subprocess.PIPE if address else log,
                                     stderr=log, start_new_session=True)
            children.append(child)
            return child

        def wait_socket(path):
            end = time.monotonic() + 5
            while not path.exists():
                if time.monotonic() >= end or any(p.poll() is not None for p in children):
                    raise RuntimeError(f"Private server did not create {path.name}")
                time.sleep(.02)

        def call(*argv):
            return subprocess.check_output(argv, env=env, text=True, timeout=4).strip()

        try:
            bus = spawn(["dbus-daemon", "--session", "--nofork", "--print-address=1"], address=True)
            if not select.select([bus.stdout], [], [], 5)[0]:
                raise RuntimeError("Private session bus did not start")
            env["DBUS_SESSION_BUS_ADDRESS"] = bus.stdout.readline().decode().strip()
            if not env["DBUS_SESSION_BUS_ADDRESS"].startswith("unix:"):
                raise RuntimeError("Private session bus returned an invalid address")
            spawn(["pipewire"])
            wait_socket(root / "runtime/pipewire-0")
            spawn(["wireplumber"])
            pulse = spawn(["pipewire-pulse"])
            env["LOGILUX_PRIVATE_PULSE_PID"] = str(pulse.pid)
            wait_socket(root / "runtime/pulse/native")
            call("pactl", "load-module", "module-null-sink", "sink_name=logilux_qa_baseline",
                 "rate=48000", "channels=2", "channel_map=front-left,front-right",
                 "sink_properties=priority.session=0")
            end = time.monotonic() + 5
            while True:
                nodes = json.loads(call("pw-dump"))
                if any(n.get("type") == "PipeWire:Interface:Device" for n in nodes):
                    raise RuntimeError("Hardware device monitor unexpectedly active")
                names = []
                for node in nodes:
                    props = node.get("info", {}).get("props", {})
                    if props.get("media.class") in ("Audio/Sink", "Audio/Source"):
                        name = props.get("node.name", "")
                        if not name.startswith(("logilux_qa_baseline", "auto_null")):
                            raise RuntimeError("Unexpected initial audio node")
                        names.append(name)
                if "logilux_qa_baseline" in names:
                    break
                if time.monotonic() >= end:
                    raise RuntimeError("Synthetic baseline did not register")
                time.sleep(.02)
            before = [call("pactl", "get-default-sink"), call("pactl", "get-default-source")]
            versions = {tool: call(tool, "--version").splitlines()[-1]
                        for tool in ("pipewire", "wireplumber", "pactl")}
            log = (args.out / "tests.log").open("w")
            logs.append(log)
            test = subprocess.Popen(command, env=env, stdout=log, stderr=log,
                                    start_new_session=True)
            children.append(test)
            try:
                result = test.wait(timeout=args.timeout)
            except subprocess.TimeoutExpired:
                raise RuntimeError("Private audio test exceeded its deadline") from None
            after = [call("pactl", "get-default-sink"), call("pactl", "get-default-source")]
            receipt = dict(exit_code=result, versions=versions, defaults_unchanged=before == after,
                           hardware_devices=0, command=command)
            (args.out / "receipt.json").write_text(json.dumps(receipt, indent=2) + "\n")
            if result or before != after:
                raise RuntimeError(f"Private audio test failed; inspect {args.out / 'tests.log'}")
            print("Private audio test passed; defaults unchanged and hardware monitors disabled.")
        finally:
            for child in reversed(children):
                if child.poll() is None:
                    os.killpg(child.pid, signal.SIGTERM)
            for child in reversed(children):
                try:
                    child.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    os.killpg(child.pid, signal.SIGKILL)
                    child.wait()
                if child.stdout is not None:
                    child.stdout.close()
            for log in logs:
                log.close()
    print("Owned servers, session bus and temporary runtime removed.")


if __name__ == "__main__":
    main()
