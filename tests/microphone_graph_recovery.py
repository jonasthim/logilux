#!/usr/bin/env python3
"""Verify microphone processing and status while a private PipeWire graph changes rate."""
import argparse
import array
import itertools
import json
import os
from pathlib import Path
import re
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time

from in_place_audio import capture_command, command, endpoints, node_record, running_client
from microphone_leases import input_fixture, voice_config
from microphone_release_handoff import spectrum, wait_for

PROTOCOL = int(re.search(r"^pub const VERSION: u32 = ([0-9]+);", (
    Path(__file__).resolve().parents[1] / "src/protocol.rs"
).read_text(), re.M)[1])
RECOVERY_GRAPH_RATES = (88200, 176400, 192000, 32000, 24000, 22050, 16000)
UNSUPPORTED_RATE = 12000


def graph_rate(rate):
    command("pw-metadata", "-n", "settings", "0", "clock.force-rate", str(rate))

    def active():
        output = command("pw-top", "-b", "-n", "2")
        return any(len(fields) > 4 and fields[0] == "R" and fields[3] == str(rate)
                   for fields in (line.split() for line in output.splitlines()))

    wait_for(active, f"PipeWire graph did not reach {rate} Hz")


def lease_instance(source):
    clients = [row["info"]["props"] for row in json.loads(command("pw-dump"))
               if row["type"] == "PipeWire:Interface:Client"]
    instances = [client["logilux.mic.instance"] for client in clients
                 if client.get("logilux.mic.source") == source]
    assert len(instances) <= 1, instances
    return next(iter(instances), None)


def verify_unforced(cli, request, target, stop_service, original_routes):
    source = "logilux_unforced_source"
    target = dict(target, source=source)

    def routes():
        return endpoints(), [command("pactl", f"get-default-{kind}") for kind in ("sink", "source")]

    wait_for(lambda: routes() == original_routes, "The forced-rate fixture did not restore its private routes")
    rates = [48000, 96000, *RECOVERY_GRAPH_RATES, UNSUPPORTED_RATE]
    allowed = " ".join(map(str, rates))
    command("pw-metadata", "-n", "settings", "0", "clock.allowed-rates", f"[ {allowed} ]")
    command("pw-metadata", "-n", "settings", "0", "clock.force-rate", "0")
    module = command("pactl", "load-module", "module-remap-source", "master=logilux_qa_baseline.monitor",
                     f"source_name={source}", "use_master_format=false", "channels=1", "channel_map=aux0",
                     "remix=false", "source_properties=media.class=Audio/Source")

    def phase():
        return request("Snapshot")["voice"]["phase"]

    def actual_rate(rate):
        def running():
            output = command("pw-top", "-b", "-n", "2")
            return any(fields[0] == "R" and fields[3] == str(rate) and fields[-1] == "logilux_qa_baseline"
                       for fields in (line.split() for line in output.splitlines()) if len(fields) > 4)
        wait_for(running, f"The unforced fixture graph did not reach {rate} Hz")
        settings = command("pw-metadata", "-n", "settings", "0")
        assert "key:'clock.rate' value:'48000'" in settings, settings
        assert "key:'clock.force-rate' value:'0'" in settings, settings

    def capture(rate):
        args = ["parec", "--raw", f"--rate={rate}", "--channels=1", "--channel-map=aux0", f"--device={source}",
                f"--property=node.rate=1/{rate}", "--property=node.name=logilux_rate_capture"]
        return running_client(args, stdout=subprocess.DEVNULL)

    def processed(previous=None):
        def active():
            if phase() == "Processing":
                instance = lease_instance(source)
                if instance != previous:
                    return instance
        return wait_for(active, "The running graph did not acquire the expected microphone effects lease")

    try:
        wait_for(lambda: node_record(source), "The unforced fixture source did not appear")
        unforced_routes = routes()
        cli("profiles", "list")
        with capture(48000):
            actual_rate(48000)
            status = request("StartMicrophone", target)["voice"]
            assert status["in_place"] and status["output"] == source, status
            initial = processed()
        wait_for(lambda: phase() == "Waiting for audio", "Closing the recorder did not leave the effects waiting")
        with capture(96000):
            actual_rate(96000)
            previous_lease = processed(initial)
        wait_for(lambda: phase() == "Waiting for audio", "Closing the second recorder did not leave the effects waiting")
        for rate in RECOVERY_GRAPH_RATES:
            with capture(rate):
                actual_rate(rate)
                previous_lease = processed(previous_lease)
                assert previous_lease != initial
            wait_for(lambda: phase() == "Waiting for audio", f"Closing the {rate} Hz recorder did not leave the effects waiting")
        with capture(UNSUPPORTED_RATE):
            actual_rate(UNSUPPORTED_RATE)
            wait_for(lambda: lease_instance(source) is None,
                     "The unsupported automatic rate did not release its effects lease")
            # Keep the unsupported recording alive through several recovery probes.
            deadline = time.monotonic() + 1
            while time.monotonic() < deadline:
                instance = lease_instance(source)
                assert instance is None, ("A microphone lease was opened at 12 kHz", instance)
                time.sleep(0.025)
        with capture(48000):
            actual_rate(48000)
            processed(previous_lease)
        wait_for(lambda: phase() == "Waiting for audio", "Closing the recovered recorder did not leave the effects waiting")
        with capture(UNSUPPORTED_RATE):
            actual_rate(UNSUPPORTED_RATE)
            wait_for(lambda: phase() == "Failed", "The unsupported running rate was not reported")
            assert routes() == unforced_routes
        print(json.dumps({"unforced_graph_rates": rates,
                          "stale_lease_replaced": True, "transient_recovery": True,
                          "unsupported_rate_reported": UNSUPPORTED_RATE}))
    finally:
        stop_service()
        command("pactl", "unload-module", module)
        wait_for(lambda: routes() == original_routes, "The unforced fixture did not restore its private routes")


