#!/usr/bin/env python3
"""Exercise the daemon with a private firmware service and generated USB inventory."""

import concurrent.futures
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time
import uuid


FIRMWARE = "org.freedesktop.fwupd"
WORK = Path("/work")
STARTED = WORK / "inventory-started"
RELEASE = WORK / "inventory-release"
REQUESTED = WORK / "upgrades-requested"
SCENARIO = WORK / "scenario"


def fixture():
    assert os.environ.get("LOGILUX_PRIVATE_FIRMWARE_TEST") == "1"
    import dbus
    import dbus.mainloop.glib
    import dbus.service
    from gi.repository import GLib

    dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
    name = dbus.service.BusName(FIRMWARE, bus=dbus.SessionBus())

    class Firmware(dbus.service.Object):
        @dbus.service.method(FIRMWARE, in_signature="", out_signature="aa{sv}")
        def GetDevices(self):
            STARTED.touch()
            wait_for(RELEASE.exists, "The firmware inventory was never released", timeout=3)
            guid = str(uuid.uuid5(uuid.NAMESPACE_DNS, r"USB\VID_046D&PID_086B"))
            row = {"Guid": dbus.Array([guid], signature="s"),
                   "DeviceId": "1" * 40, "Version": "1.42"}
            if REQUESTED.exists():
                scenario = SCENARIO.read_text()
                if scenario == "fwupd_replaced":
                    row["DeviceId"] = "2" * 40
                if scenario == "fwupd_upgraded":
                    row["Version"] = "1.44"
                if scenario == "fwupd_ambiguous":
                    return [row, {**row, "DeviceId": "2" * 40}]
            return [row]

        @dbus.service.method(FIRMWARE, in_signature="s", out_signature="aa{sv}")
        def GetUpgrades(self, device):
            assert device == "1" * 40
            assert not REQUESTED.exists()
            REQUESTED.touch()
            return [{"Version": "1.43"}]

    firmware = Firmware(name, "/")
    (WORK / "dbus-ready").touch()
    try:
        GLib.MainLoop().run()
    finally:
        firmware.remove_from_connection()


def wait_for(predicate, message, timeout=5):
    deadline = time.monotonic() + timeout
    while not predicate():
        assert time.monotonic() < deadline, message
        time.sleep(.015)


