#!/usr/bin/env python3
"""Verify multichannel DSP on an existing stereo sink in a private audio session."""
import argparse
import cmath
from contextlib import ExitStack, contextmanager
import json
import math
import os
from pathlib import Path
import re
import select
import struct
import subprocess
import sys
import tempfile
import time
import uuid

from in_place_audio import effect_lease

ROOT = Path(__file__).resolve().parents[1]
RATE = 48000
TONE_PERIOD = 160
STREAM_EQ_BOOST = 6.0
SINK = "logilux_qa_alsa_surround"
POSITIONS = ("FL", "FR", "FC", "LFE", "RL", "RR", "SL", "SR")
PULSE_POSITIONS = ("front-left", "front-right", "front-center", "lfe",
                   "rear-left", "rear-right", "side-left", "side-right")


def command(*args):
    return subprocess.check_output(args, timeout=5, text=True).strip()


def pipewire_objects():
    objects = json.loads(command("pw-dump"))
    assert all(obj["type"] != "PipeWire:Interface:Device" for obj in objects)
    return objects


def pulse_entries(kind):
    return json.loads(command("pactl", "--format=json", "list", kind))


def sink_inventory():
    return {sink["name"]: (sink["index"], sink["properties"]["object.serial"], sink["channel_map"])
            for sink in pulse_entries("sinks")}


def wait_for(check, reason):
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        if result := check():
            return result
        time.sleep(0.025)
    raise RuntimeError(reason)


def object_serial(kind, property_line):
    for record in re.split(r"^[ \t]*id ", command("pw-cli", "ls", kind), flags=re.MULTILINE):
        if property_line in record:
            return re.search(r'object.serial = "(\d+)"', record)[1]
    return None


def configure_input(node, positions):
    params = {"direction": "Input", "mode": "dsp", "monitor": True,
              "format": {"mediaType": "audio", "mediaSubtype": "raw", "format": "F32P",
                         "rate": RATE, "channels": len(positions), "position": positions}}
    command("pw-cli", "set-param", str(node), "PortConfig", json.dumps(params))

    def matching_ports():
        ports = [obj["info"]["props"] for obj in pipewire_objects()
                 if obj["type"] == "PipeWire:Interface:Port"]
        return {p["audio.channel"] for p in ports
                if p.get("node.id") == node and p.get("port.direction") == "in"} == set(positions)

    wait_for(matching_ports, f"PipeWire did not configure {positions}")


def set_filter(node, graph):
    command("pw-cli", "set-param", str(node), "Props",
            json.dumps({"params": ["audioconvert.filter-graph.0", graph]}))


def tail_frames(data, count):
    aligned_length = len(data) // 4 * 4
    samples = list(struct.iter_unpack("<hh", data[max(0, aligned_length - count * 4):aligned_length]))
    assert len(samples) == count, len(samples)
    return samples


def spectrum(data, frequencies):
    samples = tail_frames(data, 4800)
    phases = [cmath.exp(-1j * math.tau * hz / RATE) for hz in frequencies]
    return [[2 * abs(sum(frame[ear] * phase**n for n, frame in enumerate(samples))) / (len(samples) * 32768)
             for phase in phases]
            for ear in range(2)]


def peaking_response(frequency, gain):
    a = 10 ** (gain / 40)
    center = math.tau * 1000 / RATE
    alpha = math.sin(center) / 2
    delay = cmath.exp(-1j * math.tau * frequency / RATE)
    middle = -2 * math.cos(center) * delay
    return abs(((1 + alpha * a) + middle + (1 - alpha * a) * delay**2)
               / ((1 + alpha / a) + middle + (1 - alpha / a) * delay**2))


