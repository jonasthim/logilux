#!/usr/bin/env python3
"""Restart the owned policy manager while the same PipeWire devices stay live."""
import argparse
import array
import math
import tempfile
from contextlib import ExitStack
import json
import os
from pathlib import Path
import time
import uuid

from in_place_audio import (
    command, endpoints, eq_spec, playback_lease, rms_amplitude, running_client, set_graph,
)


def until(predicate, message):
    deadline = time.monotonic() + 6
    while time.monotonic() < deadline:
        if result := predicate():
            return result
        time.sleep(.025)
    raise AssertionError(message)


def snapshot(inspector, sink):
    return json.loads(command(inspector, "--inspect", sink))


def marker(state):
    markers = state["markers"]
    assert len(markers) <= 1, markers
    return markers[0] if markers else None


def main(helper, inspector, idle=False, suspended=False):
    runtime = Path(os.environ["PIPEWIRE_RUNTIME_DIR"])
    assert runtime.parent.name.startswith("logilux-audio-qa-")
    assert os.environ["LOGILUX_PRIVATE_AUDIO"] == os.environ["LOGILUX_PRIVATE_EQ_LEASES"] == "1"
    restart = Path(os.environ["LOGILUX_PRIVATE_WP_RESTART"])
    assert restart.parent == runtime.parent
    sink = "logilux_restart_pipe"
    fifo = runtime / "restart-sink.fifo"
    command("pactl", "load-module", "module-pipe-sink", f"sink_name={sink}",
            f"file={fifo}", "format=s16le", "rate=48000", "channels=2",
            "sink_properties=priority.session=-200")
    inspect = lambda: snapshot(inspector, sink)
    audio = runtime / "restart-fixture.raw"
    tone = array.array("h", (int(8000 * math.sin(2 * math.pi * i / 48))
                              for i in range(48) for _ in range(2)))
    audio.write_bytes(tone.tobytes() * (240 * 1000))
    player = ["paplay", "--raw", "--format=s16le", "--rate=48000", "--channels=2",
              f"--device={sink}", "--property=node.name=logilux_restart_player",
              "--latency-msec=25", str(audio)]
    independent = json.dumps({"nodes": [{"type": "builtin", "label": "linear",
                                         "name": "restart-test", "control": {"Mult": 0.5}}]})
    graph = f"logilux_equalizer_{uuid.uuid4().hex}"
    with (tempfile.TemporaryFile(dir=runtime) as recording,
          running_client(["cat", str(fifo)], stdout=recording),
          ExitStack() as players):
        def sample():
            window = 19200
            before = os.fstat(recording.fileno()).st_size
            # Measure fresh output after the previous graph has drained.
            until(lambda: os.fstat(recording.fileno()).st_size >= before + window * 3,
                  "Playback pipe did not deliver new PCM")
            end = os.fstat(recording.fileno()).st_size
            end -= end % 2
            return rms_amplitude(os.pread(recording.fileno(), window, end - window))
        players.enter_context(running_client(player))
        baseline = sample()
        assert baseline > 2000, baseline
        # Establish live PCM delivery before inspecting the new sink so the
        # initial property read describes its active converter.
        def initial_state():
            state = inspect()
            return state if marker(state) else None

        original = until(initial_state, "Logilux policy failed to start")
        marker_serial = marker(original)
        sink_id = original["selected"]["id"]
        serial = int(original["selected"]["serial"])
        devices = original["endpoints"]
        pulse_devices = endpoints()
        set_graph(sink_id, independent)
        until(lambda: "restart-test:Mult" in inspect()["controls"],
              "Independent effect is missing")
        attenuated = sample()
        assert .45 < attenuated / baseline < .55, (baseline, attenuated)
        # Slot 0 belongs only to this private server, which is destroyed by
        # the harness. Avoid a broad registry query during restart cleanup.
        with playback_lease(helper, sink, serial, graph, disconnected=True):
            assert f"{graph}:eq_1000" in inspect()["controls"]
            boosted = sample()
            assert 1.85 < boosted / attenuated < 2.10, (attenuated, boosted)
            if idle or suspended:
                players.close()
                if suspended:
                    command("pactl", "suspend-sink", sink, "1")
                states = ("suspended",) if suspended else ("idle", "suspended")
                until(lambda: inspect()["state"] in states,
                      "Dormant recovery fixture unexpectedly started playback")
                print("Before restart:", inspect()["state"], flush=True)
            restart.touch(exist_ok=False)
            until(lambda: (current := marker(inspect())) and current != marker_serial,
                  "Replacement WirePlumber did not advertise its policy")
            if suspended:
                command("pactl", "suspend-sink", sink, "0")
            if idle or suspended:
                players.enter_context(running_client(player))
            until(lambda: inspect()["state"] == "running",
                  "The original sink did not resume playback")

            def recovered():
                current = inspect()
                return (current["props_seen"]
                        and not any(control.startswith(graph + ":")
                                    for control in current["controls"]))

            try:
                until(recovered,
                      "Old EQ survived or props were unavailable after restart")
            except AssertionError:
                print(inspect(), flush=True)
                raise
            assert command(helper, "verify-eq-detached",
                           json.dumps(eq_spec(sink, serial, graph, 6.0))) == "Detached"
            restored = sample()
            # A dormant converter can hide the independent graph's controls
            # while continuing to process its audio. Verify its attenuation
            # directly after the old EQ has retired.
            assert .90 < restored / attenuated < 1.10, (attenuated, restored)
        with playback_lease(helper, sink, serial, f"logilux_equalizer_{uuid.uuid4().hex}"):
            assert recovered()
            renewed = sample()
            assert .90 < renewed / boosted < 1.10, (boosted, renewed)
        current = inspect()
        assert current["selected"] == original["selected"]
        assert current["endpoints"] == devices
    assert endpoints() == pulse_devices
    mode = "suspended" if suspended else "idle" if idle else "playing"
    print(json.dumps({"mode": mode, "sink_serial": serial,
                      "baseline_rms": baseline, "independent_rms": attenuated,
                      "eq_rms": boosted, "restored_rms": restored,
                      "renewed_eq_rms": renewed}), flush=True)
    print(f"WirePlumber restarted on the {mode} sink, released the old EQ, and preserved the original sink and independent effect.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("helper")
    parser.add_argument("--inspector", required=True)
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--idle", action="store_true", help="Recover without a playback stream")
    modes.add_argument("--suspended", action="store_true", help="Recover a suspended output")
    args = parser.parse_args()
    main(args.helper, args.inspector, args.idle, args.suspended)
