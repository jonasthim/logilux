#!/usr/bin/env python3
"""Measure the Logilux filters through unchanged endpoints on a private server."""
import array
import argparse
from contextlib import contextmanager
import json
import math
import os
from pathlib import Path
import select
import subprocess
import sys
import tempfile
import time
import uuid


TARGETS = (
    ("capture", "logilux_dsp_test_mic", "logilux_dsp_test_mic"),
    ("playback", "logilux_dsp_test_player", "logilux_dsp_test_sink.monitor"),
)
PLAYBACK_SINK = "logilux_dsp_test_sink"
OTHER_SINK = "logilux_dsp_other_sink"
OUTPUT_DISCONNECTED = "Selected PipeWire audio output disconnected"
TONE_WRITER = """
import array, math, sys, time

frames, channels = map(int, sys.argv[1:3])
fifo = len(sys.argv) > 3
period = array.array('h', (
    int(8000 * math.sin(2 * math.pi * i / frames))
    for i in range(frames) for _ in range(channels)
)).tobytes()
# paplay provides its own flow control, but PipeWire's FIFO source can consume
# an unpaced writer faster than its audio clock and overrun the capture ring.
chunk = period * (4 if fifo else 32)
interval = frames * 4 / 48000
with (open(sys.argv[3], 'wb', buffering=0) if fifo else sys.stdout.buffer) as destination:
    try:
        if fifo:
            # Prime a small buffer, then deliver data at the source's 48 kHz
            # clock. Never replay a large backlog after a delayed write.
            destination.write(chunk)
            next_write = time.monotonic()
        while True:
            destination.write(chunk)
            if fifo:
                next_write += interval
                now = time.monotonic()
                if next_write < now:
                    next_write = now
                time.sleep(next_write - now)
    except BrokenPipeError:
        pass
"""


def command(*args):
    return subprocess.check_output(args, text=True, timeout=4).strip()


def node_record(name):
    return next(node for node in json.loads(command("pw-dump"))
                if node["type"] == "PipeWire:Interface:Node"
                and node["info"]["props"].get("node.name") == name)


def node_id(name):
    return node_record(name)["id"]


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


def write_policy(path, graphs, eq_leases):
    attenuation = {"nodes": [
        {"type": "builtin", "label": "linear", "name": "attenuator", "control": {"Mult": 0.5}}
    ]}
    rules = []
    for (direction, target, _), graph in zip(TARGETS, graphs, strict=True):
        if direction == "playback":
            target = PLAYBACK_SINK
        for owner, effect in (("other", attenuation), ("logilux", json.loads(graph))):
            if eq_leases and direction == "playback" and owner == "logilux":
                continue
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


def eq_spec(sink, serial, graph_name, gain):
    gains = [0.0] * 10
    gains[5] = gain
    return {"sink": sink, "serial": serial,
            "graph": graph_name.removeprefix("logilux_equalizer_"), "gains": gains}


def native_gain(helper, sink, serial, graph_name, gain, expect=None):
    spec = eq_spec(sink, serial, graph_name, gain)
    result = subprocess.run([helper, "set-eq", json.dumps(spec)],
                            capture_output=True, text=True, timeout=5)
    if expect:
        assert result.returncode != 0 and expect in result.stderr, result
    else:
        assert result.returncode == 0 and result.stdout.strip() == "Verified", result


def playback_lease(helper, sink, serial, graph_name, crash=False, disconnected=False):
    spec = eq_spec(sink, serial, graph_name, 6.0)
    return effect_lease(helper, "start-eq", spec, crash, disconnected)


def read_lease_line(stream, deadline):
    # Keep the next protocol byte in the pipe for the following read.
    fd = stream.fileno()
    line = bytearray()
    while len(line) < 128:
        remaining = deadline - time.monotonic()
        if remaining <= 0 or not select.select([fd], [], [], remaining)[0]:
            raise TimeoutError("WirePlumber effect lease did not acknowledge Start")
        byte = os.read(fd, 1)
        if not byte:
            raise EOFError("WirePlumber effect lease closed before Start")
        if byte == b"\n":
            return line.decode("ascii")
        line.extend(byte)
    raise ValueError("WirePlumber effect lease sent an oversized Start reply")