def measure(data, frequencies, channels, *, eq_boost=0.0):
    bank = struct.unpack("<4608f", (ROOT / "assets/audio/sadie-ii-d2-48k.f32le").read_bytes())
    placement = (0, 1, 2, None, 3, 4) if channels == 6 else (0, 1, 2, None, 7, 8, 5, 6)
    for ear, levels in enumerate(spectrum(data, frequencies)):
        for position, hz, actual in zip(placement, frequencies, levels):
            phase = cmath.exp(-1j * math.tau * hz / RATE)
            if position is None:
                alpha = 0.01558524
                expected = abs(0.025 * alpha / (1 - (1 - alpha) * phase))
            else:
                start = (position * 2 + ear) * 256
                expected = 0.05 * abs(sum(tap * phase**n for n, tap in enumerate(bank[start:start + 256])))
            if eq_boost:
                expected *= peaking_response(hz, eq_boost)
            assert abs(actual - expected) < 0.0005, (ear, hz, actual, expected)
            print(f"ear={ear} tone={hz} Hz measured={actual:.4f} expected={expected:.4f}")
    print(f"Measured audio from {len(data) // 4} stereo frames.")


@contextmanager
def play_tones(output, channel_map, seconds, *, remix=False, native=False, default_output=False, fresh=False, sink=SINK):
    channels = len(channel_map)
    positions = [PULSE_POSITIONS.index(position) for position in channel_map]
    frequencies = [600 + 300 * index for index in positions]
    pcm = struct.Struct("<" + "f" * channels)
    # All tones repeat exactly after 160 frames at 48 kHz.
    period = b"".join(pcm.pack(*(0.1 * math.sin(math.tau * frame * hz / RATE)
                                for hz in frequencies)) for frame in range(TONE_PERIOD))
    tone = output.with_name("tones.raw")
    tone.write_bytes(period * (RATE * seconds // TONE_PERIOD))
    if native:
        play = ["pw-cat", "--playback", "--raw", f"--rate={RATE}", "--format=f32",
                f"--channels={channels}", "--channel-map=" + ",".join(POSITIONS[i] for i in positions),
                "-P", "node.name=logilux_qa_player"]
        if not default_output:
            play.append("--target=" + sink)
        play.append("-")
    else:
        play = ["pacat", "--raw", f"--rate={RATE}", "--format=float32le", f"--channels={channels}",
                "--channel-map=" + ",".join(channel_map)]
        if not default_output:
            play.append("--device=" + sink)
    if not remix and not native:
        play.extend(("--no-remap", "--no-remix"))
    start = output.stat().st_size if fresh and output.exists() else 0

    def received():
        nonlocal start
        size = output.stat().st_size if output.exists() else 0
        if size < start:
            start = 0
        return size >= start + RATE * 4

    with tone.open("rb") as source, subprocess.Popen(play, stdin=source) as player:
        try:
            wait_for(received, "The ALSA file sink did not receive enough fresh audio")
            assert player.poll() is None, player.returncode
            yield player
        finally:
            if player.poll() is None:
                player.terminate()
                player.wait(timeout=4)


def create_sink(name=SINK, pcm="logiluxqa"):
    alsa = {"factory.name": "api.alsa.pcm.sink", "node.name": name, "media.class": "Audio/Sink",
            "object.linger": True, "priority.session": -50, "audio.channels": 2, "audio.rate": RATE,
            "audio.format": "S16LE", "audio.position": ["FL", "FR"], "api.alsa.path": pcm,
            "api.alsa.disable-mmap": True}
    pipewire_objects()
    command("pw-cli", "create-node", "adapter", json.dumps(alsa))

    def file_sink():
        return next((obj["id"] for obj in pipewire_objects()
                     if obj["type"] == "PipeWire:Interface:Node"
                     and obj["info"]["props"].get("api.alsa.path") == pcm), None)

    return wait_for(file_sink, "ALSA file sink did not register")


def verify(graph, layout, channels, output, node):
    wait_for(lambda: sink_inventory().get(SINK), "PulseAudio did not see the sink")
    original = sink_inventory()
    assert original[SINK][2] == "front-left,front-right", original

    try:
        configure_input(node, POSITIONS[:channels])
        set_filter(node, command(graph, layout))
        with play_tones(output, PULSE_POSITIONS[:channels], 4):
            assert sink_inventory() == original, sink_inventory()
            measure(output.read_bytes(), range(600, 600 + 300 * channels, 300), channels)
    finally:
        set_filter(node, None)
        configure_input(node, POSITIONS[:2])
        assert sink_inventory() == original, sink_inventory()
    print(f"{layout} verified with the same sink IDs, serials and advertised maps.")


@contextmanager
def external_frontend(graph, layout, serial, output):
    config = json.dumps(chain_config(graph, layout)).replace("LOGILUX_QA_BACKEND_SERIAL", serial)
    log_path = output.with_name("frontend.log")
    with log_path.open("w") as log, subprocess.Popen(
            ["pw-cli"], stdin=subprocess.PIPE, stdout=log, stderr=log, text=True) as owner:
        try:
            owner.stdin.write(f"load-module libpipewire-module-filter-chain {config}\n")
            owner.stdin.flush()
            yield owner
        except Exception:
            print(log_path.read_text()[-3000:], file=sys.stderr)
            raise
        finally:
            if owner.poll() is None:
                owner.kill()
            owner.wait(timeout=4)


def surround_endpoint(channels, previous_index=None):
    sinks = pulse_entries("sinks")
    if sorted(sink["name"] for sink in sinks) != [SINK, "logilux_qa_baseline"]:
        return None
    sink = next(sink for sink in sinks if sink["name"] == SINK)
    if sink["index"] != previous_index and set(sink["channel_map"].split(",")) == set(PULSE_POSITIONS[:channels]):
        return sink
    return None


def stream_on(stream_index, sink_index):
    return any(entry["index"] == stream_index and entry["sink"] == sink_index
               for entry in pulse_entries("sink-inputs"))


def verify_restart(layout, channels, output, restart, external_graph=None):
    backend = create_sink()
    if external_graph is None:
        return verify_frontend(layout, channels, output, restart, backend)

    stereo = wait_for(lambda: sink_inventory().get(SINK), "The original stereo sink did not register")
    assert stereo[2] == "front-left,front-right", stereo
    original_default = command("pactl", "get-default-sink")
    try:
        command("pactl", "set-default-sink", SINK)
        with ExitStack() as owners:
            with play_tones(output, PULSE_POSITIONS[:2], 12, remix=True, default_output=True):
                [playing] = [entry for entry in pulse_entries("sink-inputs") if entry["sink"] == stereo[0]]
                owner = owners.enter_context(external_frontend(external_graph, layout, stereo[1], output))
                active = wait_for(lambda: surround_endpoint(channels), "The original output did not advertise surround")
                start = output.stat().st_size
                wait_for(lambda: stream_on(playing["index"], active["index"]),
                         "The existing stereo stream did not follow the default headset on Start")
                wait_for(lambda: output.stat().st_size >= start + RATE * 2,
                         "The existing stereo stream did not deliver audio after Start")
                print(f"{layout} Start kept the same stereo stream on the default headset.")
            verify_frontend(layout, channels, output, restart, backend, owner=owner, stereo=stereo)
    finally:
        command("pactl", "set-default-sink", original_default)


def verify_frontend(layout, channels, output, restart, backend, *, owner=None, stereo=None):
    frequencies = range(600, 600 + 300 * channels, 300)
    original = wait_for(lambda: surround_endpoint(channels), "Original output name did not advertise surround")
    channel_map = original["channel_map"].split(",")
    if owner is not None:
        wait_for(lambda: command("pactl", "get-default-sink") == SINK,
                 "Start did not preserve the default headset")
    with play_tones(output, channel_map, 15, remix=True,
                    default_output=owner is not None, fresh=owner is not None) as player:
        measure(output.read_bytes(), frequencies, channels)
        streams = pulse_entries("sink-inputs")
        [selected] = [entry for entry in streams if entry["properties"].get("application.name") == "pacat"]
        assert selected["sink"] == original["index"], selected

        if owner is not None:
            policy = wait_for(lambda: object_serial("Client", 'application.name = "WirePlumber"'),
                              "WirePlumber did not register")
        restart.touch()
        if owner is None:
            resumed = wait_for(lambda: surround_endpoint(channels, original["index"]),
                               "Policy did not replace the surround frontend")
        else:
            wait_for(lambda: (current := object_serial("Client", 'application.name = "WirePlumber"'))
                     and current != policy, "The replacement policy did not register")
            resumed = wait_for(lambda: surround_endpoint(channels), "The surround endpoint disappeared on policy restart")
            assert (resumed["index"], resumed["properties"]["object.serial"]) == (
                original["index"], original["properties"]["object.serial"]), resumed
            assert owner.poll() is None, owner.returncode
            wait_for(lambda: command("pactl", "get-default-sink") == SINK,
                     "WirePlumber did not restore the default headset")
        wait_for(lambda: stream_on(selected["index"], resumed["index"]),
                 "Already-playing stream did not rejoin the new frontend")
        after_relink = output.stat().st_size

        def resumed_audio():
            nonlocal after_relink
            data = output.read_bytes()
            if len(data) < after_relink:
                after_relink = 0
            if len(data) >= after_relink + RATE * 2 and any(
                    abs(left) > 160 or abs(right) > 160 for left, right in tail_frames(data, 4800)):
                return data
            return None

        try:
            pcm = wait_for(resumed_audio, "The restored route did not deliver half a second of stereo audio")
        except RuntimeError:
            print(f"Capture length after relink: {after_relink}, current {output.stat().st_size}",
                  file=sys.stderr)
            for entry in pulse_entries("sink-inputs"):
                print({key: entry[key] for key in ("index", "sink", "sample_specification",
                       "mute", "volume", "corked")}, file=sys.stderr)
            for obj in pipewire_objects():
                info = obj.get("info", {})
                props = info.get("props", {})
                if obj["type"] == "PipeWire:Interface:Node":
                    print(obj["id"], info.get("state"), props.get("node.name"), file=sys.stderr)
                elif obj["type"] == "PipeWire:Interface:Link":
                    print(obj["id"], info.get("state"), props.get("link.output.node"),
                          props.get("link.input.node"), file=sys.stderr)
            raise
        assert player.poll() is None, player.returncode
        measure(pcm, frequencies, channels)
        print(f"{layout} recovered on the original output name with the same playing stream.")

        before_stop = output.stat().st_size
        if owner is None:
            command("pw-metadata", "-n", "default", "0", "logilux.qa.retire", "true", "Spa:String")
        else:
            owner.kill()
            assert owner.wait(timeout=3) == -9
        wait_for(lambda: sink_inventory().get(SINK, (None, None, None))[2] == "front-left,front-right",
                 "Stop did not restore the stereo listing")
        restored = sink_inventory()[SINK]
        if stereo is not None:
            assert restored == stereo, (restored, stereo)
            wait_for(lambda: command("pactl", "get-default-sink") == SINK,
                     "Owner exit did not restore the default stereo headset")
        wait_for(lambda: stream_on(selected["index"], restored[0]),
                 "The same app stream did not return to the stereo sink")
        wait_for(lambda: output.stat().st_size >= before_stop + RATE * 6,
                 "The stereo route did not deliver enough audio after Stop")
        assert player.poll() is None, player.returncode
        stopped_pcm = output.read_bytes()

    # Replay directly to a fresh copy of the same stereo sink for comparison.
    command("pw-cli", "destroy", str(backend))
    wait_for(lambda: SINK not in sink_inventory(), "Stopped fixture sink did not disappear")
    output.unlink()
    create_sink()
    wait_for(lambda: sink_inventory().get(SINK, (None, None, None))[2] == "front-left,front-right",
             "Direct reference sink did not advertise stereo")
    with play_tones(output, channel_map, 4, remix=True):
        reference_pcm = output.read_bytes()
    verify_downmix(stopped_pcm, reference_pcm, frequencies)
    event = "Owner exit" if owner is not None else "Stop"
    print(f"{layout} {event} restored the same stream and matched the direct stereo mix.")


def verify_downmix(stopped_pcm, reference_pcm, frequencies):
    stopped_spectrum = spectrum(stopped_pcm, frequencies)
    baseline = spectrum(reference_pcm, frequencies)
    assert baseline[0][0] > 0.05 and baseline[1][1] > 0.05, baseline
    assert all(abs(actual - expected) < 0.0005
               for actual_ear, expected_ear in zip(stopped_spectrum, baseline)
               for actual, expected in zip(actual_ear, expected_ear)), (stopped_spectrum, baseline)
    # A new stream starts at a different phase. Apply one common frame shift
    # for both ears so the comparison also catches a flipped or delayed channel.
    stopped_frames = tail_frames(stopped_pcm, TONE_PERIOD)
    reference_frames = tail_frames(reference_pcm, TONE_PERIOD)
    error = min(sum((actual[ear] - reference_frames[(index + shift) % TONE_PERIOD][ear])**2
                    for index, actual in enumerate(stopped_frames)
                    for ear in range(2))
                for shift in range(TONE_PERIOD))
    rms_error = math.sqrt(error / (2 * TONE_PERIOD)) / 32768
    assert rms_error < 0.0005, rms_error


def verify_transparent(layout, channels, output, restart):
    backend = create_sink()
    original = wait_for(lambda: sink_inventory().get(SINK), "Original sink did not register")
    backend_props = next(obj["info"]["props"] for obj in pipewire_objects() if obj["id"] == backend)
    assert str(original[1]) == str(backend_props["object.serial"]), original
    assert original[2] == "front-left,front-right", original
    visible_sinks = sink_inventory()
    assert sorted(visible_sinks) == [SINK, "logilux_qa_baseline"], visible_sinks
    frequencies = range(600, 600 + 300 * channels, 300)
    channel_map = PULSE_POSITIONS[:channels]
    original_default = command("pactl", "get-default-sink")
    default_output = layout == "7.1"

    def filter_node():
        return next(((obj["id"], obj["info"]["props"]["object.serial"]) for obj in pipewire_objects()
                     if obj["type"] == "PipeWire:Interface:Node"
                     and obj["info"]["props"].get("media.class") == "Audio/Sink/Filter"
                     and obj["info"]["props"].get("node.link-group") == "logilux-qa-surround"), None)

    def active_links(source, target):
        return sum(obj["info"]["state"] == "active"
                   and obj["info"]["output-node-id"] == source
                   and obj["info"]["input-node-id"] == target
                   for obj in pipewire_objects() if obj["type"] == "PipeWire:Interface:Link")

    frontend = wait_for(filter_node, "Smart filter did not register")
    if default_output:
        command("pactl", "set-default-sink", SINK)
    expected_default = SINK if default_output else original_default
    with play_tones(output, channel_map, 15, native=True, default_output=default_output) as player:
        assert sink_inventory() == visible_sinks, sink_inventory()
        [selected] = [obj["id"] for obj in pipewire_objects()
                      if obj.get("info", {}).get("props", {}).get("node.name") == "logilux_qa_player"]
        wait_for(lambda: active_links(selected, frontend[0]) == channels,
                 "The player did not send every channel to the filter")
        initial = output.stat().st_size
        wait_for(lambda: output.stat().st_size >= initial + RATE * 2,
                 "The ALSA output did not advance")
        measure(output.read_bytes(), frequencies, channels)
        before_restart = output.stat().st_size
        restart.touch()
        restored = wait_for(lambda: (node := filter_node()) and node[1] != frontend[1] and node,
                            "Smart filter did not come back")
        wait_for(lambda: active_links(selected, restored[0]) == channels,
                 "The same player did not return to the filter")
        wait_for(lambda: output.stat().st_size >= before_restart + RATE * 2,
                 "The restored filter did not deliver audio")
        assert sink_inventory() == visible_sinks, sink_inventory()
        assert command("pactl", "get-default-sink") == expected_default
        measure(output.read_bytes(), frequencies, channels)
        before_stop = output.stat().st_size
        command("pw-metadata", "-n", "default", "0", "logilux.qa.retire", "true", "Spa:String")
        wait_for(lambda: not filter_node(), "Stop did not remove the filter")
        wait_for(lambda: active_links(selected, backend) == 2,
                 "The same app stream did not return to the original output")
        wait_for(lambda: output.stat().st_size >= before_stop + RATE * 6,
                 "The original output did not deliver audio after Stop")
        assert player.poll() is None, player.returncode
        assert sink_inventory() == visible_sinks, sink_inventory()
        assert command("pactl", "get-default-sink") == expected_default
        stopped_pcm = output.read_bytes()

    if default_output:
        command("pactl", "set-default-sink", original_default)
    command("pw-cli", "destroy", str(backend))
    wait_for(lambda: SINK not in sink_inventory(), "Stopped fixture sink did not disappear")
    output.unlink()
    create_sink()
    wait_for(lambda: SINK in sink_inventory(), "Direct reference sink did not register")
    with play_tones(output, channel_map, 4, native=True):
        verify_downmix(stopped_pcm, output.read_bytes(), frequencies)
    print(f"{layout} used the same visible output and returned to the direct stereo mix after Stop.")


def verify_stream_policy(layout, channels, output, helper, restart):
    other_name = "logilux_qa_unrelated"
    other_pcm = output.with_name("unrelated.raw")
    create_sink()
    create_sink(other_name, "logiluxqa_unrelated")
    wait_for(lambda: {SINK, other_name}.issubset(sink_inventory()), "The two stereo outputs did not register")
    sinks = sink_inventory()
    assert all(sinks[name][2] == "front-left,front-right" for name in (SINK, other_name)), sinks
    tones = range(600, 600 + 300 * channels, 300)
    instance = uuid.uuid4().hex
    spec = {"sink": SINK, "serial": int(sinks[SINK][1]), "graph": instance, "request": uuid.uuid4().hex,
            "layout": "Surround51" if channels == 6 else "Surround71",
            "gains": [0.0] * 5 + [STREAM_EQ_BOOST] + [0.0] * 4}

    def rejected(request, reason):
        response = subprocess.run([helper, "start-surround", json.dumps(request)], input="",
                                  capture_output=True, text=True, timeout=5)
        assert response.returncode != 0 and not response.stdout and reason in response.stderr, response

    def policy_serial():
        return object_serial("Metadata", 'metadata.name = "logilux-in-place-surround-v1"')

    def policy_status(request=spec):
        return command(helper, "status-surround", json.dumps(request))

    def expect_status(expected):
        wait_for(lambda: policy_status() == expected, f"Surround lease did not report {expected}")

    def update_curve(owner, boost, expected="Curve verified", fragmented=False):
        frame = struct.pack("<10f", *([0.0] * 5 + [boost] + [0.0] * 4))
        if fragmented:
            owner.stdin.buffer.write(frame[:7])
            owner.stdin.buffer.flush()
            assert not select.select([owner.stdout], [], [], 0.02)[0]
            frame = frame[7:]
        owner.stdin.buffer.write(frame)
        owner.stdin.buffer.flush()
        assert select.select([owner.stdout], [], [], 2)[0], "Surround EQ update timed out"
        assert owner.stdout.readline().strip() == expected

    def after(path):
        start = path.stat().st_size if path.exists() else 0

        def received():
            nonlocal start
            size = path.stat().st_size if path.exists() else 0
            # Reopening an ALSA file sink can truncate its capture during relinking.
            if size < start:
                start = size
            return size >= start + RATE * 6

        wait_for(received, f"The stereo capture at {path.name} did not receive enough fresh audio")
        return path.read_bytes()

    expect_status("inactive")
    with effect_lease(helper, "start-surround", spec):
        with play_tones(output, PULSE_POSITIONS[:2], 5, remix=True):
            baseline = spectrum(after(output), (600, 900))
            assert all(abs(result - expected) < 0.0005
                       for result, expected in zip(sum(baseline, []), (0.1, 0.0, 0.0, 0.1))), baseline
            expect_status("ready")
    expect_status("inactive")

    with play_tones(output, PULSE_POSITIONS[:channels], 36, remix=True) as player:
        stream = wait_for(lambda: next((entry for entry in pulse_entries("sink-inputs")
                                       if entry["properties"].get("application.name") == "pacat"
                                       and entry["sample_specification"].split()[1] == f"{channels}ch"),
                                      None), "The multichannel PulseAudio stream did not register")
        index = stream["index"]

        def verify_target(name):
            wait_for(lambda: any(entry["index"] == index and entry["sink"] == sinks[name][0]
                                 for entry in pulse_entries("sink-inputs")),
                     "The same PulseAudio stream did not reach the requested output")
            assert sink_inventory() == sinks, sink_inventory()

        verify_target(SINK)
        dry = after(output)
        with effect_lease(helper, "start-surround", spec) as active:
            measure(after(output), tones, channels, eq_boost=STREAM_EQ_BOOST)
            verify_target(SINK)
            expect_status("attached")
            assert policy_status({**spec, "graph": uuid.uuid4().hex}) == "inactive"
            assert policy_status({**spec, "request": uuid.uuid4().hex}) == "inactive"
            assert policy_status({**spec, "layout": "Surround71" if channels == 6 else "Surround51"}) == "inactive"
            assert policy_status({**spec, "sink": other_name, "serial": int(sinks[other_name][1])}) == "inactive"
            assert not other_pcm.exists() or other_pcm.stat().st_size == 0
            rejected(spec, "did not accept the direct surround request")

            update_curve(active, 0.0, fragmented=True)
            measure(after(output), tones, channels)
            verify_target(SINK)
            update_curve(active, 13.0, "Curve rejected")
            measure(after(output), tones, channels)

            command("pactl", "move-sink-input", str(index), other_name)
            verify_target(other_name)
            expect_status("ready")
            update_curve(active, 3.0)
            verify_downmix(after(other_pcm), dry, tones)

            command("pactl", "move-sink-input", str(index), SINK)
            verify_target(SINK)
            measure(after(output), tones, channels, eq_boost=3.0)
            expect_status("attached")

            old_policy = wait_for(policy_serial, "WirePlumber did not register")
            restart.touch()
            wait_for(lambda: (serial := policy_serial()) and serial != old_policy, "WirePlumber did not re-register")
            verify_target(SINK)
            measure(after(output), tones, channels, eq_boost=3.0)
            expect_status("attached")
            update_curve(active, STREAM_EQ_BOOST)
            measure(after(output), tones, channels, eq_boost=STREAM_EQ_BOOST)
            expect_status("attached")
            assert active.poll() is None, active.returncode

        verify_downmix(after(output), dry, tones)
        verify_target(SINK)
        expect_status("inactive")

        rejected({**spec, "serial": 1}, "Selected PipeWire sink disappeared")
        verify_downmix(after(output), dry, tones)
        with effect_lease(helper, "start-surround", spec, crash=True):
            measure(after(output), tones, channels, eq_boost=STREAM_EQ_BOOST)
            expect_status("attached")
        verify_downmix(after(output), dry, tones)
        verify_target(SINK)
        expect_status("inactive")
        assert player.poll() is None, player.returncode
    print(f"{layout} restored the owned surround effect on restart and removed it on Stop and owner loss.")
    print(f"{layout} status reflected the graph and selected sink through moves, restart and release.")
    print(f"{layout} preserved the verified EQ revision on both ears across changes in stream routing.")


def chain_config(graph, layout, transparent=False):
    effect = json.loads(command(graph, layout))
    inputs = effect["inputs.audio.position"]
    serial = "LOGILUX_QA_BACKEND_SERIAL"
    return {
        "node.description": "Logilux QA headphones", "node.link-group": "logilux-qa-surround",
        "filter.graph": effect,
        "capture.props": {
            "node.name": "logilux_qa_surround_filter" if transparent else SINK,
            "media.class": "Audio/Sink/Filter" if transparent else "Audio/Sink",
            "priority.session": -50,
            "audio.position": inputs, "audio.rate": RATE, "audio.channels": len(inputs),
            "node.autoconnect": False, "filter.smart": True,
            "filter.smart.target": {"object.serial": serial}, "filter.smart.targetable": True,
        },
        "playback.props": {
            "node.name": "logilux_qa_surround_render", "node.passive": True, "node.dont-fallback": True,
            "target.object": serial, "audio.position": ["FL", "FR"], "audio.rate": RATE, "audio.channels": 2,
        },
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--graph", type=Path, required=True)
    parser.add_argument("--module-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, default=ROOT / "target/in-place-surround")
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--restart-policy", action="store_true", help="test the same-name surround prototype")
    modes.add_argument("--external-owner", action="store_true", help="keep the surround frontend outside WirePlumber")
    modes.add_argument("--transparent-policy", action="store_true", help="test a filter on the visible stereo output")
    modes.add_argument("--stream-policy", action="store_true", help="test output-specific filtering on playback streams")
    parser.add_argument("--surround-helper", type=Path, help="Logilux audio helper for --stream-policy")
    args = parser.parse_args()
    if args.stream_policy and not args.surround_helper:
        parser.error("--stream-policy requires --surround-helper")
    graph = args.graph.resolve(strict=True)
    module_dir = args.module_dir.resolve(strict=True)
    for layout in ("5.1", "7.1"):
        with tempfile.TemporaryDirectory(prefix="logilux-surround-qa-") as directory:
            temp = Path(directory)
            output = temp / "stereo.raw"
            config = temp / "alsa.conf"
            config.write_text('pcm.null { type null }\n'
                              'pcm.logiluxqa { type file slave.pcm "null" format "raw" '
                              f'file {json.dumps(str(output))} }}\n'
                              'pcm.logiluxqa_unrelated { type file slave.pcm "null" format "raw" '
                              f'file {json.dumps(str(output.with_name("unrelated.raw")))} }}\n')
            env = dict(os.environ, ALSA_CONFIG_PATH=str(config), LADSPA_PATH=str(module_dir))
            qa_options = []
            mode = "default"
            report = args.out.resolve() / layout
            if args.restart_policy or args.transparent_policy or args.external_owner:
                chain = temp / "surround-chain.json"
                settings = chain_config(graph, layout, args.transparent_policy)
                if args.external_owner:
                    settings["logilux.qa.external-owner"] = True
                    mode = "external"
                elif args.transparent_policy:
                    mode = "transparent"
                else:
                    mode = "restart"
                chain.write_text(json.dumps(settings))
                qa_options = ["--wireplumber-surround-qa", str(chain), "--expect-wireplumber-restart"]
                report /= f"policy-{mode}"
            elif args.stream_policy:
                qa_options = ["--wireplumber-eq-leases", "--expect-wireplumber-restart"]
                env["LOGILUX_SURROUND_OWNER_TEST_HELPER"] = str(args.surround_helper.resolve(strict=True))
                report /= "policy-stream"
                mode = "stream"
            subprocess.run([sys.executable, ROOT / "tests/private_audio.py",
                            "--out", report, "--timeout", "45", *qa_options, "--",
                            sys.executable, Path(__file__).resolve(), str(graph), layout, str(output),
                            mode],
                           env=env, check=True)


if __name__ == "__main__":
    if os.environ.get("LOGILUX_PRIVATE_AUDIO") == "1":
        graph, layout, output, mode = sys.argv[1:]
        channels = {"5.1": 6, "7.1": 8}[layout]
        if mode == "stream":
            verify_stream_policy(layout, channels, Path(output),
                                 Path(os.environ["LOGILUX_SURROUND_OWNER_TEST_HELPER"]),
                                 Path(os.environ["LOGILUX_PRIVATE_WP_RESTART"]))
        elif mode == "transparent":
            verify_transparent(layout, channels, Path(output),
                               Path(os.environ["LOGILUX_PRIVATE_WP_RESTART"]))
        elif restart := os.environ.get("LOGILUX_PRIVATE_WP_RESTART"):
            verify_restart(layout, channels, Path(output), Path(restart), graph if mode == "external" else None)
        else:
            verify(graph, layout, channels, Path(output), create_sink())
    else:
        main()