def run(binary):
    assert os.environ.get("LOGILUX_PRIVATE_FIRMWARE_TEST") == "1"
    assert not list(Path("/dev").glob("hidraw*")) and not Path("/dev/snd").exists()
    sysfs = Path("/sys")
    usb = sysfs / "devices/usb5/5-2"
    interface = usb / "5-2:1.0"
    video = sysfs / "class/video4linux/video0"
    bus = sysfs / "bus/usb/devices"
    for path in (interface, video, bus):
        path.mkdir(parents=True)
    for attr, value in (("idVendor", "046d"), ("idProduct", "086b"), ("busnum", "5"), ("devnum", "14")):
        (usb / attr).write_text(value + "\n")
    (bus / "5-2").symlink_to(usb)
    (video / "device").symlink_to(interface)

    env = dict(os.environ, DBUS_SYSTEM_BUS_ADDRESS=os.environ["DBUS_SESSION_BUS_ADDRESS"],
               PULSE_SERVER="unix:/tmp/no-pulse")
    version = subprocess.check_output([binary, "--version"], env=env, text=True, timeout=4).split()[1]
    state = Path("/tmp/firmware-state")
    service = state / "service.sock"

    def request(op, protocol, data=None):
        body = {"op": op}
        if data is not None:
            body["data"] = data
        wire = {"request": body, "version": protocol, "id": 14, "client_version": version}
        with socket.socket(socket.AF_UNIX) as conn:
            conn.settimeout(4)
            conn.connect(str(service))
            conn.sendall(json.dumps(wire).encode() + b"\n")
            with conn.makefile("rb") as reader:
                return json.loads(reader.readline())["result"]

    with (WORK / "daemon.log").open("w") as log, (WORK / "dbus.log").open("w") as buslog:
        daemon = subprocess.Popen([binary, "daemon", "--state-dir", str(state)],
                                  env=env, stdout=log, stderr=log)
        firmware = subprocess.Popen([sys.executable, __file__, "--fwupd"], env=env,
                                    stdout=buslog, stderr=buslog)
        try:
            wait_for(service.is_socket, "Daemon did not bind")
            wait_for((WORK / "dbus-ready").exists, "Firmware test bus did not bind")
            protocol = request("ServiceInfo", 1)["Ok"]["ServiceInfo"]["protocol_version"]
            devices = json.loads(subprocess.check_output([binary, "devices"], env=env, text=True, timeout=4))
            assert len(devices) == 1 and devices[0]["usb_id"] == "046d:086b", devices
            device = {"device_id": devices[0]["id"], "connection_epoch": 0}
            with concurrent.futures.ThreadPoolExecutor(3) as pool:
                for scenario in ("usb_replaced", "fwupd_replaced", "fwupd_upgraded", "fwupd_ambiguous", "stable"):
                    STARTED.unlink(missing_ok=True)
                    RELEASE.unlink(missing_ok=True)
                    REQUESTED.unlink(missing_ok=True)
                    SCENARIO.write_text(scenario)
                    check = pool.submit(request, "FirmwareUpdates", protocol, device)
                    try:
                        wait_for(STARTED.exists, "Daemon did not query the private firmware service")
                        stop = pool.submit(request, "CancelMacro", protocol)
                        duplicate = pool.submit(request, "FirmwareUpdates", protocol, device)
                        assert "Macro stopped" in stop.result(timeout=.75)["Ok"]["Message"]
                        assert "already running" in duplicate.result(timeout=.75)["Err"]["message"]
                        if scenario == "usb_replaced":
                            (usb / "devnum").write_text("15\n")
                    finally:
                        RELEASE.touch()
                    result = check.result(timeout=3)
                    if scenario == "usb_replaced":
                        assert "connection changed" in result["Err"]["message"], result
                    elif scenario in ("fwupd_replaced", "fwupd_upgraded"):
                        assert "Err" in result and "fwupd device changed" in result["Err"]["message"], (scenario, result)
                    else:
                        updates = result["Ok"]["FirmwareUpdates"]
                        assert updates["device_id"] == device["device_id"], updates
                        if scenario == "fwupd_ambiguous":
                            assert updates["updates"] == {"state": "ambiguous"}, updates
                        else:
                            assert updates["updates"]["versions"] == ["1.43"], updates
            request("Shutdown", 1)
            assert daemon.wait(timeout=4) == 0
            print("Macro cancellation stayed available. USB replacement and fwupd identity, "
                  "version and ambiguity changes discarded stale offers. A fresh check succeeded.")
        finally:
            for process in (daemon, firmware):
                if process.poll() is None:
                    process.terminate()
                    try:
                        process.wait(timeout=3)
                    except subprocess.TimeoutExpired:
                        process.kill()
                        process.wait()


def main():
    if sys.argv[1:] == ["--fwupd"]:
        fixture()
    elif len(sys.argv) == 3 and sys.argv[1] == "--inside":
        run(sys.argv[2])
    elif len(sys.argv) == 2:
        script = Path(__file__).resolve()
        binary = Path(sys.argv[1]).resolve(strict=True)
        with tempfile.TemporaryDirectory(prefix="logilux-fwupd-") as directory:
            scratch = Path(directory)
            (scratch / "sys").mkdir()
            (scratch / "home").mkdir()
            command = [
                "bwrap", "--unshare-all", "--die-with-parent", "--clearenv",
                "--setenv", "PATH", "/usr/bin", "--setenv", "HOME", "/work/home",
                "--setenv", "LOGILUX_PRIVATE_FIRMWARE_TEST", "1",
                "--ro-bind", "/usr", "/usr", "--ro-bind", "/etc", "/etc",
                "--ro-bind", str(script), "/verify.py", "--ro-bind", str(binary), "/tested-logilux",
                "--bind", str(scratch), "/work", "--bind", str(scratch / "sys"), "/sys",
                "--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp", "--tmpfs", "/run",
            ]
            for name in ("bin", "lib", "lib64"):
                path = Path("/") / name
                if path.is_symlink():
                    command += ["--symlink", os.readlink(path), str(path)]
                elif path.is_dir():
                    command += ["--ro-bind", str(path), str(path)]
            command += ["dbus-run-session", "--", "/usr/bin/python3", "/verify.py", "--inside", "/tested-logilux"]
            result = subprocess.run(command, timeout=30)
            if result.returncode:
                for name in ("daemon.log", "dbus.log"):
                    log = scratch / name
                    if log.is_file():
                        print(log.read_text(), file=sys.stderr)
                raise SystemExit(result.returncode)
    else:
        raise SystemExit(f"Usage: {sys.argv[0]} path/to/logilux")


if __name__ == "__main__":
    main()
