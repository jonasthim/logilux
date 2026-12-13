#!/usr/bin/env python3
"""Verify microphone processing and status while a private PipeWire graph changes rate."""
import itertools
import json
import os
from pathlib import Path
import socket
import sys
import tempfile

from in_place_audio import capture_command, command, endpoints, node_record, running_client
from microphone_leases import input_fixture, voice_config
from microphone_release_handoff import spectrum, wait_for


def graph_rate(rate):
    command("pw-metadata", "-n", "settings", "0", "clock.force-rate", str(rate))

    def active():
        output = command("pw-top", "-b", "-n", "2")
        return any(len(fields) > 4 and fields[0] == "R" and fields[3] == str(rate)
                   for fields in (line.split() for line in output.splitlines()))

    wait_for(active, f"PipeWire graph did not reach {rate} Hz")


def verify(binary):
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
        query = dict(request=dict(op=op), version=24, id=next(sequence), client_version=build)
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
        return result["Ok"]["Snapshot"]

    def defaults():
        return [command("pactl", f"get-default-{kind}") for kind in ("sink", "source")]

    def serial(name):
        return node_record(name)["info"]["props"]["object.serial"]

    with input_fixture(runtime, source, "aux0"):
        initial_endpoints, initial_defaults = endpoints(), defaults()
        source_identity = serial(source)
        try:
            cli("profiles", "create", "High sample-rate input")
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

            def save(character):
                voice["character"] = character
                saved = request("SaveProfile", dict(profile=profile, expected_revision=profile["revision"]))
                profile["revision"] = saved["profiles"][0]["revision"]

            def start(op):
                status = request(op, target)["voice"]
                assert status["in_place"] and status["output"] == source, status

            def wait_for_failed_graph():
                def failed():
                    status = request("Snapshot")["voice"]
                    return status["error"] if status["phase"] == "Failed" else None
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

                def processed(previous_lease=None):
                    def observe():
                        status = request("Snapshot")["voice"]
                        assert status["phase"] != "Failed", status
                        levels = measure()
                        if status["phase"] == "Processing" and min(levels["305.00"], levels["445.00"]) > 600:
                            instance = lease_instance()
                            if instance != previous_lease:
                                return instance
                    return wait_for(observe, "Robot audio and processing status did not recover")

                def lease_instance():
                    clients = [row["info"]["props"] for row in json.loads(command("pw-dump"))
                               if row["type"] == "PipeWire:Interface:Client"]
                    instances = [client["logilux.mic.instance"] for client in clients
                                 if client.get("logilux.mic.source") == source]
                    assert len(instances) <= 1, instances
                    return next(iter(instances), None)

                graph_rate(96000)
                dry()
                save("robot")
                start("StartMicrophone")
                processed()
                request("StopMicrophone")

                graph_rate(48000)
                save("off")
                start("StartMicrophone")
                dry()
                save("robot")
                start("RestartMicrophone")
                initial_lease = processed()
                graph_rate(96000)
                high_rate_lease = processed(initial_lease)
                graph_rate(48000)
                assert processed(high_rate_lease) != initial_lease

                graph_rate(32000)
                wait_for_failed_graph()
                dry()

                graph_rate(48000)
                start("StartMicrophone")
                recovered_lease = processed()
                command("pw-metadata", "-n", "settings", "0", "clock.force-rate", "0")
                command("pw-metadata", "-d", "-n", "settings", "0", "clock.rate")
                wait_for_failed_graph()
                dry()

                command("pw-metadata", "-n", "settings", "0", "clock.rate", "48000")
                start("StartMicrophone")
                processed(recovered_lease)
                request("StopMicrophone")
                dry()

            start("StartMicrophone")
            wait_for(lambda: request("Snapshot")["voice"]["phase"] == "Waiting for audio",
                     "The microphone did not settle with the recorder closed")
            command("pw-metadata", "-n", "settings", "0", "clock.force-rate", "32000")
            wait_for_failed_graph()
            assert serial(source) == source_identity
            assert endpoints() == initial_endpoints and defaults() == initial_defaults
            print(json.dumps({"retained_capture": capture_identity, "unsupported_rate": 32000,
                              "supported_rates": [48000, 96000], "dry_after_stop": True,
                              "lost_idle_graph_reported": True, "missing_clock_reported": True}))
        finally:
            if service.exists():
                cli("stop")
                wait_for(lambda: not service.exists(), "Private service did not exit")


if __name__ == "__main__":
    verify(Path(sys.argv[1]).resolve())
