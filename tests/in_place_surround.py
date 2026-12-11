#!/usr/bin/env python3
"""Verify multichannel DSP on an existing stereo sink in a private audio session."""
import argparse
import cmath
import json
import math
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
RATE = 48000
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


def sink_inventory():
    sinks = json.loads(command("pactl", "--format=json", "list", "sinks"))
    return {sink["name"]: (sink["index"], sink["properties"]["object.serial"], sink["channel_map"])
            for sink in sinks}


def wait_for(check, reason):
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        if result := check():
            return result
        time.sleep(0.025)
    raise RuntimeError(reason)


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


def measure(data, frequencies, channels):
    stereo = list(struct.iter_unpack("<hh", data[:len(data) // 4 * 4]))
    samples = stereo[-4800:]
    assert len(samples) == 4800, len(stereo)
    bank = struct.unpack("<4608f", (ROOT / "assets/audio/sadie-ii-d2-48k.f32le").read_bytes())
    placement = (0, 1, 2, None, 3, 4) if channels == 6 else (0, 1, 2, None, 7, 8, 5, 6)
    for ear in range(2):
        for position, hz in zip(placement, frequencies):
            phase = cmath.exp(-1j * math.tau * hz / RATE)
            actual = 2 * abs(sum(frame[ear] * phase**n for n, frame in enumerate(samples)))
            actual /= len(samples) * 32768
            if position is None:
                alpha = 0.01558524
                expected = abs(0.025 * alpha / (1 - (1 - alpha) * phase))
            else:
                start = (position * 2 + ear) * 256
                expected = 0.05 * abs(sum(tap * phase**n for n, tap in enumerate(bank[start:start + 256])))
            assert abs(actual - expected) < 0.0005, (ear, hz, actual, expected)
            print(f"ear={ear} tone={hz} Hz measured={actual:.4f} expected={expected:.4f}")
    print(f"Measured audio from {len(stereo)} stereo frames.")


def verify(graph, layout, output):
    if os.environ.get("LOGILUX_PRIVATE_AUDIO") != "1":
        raise RuntimeError("Run this audio fixture through tests/private_audio.py")
    channels = 6 if layout == "5.1" else 8
    frequencies = tuple(range(600, 600 + 300 * channels, 300))
    pcm = struct.Struct("<" + "f" * channels)
    # All tones repeat exactly after 160 frames at 48 kHz.
    period = b"".join(pcm.pack(*(0.1 * math.sin(math.tau * frame * hz / RATE)
                                for hz in frequencies)) for frame in range(160))
    tone = output.with_name("tones.raw")
    tone.write_bytes(period * (RATE * 4 // 160))

    alsa = {"factory.name": "api.alsa.pcm.sink", "node.name": SINK, "media.class": "Audio/Sink",
            "object.linger": True, "priority.session": -50, "audio.channels": 2, "audio.rate": RATE,
            "audio.format": "S16LE", "audio.position": ["FL", "FR"], "api.alsa.path": "logiluxqa",
            "api.alsa.disable-mmap": True}
    pipewire_objects()
    command("pw-cli", "create-node", "adapter", json.dumps(alsa))
    node = wait_for(lambda: next((obj["id"] for obj in pipewire_objects()
                                 if obj["type"] == "PipeWire:Interface:Node"
                                 and obj["info"]["props"].get("node.name") == SINK), None),
                    "ALSA file sink did not register")
    wait_for(lambda: sink_inventory().get(SINK), "PulseAudio did not see the sink")
    original = sink_inventory()
    assert original[SINK][2] == "front-left,front-right", original

    try:
        configure_input(node, POSITIONS[:channels])
        set_filter(node, command(graph, layout))
        play = ["pacat", "--raw", f"--rate={RATE}", "--format=float32le", f"--channels={channels}",
                "--channel-map=" + ",".join(PULSE_POSITIONS[:channels]), "--no-remap", "--no-remix",
                "--device=" + SINK]
        with tone.open("rb") as source, subprocess.Popen(play, stdin=source) as player:
            try:
                wait_for(lambda: output.exists() and output.stat().st_size >= RATE * 4,
                         "The ALSA file sink did not receive enough audio")
                assert player.poll() is None, player.returncode
                assert sink_inventory() == original, sink_inventory()
                measure(output.read_bytes(), frequencies, channels)
            finally:
                if player.poll() is None:
                    player.terminate()
                    player.wait(timeout=4)
    finally:
        set_filter(node, None)
        configure_input(node, POSITIONS[:2])
        assert sink_inventory() == original, sink_inventory()
    print(f"{layout} verified with the same sink IDs, serials and advertised maps.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--graph", type=Path, required=True)
    parser.add_argument("--module-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, default=ROOT / "target/in-place-surround")
    args = parser.parse_args()
    graph = args.graph.resolve(strict=True)
    module_dir = args.module_dir.resolve(strict=True)
    for layout in ("5.1", "7.1"):
        with tempfile.TemporaryDirectory(prefix="logilux-surround-qa-") as directory:
            temp = Path(directory)
            output = temp / "stereo.raw"
            config = temp / "alsa.conf"
            config.write_text('pcm.null { type null }\n'
                              'pcm.logiluxqa { type file slave.pcm "null" format "raw" '
                              f'file {json.dumps(str(output))} }}\n')
            env = dict(os.environ, ALSA_CONFIG_PATH=str(config), LADSPA_PATH=str(module_dir))
            subprocess.run([sys.executable, ROOT / "tests/private_audio.py",
                            "--out", args.out.resolve() / layout, "--timeout", "25", "--",
                            sys.executable, Path(__file__).resolve(), str(graph), layout, str(output)],
                           env=env, check=True)


if __name__ == "__main__":
    if os.environ.get("LOGILUX_PRIVATE_AUDIO") == "1":
        graph, layout, output = sys.argv[1:]
        verify(graph, layout, Path(output))
    else:
        main()