@contextmanager
def effect_lease(helper, mode, spec, crash=False, disconnected=False):
    version = command(helper, "--version").split()[1]
    with subprocess.Popen([helper, mode, json.dumps(spec)],
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, text=True) as client:
        started = False
        try:
            deadline = time.monotonic() + 5
            reply = read_lease_line(client.stdout, deadline)
            if spec.get("report_cookie"):
                client.server_cookie = int(reply, 16)
                reply = read_lease_line(client.stdout, deadline)
            if reply != f"READY {version} 1":
                raise AssertionError(f"Invalid WirePlumber Start reply: {reply!r}")
            started = True
            yield client
        finally:
            if (crash or not started) and client.poll() is None:
                client.kill()
            client.stdin.close()
            try:
                client.wait(timeout=4)
            except subprocess.TimeoutExpired:
                client.kill()
                client.wait(timeout=2)
                raise
        expected = -9 if crash else (1 if disconnected else 0)
        assert client.returncode == expected, client.stderr.read()


def verify_replaced_sink(helper, graph_name):
    name = "logilux_dsp_recreated_sink"
    ids = []
    try:
        for _ in range(2):
            module = command("pactl", "load-module", "module-null-sink", f"sink_name={name}",
                             "sink_properties=priority.session=-200")
            try:
                ids.append(int(node_record(name)["info"]["props"]["object.serial"]))
                if len(ids) == 2:
                    assert ids[0] != ids[1], ids
                    native_gain(helper, name, ids[0], graph_name, 0.0, OUTPUT_DISCONNECTED)
            finally:
                command("pactl", "unload-module", module)
        return {"old_serial": ids[0], "replacement_serial": ids[1]}
    finally:
        assert name not in endpoints()["sinks"]


def matching_clock_cycles(records, node, name, rate):
    """Use the raw profiler group for the original node, including followers."""
    cycles = set()
    clock = driver = None
    for record in records:
        kind = record.get("type")
        if kind == "info":
            clock = driver = None
        elif kind == "clock":
            clock = record
            driver = None
        elif kind == "driver":
            driver = record
        elif kind != "follower":
            continue
        if (kind not in ("driver", "follower") or clock is None or driver is None
                or record.get("id") != node or record.get("name") != name
                or record.get("status") != "finished" or driver.get("status") != "finished"):
            continue
        if (clock.get("rate") == f"1/{rate}" and clock.get("duration", 0) > 0
                and isinstance(clock.get("cycle"), int)):
            cycles.add((driver["id"], clock["cycle"]))
    return cycles


def force_playback_clock(sink, node, rate):
    command("pw-metadata", "-n", "settings", "0", "clock.force-rate", str(rate))
    deadline = time.monotonic() + 6
    last_sample = "No profiler sample"
    while True:
        remaining = deadline - time.monotonic()
        assert remaining > 0, f"No clock readback for {sink} ({node}) at {rate} Hz: {last_sample}"
        try:
            output = subprocess.check_output(["pw-profiler", "-J", "-n", "10"],
                                             text=True, timeout=min(remaining, 4))
        except subprocess.TimeoutExpired:
            last_sample = "Profiler did not deliver a complete sample batch"
            continue
        records = json.loads(output)
        last_sample = output
        # A formatted pw-top batch can omit a running driver's timing values.
        # Require two completed cycles from the selected graph's raw clock.
        cycles = matching_clock_cycles(records, node, sink, rate)
        if len(cycles) >= 2:
            return {"node": node, "rate": rate, "driver_cycles": sorted(cycles)}


