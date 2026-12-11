#!/usr/bin/env python3
"""Measure the Logilux filters through unchanged endpoints on a private server."""
import array
import argparse
from contextlib import contextmanager
import json
import math
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


TARGETS = (
    ("capture", "logilux_dsp_test_mic", "logilux_dsp_test_mic"),
    ("playback", "logilux_dsp_test_player", "logilux_dsp_test_sink.monitor"),
)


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


def capture_command(source):
    return ["parec", "--raw", "--format=s16le", "--rate=48000", "--channels=1",
            "--latency-msec=25", "--device", source]


def rms_amplitude(pcm):
    data = array.array("h")
    data.frombytes(pcm)
    assert len(data) >= 500, len(data)
    return math.sqrt(sum(x * x for x in data) / len(data))


def amplitude(source):
    with subprocess.Popen(
        capture_command(source),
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
    return rms_amplitude(pcm[:len(pcm) - len(pcm) % 2][-9600:])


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


def write_policy(path, graphs):
    attenuation = {"nodes": [
        {"type": "builtin", "label": "linear", "name": "attenuator", "control": {"Mult": 0.5}}
    ]}
    rules = []
    for (direction, target, _), graph in zip(TARGETS, graphs, strict=True):
        for owner, effect in (("other", attenuation), ("logilux", json.loads(graph))):
            rules.append({
                "matches": [{"node.name": target}],
                "conditions": [{"matches": [
                    {"logilux.qa.filter-lease": f"{owner}-{direction}"}
                ]}],
                "actions": {"create-filter-graph": [effect]},
            })
    path.write_text(json.dumps(rules, indent=2) + "\n")


@contextmanager
def running_client(argv, **kwargs):
    with subprocess.Popen(argv, **kwargs) as client:
        try:
            yield client
            assert client.poll() is None, (argv, client.returncode)
        finally:
            if client.poll() is None:
                client.terminate()
            try:
                client.wait(timeout=3)
            except subprocess.TimeoutExpired:
                client.kill()
                client.wait(timeout=2)


def measure_policy(direction, target, source, policy_client):
    node = node_id(target)
    device = node_id(source.removesuffix(".monitor"))
    names = endpoints()
    last_end = 0
    sample_window = 9600
    recorder_name = "logilux_dsp_test_recorder"

    def sample(recording):
        nonlocal last_end
        deadline = time.monotonic() + 2
        # Skip buffered samples from before the policy change. The same
        # recorder stays open for all five measurements.
        before = os.fstat(recording.fileno()).st_size
        earliest = max(before, last_end) + sample_window * 3
        while (end := os.fstat(recording.fileno()).st_size) < earliest:
            assert time.monotonic() < deadline, (source, before, end)
            time.sleep(0.02)
        last_end = end - end % 2
        assert node_id(target) == node and endpoints() == names
        assert node_id(source.removesuffix(".monitor")) == device
        return rms_amplitude(os.pread(recording.fileno(), sample_window, last_end - sample_window))

    capture = [*capture_command(source), f"--property=node.name={recorder_name}"]
    with tempfile.TemporaryFile(dir=os.environ["PIPEWIRE_RUNTIME_DIR"]) as recording, \
            running_client(capture, stdout=recording):
        baseline = sample(recording)
        recorder = node_id(recorder_name)
        assert baseline > 2000, (source, baseline)
        # These connections request policy without creating audio nodes.
        with running_client([policy_client, f"other-{direction}"]):
            other_effect = sample(recording)
            assert 0.45 < other_effect / baseline < 0.55, (source, baseline, other_effect)
            with running_client([policy_client, f"logilux-{direction}"]):
                both_effects = sample(recording)
                assert 1.85 < both_effects / other_effect < 2.10, (source, other_effect, both_effects)
            restored_other = sample(recording)
            assert 0.90 < restored_other / other_effect < 1.10, (source, other_effect, restored_other)
        restored = sample(recording)
        assert 0.90 < restored / baseline < 1.10, (source, baseline, restored)
        assert node_id(recorder_name) == recorder
    return {"baseline_rms": baseline, "other_effect_rms": other_effect,
            "both_effects_rms": both_effects, "after_logilux_disconnect_rms": restored_other,
            "restored_rms": restored, "filter_target_id": node, "device_id": device,
            "continuous_recording_id": recorder, "device_list_unchanged": True}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("graphs", type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--write-policy", type=Path)
    mode.add_argument("--policy-client", type=Path)
    args = parser.parse_args()
    graphs = args.graphs.read_text().splitlines()
    if args.write_policy:
        write_policy(args.write_policy, graphs)
        return
    runtime = Path(os.environ["PIPEWIRE_RUNTIME_DIR"])
    assert os.environ.get("LOGILUX_PRIVATE_AUDIO") == "1"
    assert runtime.parent.name.startswith("logilux-audio-qa-")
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
        report = {}
        for (direction, target, source), graph in zip(TARGETS, graphs, strict=True):
            if args.policy_client:
                report[direction] = measure_policy(direction, target, source, args.policy_client)
            else:
                report[direction] = measure(target, source, graph, (1.85, 2.10))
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