def stop_with_delayed_retirement(request, runtime, delay):
    pid = int(os.environ["LOGILUX_PRIVATE_WP_PID"])
    environment = (Path("/proc") / str(pid) / "environ").read_bytes().split(b"\0")
    assert f"PIPEWIRE_RUNTIME_DIR={runtime}".encode() in environment
    resume = threading.Timer(delay, os.kill, args=(pid, signal.SIGCONT))
    os.kill(pid, signal.SIGSTOP)
    started = time.monotonic()
    try:
        resume.start()
        status = request("StopMicrophone")["voice"]
        return status, time.monotonic() - started
    finally:
        resume.cancel()
        os.kill(pid, signal.SIGCONT)


def verify(binary, expect_virtual=False, expect_dsp_readback=False, delay_stop_retirement=False):
    runtime = Path(os.environ["PIPEWIRE_RUNTIME_DIR"])
    assert runtime.parent.name.startswith("logilux-audio-qa-")
    assert os.environ["LOGILUX_PRIVATE_AUDIO"] == os.environ["LOGILUX_PRIVATE_EQ_LEASES"] == "1"
    build = command(binary.with_name("logilux-audio"), "--version").split()[-1]
    state = runtime.parent / "microphone-rate-state"
    service = state / "service.sock"
    source = "logilux_graph_rate_source"
    recorder = "logilux_graph_rate_recorder"
    device = "fixture-rate-device"
    sequence = itertools.count(1)

    def cli(*args):
        return command(binary, *args, "--state-dir", str(state))

    def request(op, body=None):
        query = dict(request=dict(op=op), version=PROTOCOL, id=next(sequence), client_version=build)
        if body is not None:
            query["request"]["data"] = body
        with socket.socket(socket.AF_UNIX) as connection:
            connection.settimeout(8)
            connection.connect(str(service))
            connection.sendall(json.dumps(query).encode() + b"\n")
            with connection.makefile("rb") as lines:
                response = json.loads(lines.readline())
        assert response["id"] == query["id"] and response["service_version"] == build, response
        result = response["result"]
        assert "Ok" in result, result
        if op == "RestartMicrophone":
            return {"voice": result["Ok"]["MicrophoneRestarted"]}
        if op in ("MicrophoneStatus", "StopMicrophone"):
            return {"voice": result["Ok"]["MicrophoneStatus"]}
        return result["Ok"]["Snapshot"]

    def defaults():
        return [command("pactl", f"get-default-{kind}") for kind in ("sink", "source")]

    def serial(name):
        return node_record(name)["info"]["props"]["object.serial"]

    def stop_service():
        if service.exists():
            cli("stop")
            wait_for(lambda: not service.exists(), "Private service did not exit")

    original_routes = (endpoints(), defaults())
    with input_fixture(runtime, source, "aux0"):
        initial_endpoints, initial_defaults = endpoints(), defaults()
        source_identity = serial(source)
        try:
            cli("profiles", "create", "Changing microphone graph rate")
            profile = json.loads(cli("profiles", "list"))[0]
            voice = voice_config(0.)
            profile["devices"][device] = dict(
                dpi=[400, 800], active_dpi=0, report_rate=1000,
                lighting=dict(effect="Off", color=[210, 246, 90], brightness=100, period_ms=3000),
                headset=dict(sidetone=0, sleep_minutes=15, volume=70, microphone_gain=100, microphone_muted=False),
                eq=[0] * 10, voice=voice,
            )
            target = dict(source=source, profile_id=profile["id"], device_id=device)
            capture = [*capture_command(source), "--channel-map=aux0", f"--property=node.name={recorder}"]

            def save(character, boost=0., bypass=False):
                voice["character"] = character
                voice["bypass"] = bypass
                voice["blue_voice"]["hard_limiter"]["boost"] = boost
                saved = request("SaveProfile", dict(profile=profile, expected_revision=profile["revision"]))
                profile["revision"] = saved["profiles"][0]["revision"]
                target["expected_revision"] = profile["revision"]

            def start(op):
                status = request(op, target)["voice"]
                assert status["in_place"] and status["output"] == source, status
                if expect_dsp_readback:
                    graph = lease_instance(source)
                    assert graph is not None, "A direct lease must be present after successful startup"
                    record = json.loads((state / f"direct-mic-{graph}.json").read_text())
                    assert record.get("receipt_required"), "The test did not use DSP activation readback"

            def wait_for_failed_graph():
                def failed():
                    status = request("Snapshot")["voice"]
                    if status["phase"] == "Failed":
                        assert not status.get("in_place_meter") and status["peak"] == 0, status
                        return status["error"]
                    return None
                error = wait_for(failed, "The service did not report the lost effects graph")
                assert "Could not restore the PipeWire microphone effects" in error, error

            with tempfile.TemporaryFile(dir=runtime) as recording, running_client(capture, stdout=recording):
                capture_identity = wait_for(lambda: serial(recorder), "Original recorder not connected")

                def measure():
                    levels = spectrum(recording, (375, 305, 445))
                    assert serial(recorder) == capture_identity and serial(source) == source_identity
                    assert endpoints() == initial_endpoints and defaults() == initial_defaults
                    return levels

                def dry():
                    levels = measure()
                    assert levels["375.00"] > 3200 and max(levels["305.00"], levels["445.00"]) < 100, levels

                if expect_virtual:
                    dry()
                    save("robot")
                    status = request("StartMicrophone", target)["voice"]
                    assert not status["in_place"] and status["output"].startswith("logilux_microphone"), status
                    assert lease_instance(source) is None
                    assert not list(state.glob("direct-mic-*.json")), list(state.iterdir())
                    try:
                        with tempfile.TemporaryFile(dir=runtime) as processed_recording, running_client(
                            capture_command(status["output"]), stdout=processed_recording,
                        ):
                            levels = spectrum(processed_recording, (375, 305, 445))
                            assert min(levels["305.00"], levels["445.00"]) > 600, levels
                            original = spectrum(recording, (375, 305, 445))
                            assert original["375.00"] > 3200 and max(
                                original["305.00"], original["445.00"],
                            ) < 100, original
                    finally:
                        request("StopMicrophone")
                    wait_for(lambda: endpoints() == initial_endpoints, "The virtual endpoint did not retire")
                    dry()
                    print(json.dumps({"fallback_to_virtual": True, "original_recorder_dry": True,
                                      "defaults_unchanged": True, "robot": levels}))
                    return

                def verify_peak():
                    # Wait out any PCM queued before the latest effects update.
                    measure()
                    end = os.fstat(recording.fileno()).st_size & ~1
                    samples = array.array("h", os.pread(recording.fileno(), 19200, end - 19200))
                    if sys.byteorder != "little":
                        samples.byteswap()
                    recorded = max(map(abs, samples)) / 32768

                    def active_peak():
                        status = request("MicrophoneStatus")["voice"]
                        if status["phase"] == "Processing" and status.get("in_place_meter"):
                            assert status["frames"] > 0, status
                            assert status["settings"]["device_id"] == device, status
                            return status["peak"]
                    reported = wait_for(active_peak, "The direct microphone meter did not read the processed graph")
                    assert recorded > 0.02 and abs(recorded - reported) < 0.02, (recorded, reported)
                    return dict(recorded=recorded, reported=reported)

                def processed(previous_lease=None):
                    def observe():
                        status = request("Snapshot")["voice"]
                        assert status["phase"] != "Failed", status
                        levels = measure()
                        if (status["phase"] == "Processing" and status.get("in_place_meter")
                                and status["peak"] > 0 and min(levels["305.00"], levels["445.00"]) > 600):
                            instance = lease_instance(source)
                            if instance != previous_lease:
                                return instance
                    return wait_for(observe, "Robot audio and processing status did not recover")

                graph_rate(96000)
                dry()
                save("robot")
                start("StartMicrophone")
                processed()
                if delay_stop_retirement:
                    stopped, elapsed = stop_with_delayed_retirement(request, runtime, 1.85)
                    assert 1.85 <= elapsed < 4, (elapsed, stopped)
                    assert stopped["phase"] == "Stopped", ("Stop while WirePlumber was delayed", stopped)
                    print(json.dumps({"delayed_retirement_seconds": round(elapsed, 3), "phase": stopped["phase"]}))
                    dry()
                    assert lease_instance(source) is None

                    start("StartMicrophone")
                    processed()
                    unconfirmed, elapsed = stop_with_delayed_retirement(request, runtime, 5)
                    assert elapsed < 4.5 and unconfirmed["phase"] == "Failed", (elapsed, unconfirmed)
                    assert unconfirmed["error"] and list(state.glob("direct-mic-*.json")), unconfirmed
                    stopped = request("StopMicrophone")["voice"]
                    assert stopped["phase"] == "Stopped" and not stopped["error"], stopped
                    assert not list(state.glob("direct-mic-*.json"))
                    dry()
                    assert lease_instance(source) is None
                    print(json.dumps({"unconfirmed_after_seconds": round(elapsed, 3), "verified_after_retry": True}))
                else:
                    stopped = request("StopMicrophone")["voice"]
                assert stopped["phase"] == "Stopped", ("Stop after processing at 96 kHz", stopped)
                assert not stopped.get("in_place_meter") and stopped["peak"] == 0, stopped

                graph_rate(48000)
                save("off", bypass=True)
                start("StartMicrophone")
                dry()
                dry_peak = verify_peak()
                assert request("Snapshot")["voice"]["effects_bypassed"]
                save("robot")
                start("RestartMicrophone")
                initial_lease = processed()
                character_peak = verify_peak()
                save("robot", boost=6.)
                start("RestartMicrophone")
                boosted_peak = verify_peak()
                assert 1.85 < boosted_peak["reported"] / character_peak["reported"] < 2.10, (
                    character_peak, boosted_peak,
                )
                assert lease_instance(source) == initial_lease
                save("robot")
                restart_peak = None
                if restart_file := os.environ.get("LOGILUX_PRIVATE_WP_RESTART"):
                    restart = Path(restart_file)
                    assert restart == runtime.parent / "restart-wireplumber", restart
                    restart.touch()
                    initial_lease = processed(initial_lease)
                    restart_peak = verify_peak()
                    status = request("MicrophoneStatus")["voice"]
                    assert status["settings"]["update_pending"], status
                    assert abs(restart_peak["reported"] - boosted_peak["reported"]) < 0.02, (
                        restart_peak, boosted_peak,
                    )
                start("RestartMicrophone")
                graph_rate(96000)
                high_rate_lease = processed(initial_lease)
                graph_rate(48000)
                normal_rate_lease = processed(high_rate_lease)
                assert normal_rate_lease != initial_lease

                previous_lease = normal_rate_lease
                for rate in RECOVERY_GRAPH_RATES:
                    graph_rate(rate)
                    previous_lease = processed(previous_lease)
                    assert previous_lease != initial_lease

                graph_rate(UNSUPPORTED_RATE)
                wait_for(lambda: lease_instance(source) is None,
                         "The unsupported rate did not release the old microphone graph")
                graph_rate(48000)
                transient_recovery = processed(previous_lease)

                graph_rate(UNSUPPORTED_RATE)
                wait_for_failed_graph()
                dry()

                graph_rate(48000)
                start("StartMicrophone")
                recovered_lease = processed(transient_recovery)
                command("pw-metadata", "-n", "settings", "0", "clock.force-rate", "0")
                command("pw-metadata", "-d", "-n", "settings", "0", "clock.rate")
                wait_for_failed_graph()
                dry()

                command("pw-metadata", "-n", "settings", "0", "clock.rate", "48000")
                start("StartMicrophone")
                processed(recovered_lease)
                graph_rate(UNSUPPORTED_RATE)
                wait_for(lambda: lease_instance(source) is None,
                         "The interrupted test did not release its microphone graph")
                started_stop = time.monotonic()
                stopped = request("StopMicrophone")["voice"]
                assert stopped["phase"] == "Stopped" and time.monotonic() - started_stop < 2, stopped
                assert not stopped.get("in_place_meter") and stopped["peak"] == 0, stopped
                graph_rate(48000)
                dry()
                assert lease_instance(source) is None

            start("StartMicrophone")
            def idle():
                status = request("MicrophoneStatus")["voice"]
                if status["phase"] == "Waiting for audio":
                    return status

            waiting = wait_for(idle, "The microphone did not settle with the recorder closed")
            assert not waiting.get("in_place_meter") and waiting["peak"] == 0, waiting
            command("pw-metadata", "-n", "settings", "0", "clock.force-rate", str(UNSUPPORTED_RATE))
            wait_for_failed_graph()
            assert serial(source) == source_identity
            assert endpoints() == initial_endpoints and defaults() == initial_defaults
            print(json.dumps({"retained_capture": capture_identity, "unsupported_rate": UNSUPPORTED_RATE,
                              "supported_rates": [*RECOVERY_GRAPH_RATES, 48000, 96000], "dry_after_stop": True,
                              "lost_idle_graph_reported": True, "missing_clock_reported": True,
                              "direct_meter_dry": dry_peak, "direct_meter_robot": character_peak,
                              "direct_meter_boosted_robot": boosted_peak,
                              "applied_effects_after_policy_restart": restart_peak,
                              "transient_recovery": True, "recovery_cancelled_by_stop": True}))
        finally:
            stop_service()

    verify_unforced(cli, request, target, stop_service, original_routes)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Check recovery on a private PipeWire server.")
    parser.add_argument("binary", type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--expect-virtual", action="store_true")
    mode.add_argument("--expect-dsp-readback", action="store_true")
    parser.add_argument("--delay-stop-retirement", action="store_true")
    args = parser.parse_args()
    verify(args.binary.resolve(), args.expect_virtual, args.expect_dsp_readback, args.delay_stop_retirement)
