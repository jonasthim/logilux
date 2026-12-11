#!/usr/bin/env python3
"""Restart the owned policy manager while the same PipeWire devices stay live."""
import json
import os
from pathlib import Path
import re
import sys
import time
import uuid

from in_place_audio import command, endpoints, node_record, playback_lease, running_client, set_graph


def until(predicate, message):
    deadline = time.monotonic() + 6
    while time.monotonic() < deadline:
        if result := predicate():
            return result
        time.sleep(.025)
    raise AssertionError(message)


def marker():
    for entry in re.split(r"^[ \t]*id ", command("pw-cli", "ls", "Metadata"), flags=re.MULTILINE):
        if 'metadata.name = "logilux-in-place-eq-v1"' in entry:
            return re.search(r'object.serial = "(\d+)"', entry)[1]
    return None


def main(helper):
    runtime = Path(os.environ["PIPEWIRE_RUNTIME_DIR"])
    assert runtime.parent.name.startswith("logilux-audio-qa-")
    assert os.environ["LOGILUX_PRIVATE_AUDIO"] == os.environ["LOGILUX_PRIVATE_EQ_LEASES"] == "1"
    restart = Path(os.environ["LOGILUX_PRIVATE_WP_RESTART"])
    assert restart.parent == runtime.parent
    marker_serial = until(marker, "Logilux policy failed to start")
    sink = "logilux_qa_baseline"
    original = node_record(sink)
    sink_id = original["id"]
    serial = int(original["info"]["props"]["object.serial"])
    devices = endpoints()
    audio = runtime / "restart-fixture.raw"
    audio.write_bytes(b"\0" * (30 * 48000 * 2 * 2))
    player = ["paplay", "--raw", "--format=s16le", "--rate=48000", "--channels=2",
              f"--device={sink}", "--property=node.name=logilux_restart_player", str(audio)]
    independent = json.dumps({"nodes": [{"type": "builtin", "label": "linear",
                                         "name": "restart-test", "control": {"Mult": 0.5}}]})
    props = lambda: command("pw-cli", "enum-params", str(sink_id), "Props")
    graph = f"logilux_equalizer_{uuid.uuid4().hex}"
    with running_client(player):
        set_graph(sink_id, independent)
        until(lambda: "restart-test:Mult" in props(), "Independent effect is missing")
        try:
            with playback_lease(helper, sink, serial, graph, disconnected=True):
                assert f"{graph}:eq_1000" in props()
                restart.touch(exist_ok=False)
                until(lambda: (current := marker()) and current != marker_serial,
                      "Replacement WirePlumber did not advertise its policy")
                until(lambda: f"{graph}:eq_1000" not in props(), "Old EQ survived the policy restart")
                assert "restart-test:Mult" in props()
            with playback_lease(helper, sink, serial, f"logilux_equalizer_{uuid.uuid4().hex}"):
                assert "restart-test:Mult" in props()
            assert node_record(sink)["id"] == sink_id and endpoints() == devices
        finally:
            set_graph(sink_id, None)
    print("WirePlumber restarted, released the old EQ, and preserved the original sink and independent effect.")


if __name__ == "__main__":
    main(sys.argv[1])
