#!/usr/bin/env python3
"""Measure microphone DSP with the original capture stream still connected."""
import argparse
import copy
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import uuid

from in_place_audio import (
    capture_command, command, effect_lease, endpoints, node_record, rms_amplitude, running_client,
)


def voice_config(boost):
    presets = Path(__file__).resolve().parents[1] / "assets/bluevoice/pro-x2-presets.json"
    blue_voice = json.loads(presets.read_text())[0]["settings"]
    for effect in ("high_pass_filter", "multi_band_eq", "noise_reduction", "de_popper", "de_esser"):
        blue_voice[effect]["enabled"] = False
    blue_voice["gating_compressor"].update(noise_gate_enabled=False, compressor_enabled=False)
    blue_voice["hard_limiter"].update(enabled=True, boost=boost)
    return dict(eq=[0.] * 10, gate_db=-50., threshold_db=-18., ratio=3.,
                bypass=False, blue_voice=blue_voice)


def main(helper, auxiliary):
    runtime = Path(os.environ["PIPEWIRE_RUNTIME_DIR"])
    assert runtime.parent.name.startswith("logilux-audio-qa-")
    assert os.environ["LOGILUX_PRIVATE_AUDIO"] == os.environ["LOGILUX_PRIVATE_EQ_LEASES"] == "1"
    source = "logilux_input_fixture"
    fifo = runtime / "input.fifo"
    channel_map = "aux0" if auxiliary else "mono"
    module = command("pactl", "load-module", "module-pipe-source", f"source_name={source}",
                     f"file={fifo}", "rate=48000", "channels=1", f"channel_map={channel_map}",
                     "source_properties=priority.session=-200 media.class=Audio/Source")
    writer = '''import array, math, sys
pcm = array.array("h", (int(8000 * math.sin(2 * math.pi * i / 384)) for i in range(384))).tobytes() * 32
with open(sys.argv[1], "wb", buffering=0) as stream:
    while True:
        stream.write(pcm)
'''
    try:
        serial = int(node_record(source)["info"]["props"]["object.serial"])
        spec = dict(source=dict(source=source, node=source, serial=serial, monitor=False,
                                layout="AuxMono" if auxiliary else "Mono"),
                    graph=uuid.uuid4().hex, config=voice_config(6.))
        devices = endpoints()
        assert command(helper, "probe-mic", json.dumps(spec)).endswith(" 1 yes")
        with running_client([sys.executable, "-c", writer, str(fifo)]):
            with effect_lease(helper, "start-mic", spec):
                assert endpoints() == devices
            stream_name = "logilux_retained_capture_fixture"
            recorder = [*capture_command(source), f"--channel-map={channel_map}",
                        f"--property=node.name={stream_name}"]
            with tempfile.TemporaryFile(dir=runtime) as recording, running_client(recorder, stdout=recording):
                def sample():
                    deadline = time.monotonic() + 4
                    earliest = os.fstat(recording.fileno()).st_size + 28800
                    while (end := os.fstat(recording.fileno()).st_size) < earliest:
                        assert time.monotonic() < deadline, "Capture stopped producing PCM"
                        time.sleep(.025)
                    end -= end % 2
                    return rms_amplitude(os.pread(recording.fileno(), 9600, end - 9600))

                baseline = sample()
                assert baseline > 2000, baseline
                first_stream = node_record(stream_name)["info"]["props"]["object.serial"]
                with effect_lease(helper, "start-mic", spec):
                    boosted = sample()
                    assert 1.85 < boosted / baseline < 2.10, (baseline, boosted)
                    updated = copy.deepcopy(spec)
                    updated["config"] = voice_config(0.)
                    assert command(helper, "set-mic", json.dumps(updated)) == "Verified"
                    flat = sample()
                    assert 0.90 < flat / baseline < 1.10, (baseline, flat)
                    wrong_identity = copy.deepcopy(spec)
                    wrong_identity["graph"] = uuid.uuid4().hex
                    rejected = subprocess.run([helper, "set-mic", json.dumps(wrong_identity)],
                                              capture_output=True, text=True, timeout=5)
                    assert rejected.returncode != 0 and "no matching" in rejected.stderr, rejected
                    assert command(helper, "set-mic", json.dumps(spec)) == "Verified"
                    assert 1.85 < sample() / baseline < 2.10
                restored = sample()
                assert 0.90 < restored / baseline < 1.10, (baseline, restored)
                restarted = copy.deepcopy(spec)
                restarted["graph"] = uuid.uuid4().hex
                with effect_lease(helper, "start-mic", restarted, crash=True):
                    assert 1.85 < sample() / baseline < 2.10
                assert 0.90 < sample() / baseline < 1.10
                restart_request = os.environ.get("LOGILUX_PRIVATE_WP_RESTART")
                if restart_request:
                    restarted["graph"] = uuid.uuid4().hex
                    with effect_lease(helper, "start-mic", restarted, disconnected=True) as lease:
                        assert 1.85 < sample() / baseline < 2.10
                        Path(restart_request).touch(exist_ok=False)
                        assert lease.wait(timeout=5) == 1
                        deadline = time.monotonic() + 6
                        while not command(helper, "probe-mic", json.dumps(spec)).endswith(" 1 yes"):
                            assert time.monotonic() < deadline, "WirePlumber did not restore the policy"
                            time.sleep(.025)
                    assert 0.90 < sample() / baseline < 1.10
                assert node_record(stream_name)["info"]["props"]["object.serial"] == first_stream
                assert endpoints() == devices
        print(json.dumps(dict(layout=channel_map, baseline=baseline, boosted=boosted, flat=flat, restored=restored,
                              retained_capture=first_stream, unchanged_devices=True)))
    finally:
        command("pactl", "unload-module", module)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("helper")
    parser.add_argument("--aux", action="store_true", help="Use a one-channel AUX0 capture profile")
    args = parser.parse_args()
    main(args.helper, args.aux)
