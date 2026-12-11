#!/usr/bin/env python3
"""Measure the Logilux filters through unchanged endpoints on a private server."""
import array
import json
import math
import os
from pathlib import Path
import subprocess
import sys
import time


def command(*args):
    return subprocess.check_output(args, text=True, timeout=4).strip()


def node_id(name):
    return next(node["id"] for node in json.loads(command("pw-dump"))
                if node["type"] == "PipeWire:Interface:Node"
                and node["info"]["props"].get("node.name") == name)


def endpoints():
    return {kind: sorted(line.split()[1] for line in
                         command("pactl", "list", "short", kind).splitlines())
            for kind in ("sinks", "sources")}


def amplitude(source):
    with subprocess.Popen(
        ["parec", "--raw", "--format=s16le", "--rate=48000", "--channels=1",
         "--latency-msec=25", "--device", source],
        stdout=subprocess.PIPE,
    ) as recorder:
        try:
            recorder.communicate(timeout=0.65)
            raise AssertionError(f"Capture of {source} exited early")
        except subprocess.TimeoutExpired:
            recorder.terminate()
            try:
                pcm, _ = recorder.communicate(timeout=3)
            except subprocess.TimeoutExpired:
                recorder.kill()
                recorder.wait(timeout=2)
                raise
    data = array.array("h")
    data.frombytes(pcm[-min(9600, len(pcm) - len(pcm) % 2):])
    assert len(data) >= 500, (source, len(data))
    return math.sqrt(sum(x * x for x in data) / len(data))


def set_graph(node, graph):
    # A private fixture has exclusive use of slot 0. Production must reserve
    # its own slot and verify ownership before modifying an existing graph.
    props = {"params": ["audioconvert.filter-graph.0", graph]}
    command("pw-cli", "set-param", str(node), "Props", json.dumps(props))


def measure(target, source, graph, expected_range):
    node = node_id(target)
    names = endpoints()
    before = amplitude(source)
    assert before > 2000, (source, before)
    try:
        set_graph(node, graph)
        time.sleep(0.3)
        after = amplitude(source)
        assert node_id(target) == node and endpoints() == names
        assert expected_range[0] < after / before < expected_range[1], (source, before, after)
    finally:
        set_graph(node, None)
    time.sleep(0.3)
    restored = amplitude(source)
    assert 0.90 < restored / before < 1.10, (source, before, restored)
    assert node_id(target) == node and endpoints() == names
    return {"before_rms": before, "filtered_rms": after, "restored_rms": restored,
            "endpoint_id": node, "device_list_unchanged": True}


def main():
    runtime = Path(os.environ["PIPEWIRE_RUNTIME_DIR"])
    assert os.environ.get("LOGILUX_PRIVATE_AUDIO") == "1"
    assert runtime.parent.name.startswith("logilux-audio-qa-")
    microphone, equalizer = Path(sys.argv[1]).read_text().splitlines()
    # Keep a deterministic 125 Hz signal feeding the synthetic microphone.
    writer = """
import array, math, sys
period = array.array('h', (int(8000*math.sin(2*math.pi*i/384)) for i in range(384))).tobytes() * 32
with open(sys.argv[1], 'wb', buffering=0) as fifo:
    while True:
        fifo.write(period)
"""
    tone = runtime / "tone.raw"
    period = array.array("h", (int(8000 * math.sin(2 * math.pi * i / 48))
                               for i in range(48) for _ in range(2)))
    tone.write_bytes(period.tobytes() * 15000)
    fifo = runtime / "mic.fifo"
    modules = []
    children = []
    try:
        modules.append(command(
            "pactl", "load-module", "module-null-sink", "sink_name=logilux_dsp_test_sink",
            "channels=2", "sink_properties=priority.session=-200"))
        modules.append(command(
            "pactl", "load-module", "module-pipe-source", "source_name=logilux_dsp_test_mic",
            f"file={fifo}", "rate=48000", "channels=1", "channel_map=mono",
            "source_properties=priority.session=-200 media.class=Audio/Source"))
        children.append(subprocess.Popen([sys.executable, "-c", writer, str(fifo)]))
        children.append(subprocess.Popen(
            ["paplay", "--raw", "--format=s16le", "--rate=48000", "--channels=2",
             "--device=logilux_dsp_test_sink", "--property=node.name=logilux_dsp_test_player",
             "--latency-msec=25", str(tone)]))
        time.sleep(0.5)
        report = {
            "capture": measure("logilux_dsp_test_mic", "logilux_dsp_test_mic",
                               microphone, (1.85, 2.10)),
            "playback": measure("logilux_dsp_test_player", "logilux_dsp_test_sink.monitor",
                                equalizer, (1.85, 2.10)),
        }
        assert all(child.poll() is None for child in children)
        print(json.dumps(report), flush=True)
    finally:
        for child in reversed(children):
            if child.poll() is None:
                child.terminate()
            try:
                child.wait(timeout=2)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait(timeout=2)
        for module in reversed(modules):
            command("pactl", "unload-module", module)


if __name__ == "__main__":
    main()