def measure_policy(direction, target, source, policy_client, graph_name, eq_helper, eq_leases):
    playback = direction == "playback"
    if playback:
        target = PLAYBACK_SINK
    selected = node_record(target)
    node = selected["id"]
    serial = int(selected["info"]["props"]["object.serial"])
    other_device = node_record(OTHER_SINK) if playback else None
    names = endpoints()
    stream_name = "logilux_dsp_test_player" if playback else "logilux_dsp_test_recorder"

    def sample(recording, sample_window):
        deadline = time.monotonic() + 2
        # Skip buffered samples from before the policy change. The same
        # stream stays open for every measurement.
        before = os.fstat(recording.fileno()).st_size
        earliest = before + sample_window * 3
        while (end := os.fstat(recording.fileno()).st_size) < earliest:
            assert time.monotonic() < deadline, (source, before, end)
            time.sleep(0.02)
        end -= end % 2
        assert node_id(target) == node and endpoints() == names
        return rms_amplitude(os.pread(recording.fileno(), sample_window, end - sample_window))

    def set_spa_gain(gain):
        name = f"{graph_name}:eq_1000"
        command("pw-cli", "set-param", str(node), "Props", json.dumps({"params": [name, gain]}))
        assert name in command("pw-cli", "enum-params", str(node), "Props")

    def set_gain(gain):
        if not eq_helper:
            set_spa_gain(gain)
            return
        native_gain(eq_helper, target, serial, graph_name, gain)

    runtime = Path(os.environ["PIPEWIRE_RUNTIME_DIR"])
    # A null-sink monitor taps the graph before the sink's output processing.
    # Read the pipe sink's PCM directly to measure the selected sink itself.
    capture = (["cat", str(runtime / "sink.fifo")] if playback else
               [*capture_command(source), f"--property=node.name={stream_name}"])
    sample_window = 19200 if playback else 9600
    with tempfile.TemporaryFile(dir=runtime) as recording, running_client(capture, stdout=recording):
        baseline = sample(recording, sample_window)
        stream = node_id(stream_name)
        other_baseline = amplitude(f"{OTHER_SINK}.monitor") if playback else None
        live = {}
        assert baseline > 2000, (source, baseline)
        # These connections request policy without creating audio nodes.
        with running_client([policy_client, f"other-{direction}"]):
            other_effect = sample(recording, sample_window)
            assert 0.45 < other_effect / baseline < 0.55, (source, baseline, other_effect)
            lease = (playback_lease(eq_helper, target, serial, graph_name)
                     if playback and eq_leases else running_client([policy_client, f"logilux-{direction}"]))
            with lease:
                both_effects = sample(recording, sample_window)
                assert 1.85 < both_effects / other_effect < 2.10, (source, other_effect, both_effects)
                if playback:
                    if eq_helper:
                        other_serial = int(other_device["info"]["props"]["object.serial"])
                        native_gain(eq_helper, target, other_serial, graph_name, 0.0, "identity changed")
                        native_gain(eq_helper, target, serial, uuid.uuid4().hex, 0.0,
                                    "no matching Logilux EQ graph")
                        unchanged = sample(recording, sample_window)
                        assert 0.90 < unchanged / both_effects < 1.10
                    if eq_leases:
                        duplicate = eq_spec(target, serial, uuid.uuid4().hex, 0.0)
                        result = subprocess.run([eq_helper, "start-eq", json.dumps(duplicate)],
                                                input="", capture_output=True, text=True, timeout=5)
                        assert result.returncode != 0 and "did not attach" in result.stderr, result
                        same = sample(recording, sample_window)
                        assert 0.90 < same / both_effects < 1.10, (source, both_effects, same)
                    set_gain(0.0)
                    flat = sample(recording, sample_window)
                    assert 0.90 < flat / other_effect < 1.10, (source, other_effect, flat)
                    set_spa_gain(13.0)
                    rejected = sample(recording, sample_window)
                    assert 0.90 < rejected / flat < 1.10, (source, flat, rejected)
                    set_gain(6.0)
                    boosted = sample(recording, sample_window)
                    assert 0.90 < boosted / both_effects < 1.10, (source, both_effects, boosted)
                    low_rate = {}
                    if eq_leases:
                        try:
                            switched_clock = force_playback_clock(target, node, 32000)
                            retained = sample(recording, sample_window)
                            assert 0.90 < retained / boosted < 1.10, (retained, boosted)
                            set_gain(0.0)
                            low_flat = sample(recording, sample_window)
                            assert 0.90 < low_flat / flat < 1.10, (low_flat, flat)
                            set_gain(6.0)
                            assert 0.90 < sample(recording, sample_window) / boosted < 1.10
                            returned_clock = force_playback_clock(target, node, 48000)
                            restored_rate = sample(recording, sample_window)
                            assert 0.90 < restored_rate / boosted < 1.10, (restored_rate, boosted)
                            low_rate = {"clock_switch_rms": retained, "clock_switch_flat_rms": low_flat,
                                        "clock_return_rms": restored_rate,
                                        "clock_switch_observed": switched_clock,
                                        "clock_return_observed": returned_clock}
                        finally:
                            command("pw-metadata", "-n", "settings", "0", "clock.force-rate", "0")
                    other_current = amplitude(f"{OTHER_SINK}.monitor")
                    assert other_baseline > 2000 and 0.90 < other_current / other_baseline < 1.10
                    assert node_id(OTHER_SINK) == other_device["id"]
                    live = {"live_flat_rms": flat, "invalid_gain_rms": rejected,
                            "live_boosted_rms": boosted,
                            "other_device_baseline_rms": other_baseline,
                            "other_device_current_rms": other_current,
                            "native_control_identity_checks": bool(eq_helper), **low_rate}
            restored_other = sample(recording, sample_window)
            assert 0.90 < restored_other / other_effect < 1.10, (source, other_effect, restored_other)
            if playback and eq_leases:
                fresh_graph = f"logilux_equalizer_{uuid.uuid4().hex}"
                with playback_lease(eq_helper, target, serial, fresh_graph, crash=True):
                    restarted = sample(recording, sample_window)
                    assert 0.90 < restarted / both_effects < 1.10, (source, both_effects, restarted)
                after_crash = sample(recording, sample_window)
                assert 0.90 < after_crash / other_effect < 1.10, (source, other_effect, after_crash)
                live.update(lease_restarted_rms=restarted, lease_after_crash_rms=after_crash)
        restored = sample(recording, sample_window)
        assert 0.90 < restored / baseline < 1.10, (source, baseline, restored)
        assert node_id(stream_name) == stream
    return {"baseline_rms": baseline, "other_effect_rms": other_effect,
            "both_effects_rms": both_effects, "after_logilux_disconnect_rms": restored_other,
            "restored_rms": restored, "filter_target_id": node,
            "continuous_stream_id": stream, "device_list_unchanged": True, **live}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("graphs", type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--write-policy", type=Path)
    mode.add_argument("--policy-client", type=Path)
    parser.add_argument("--eq-helper", type=Path)
    parser.add_argument("--eq-leases", action="store_true")
    args = parser.parse_args()
    graphs = args.graphs.read_text().splitlines()
    if args.write_policy:
        write_policy(args.write_policy, graphs, args.eq_leases)
        return
    if args.eq_helper and not args.policy_client:
        parser.error("--eq-helper requires --policy-client")
    if args.eq_leases and not args.eq_helper:
        parser.error("--eq-leases requires --eq-helper")
    runtime = Path(os.environ["PIPEWIRE_RUNTIME_DIR"])
    assert os.environ.get("LOGILUX_PRIVATE_AUDIO") == "1"
    assert runtime.parent.name.startswith("logilux-audio-qa-")
    fifo = runtime / "mic.fifo"
    modules = []
    children = []
    try:
        if args.policy_client:
            modules.append(command(
                "pactl", "load-module", "module-pipe-sink", f"sink_name={PLAYBACK_SINK}",
                f"file={runtime / 'sink.fifo'}", "format=s16le", "rate=48000",
                "channels=2", "sink_properties=priority.session=-200"))
        other_sink = OTHER_SINK if args.policy_client else PLAYBACK_SINK
        modules.append(command(
            "pactl", "load-module", "module-null-sink", f"sink_name={other_sink}",
            "channels=2", "sink_properties=priority.session=-200"))
        modules.append(command(
            "pactl", "load-module", "module-pipe-source", "source_name=logilux_dsp_test_mic",
            f"file={fifo}", "rate=48000", "channels=1", "channel_map=mono",
            "source_properties=priority.session=-200 media.class=Audio/Source"))
        # Feed the synthetic microphone with 125 Hz and the playback sinks
        # with 1 kHz. Keep both players alive until the measurements finish.
        children.append(subprocess.Popen([sys.executable, "-u", "-c", TONE_WRITER, "384", "1", str(fifo)]))
        players = [(PLAYBACK_SINK, "logilux_dsp_test_player")]
        if args.policy_client:
            players.append((OTHER_SINK, "logilux_dsp_other_player"))
        for sink, name in players:
            tone = subprocess.Popen([sys.executable, "-u", "-c", TONE_WRITER, "48", "2"],
                                    stdout=subprocess.PIPE)
            children.append(tone)
            with tone.stdout as pcm:
                children.append(subprocess.Popen(
                    ["paplay", "--raw", "--format=s16le", "--rate=48000", "--channels=2",
                     f"--device={sink}", f"--property=node.name={name}", "--latency-msec=25"],
                    stdin=pcm))
        time.sleep(0.5)
        report = {}
        for (direction, target, source), graph in zip(TARGETS, graphs, strict=True):
            if args.policy_client:
                graph_name = json.loads(graph)["nodes"][0]["name"]
                report[direction] = measure_policy(direction, target, source, args.policy_client,
                                                   graph_name, args.eq_helper, args.eq_leases)
            else:
                report[direction] = measure(target, source, graph, (1.85, 2.10))
        if args.eq_helper:
            graph_name = json.loads(graphs[1])["nodes"][0]["name"]
            report["replaced_sink"] = verify_replaced_sink(args.eq_helper, graph_name)
        assert all(child.poll() is None for child in children)
        if args.eq_leases:
            serial = int(node_record(PLAYBACK_SINK)["info"]["props"]["object.serial"])
            graph_name = f"logilux_equalizer_{uuid.uuid4().hex}"
            with playback_lease(args.eq_helper, PLAYBACK_SINK, serial, graph_name,
                                disconnected=True) as lease:
                # The playback stream is still open when the selected sink
                # disappears. Keep the owner pipe open until the helper exits.
                command("pactl", "unload-module", modules[0])
                modules.pop(0)
                assert lease.wait(timeout=4) == 1
                error = lease.stderr.read()
                assert OUTPUT_DISCONNECTED in error, error
            report["lease_exited_on_sink_removal"] = True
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
