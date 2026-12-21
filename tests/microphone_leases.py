#!/usr/bin/env python3
"""Measure microphone DSP with the original capture stream still connected."""
import argparse
import array
import copy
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

from in_place_audio import (
    capture_command, command, effect_lease, endpoints, node_record, rms_amplitude, running_client,
)

FIXTURE_TONES = [(50, 1200), (375, 7200), (12000, 1200)]


def voice_config(boost):
    presets = Path(__file__).resolve().parents[1] / "assets/bluevoice/pro-x2-presets.json"
    blue_voice = json.loads(presets.read_text())[0]["settings"]
    for effect in ("high_pass_filter", "multi_band_eq", "noise_reduction", "de_popper", "de_esser"):
        blue_voice[effect]["enabled"] = False
    blue_voice["gating_compressor"].update(noise_gate_enabled=False, compressor_enabled=False)
    blue_voice["hard_limiter"].update(enabled=True, boost=boost)
    return dict(eq=[0.] * 10, gate_db=-50., threshold_db=-18., ratio=3.,
                bypass=False, blue_voice=blue_voice)


def tone_amplitude(pcm, frequency):
    samples = array.array("h", pcm)
    if sys.byteorder != "little":
        samples.byteswap()
    angular_step = math.tau * frequency / 48000
    real = sum(value * math.cos(index * angular_step) for index, value in enumerate(samples))
    imag = sum(value * math.sin(index * angular_step) for index, value in enumerate(samples))
    return 2 * math.hypot(real, imag) / len(samples)


@contextmanager
def input_fixture(runtime, source, channel_map):
    # Keep a file-backed source for tests that replace the session manager.
    # The fixture does not then depend on a separate monitor link surviving.
    pcm = array.array("h", (
        int(sum(amplitude * math.sin(math.tau * frequency * i / 48000)
                for frequency, amplitude in FIXTURE_TONES))
        for i in range(3840)
    ))
    if sys.byteorder != "little":
        pcm.byteswap()
    samples = runtime / "microphone-tones.pcm"
    # The private harness allows 180 seconds for the graph recovery case.
    # Keep the finite file alive through that window and a cleanup margin;
    # running_client still requires the player to remain alive until teardown.
    samples.write_bytes(pcm.tobytes() * 3000)

    sink = "logilux_fixture_tone_sink"
    channel = channel_map.upper()
    loopback = ["pw-loopback", "--channels=1", f"--channel-map=[ {channel} ]",
                f"--capture-props={{node.name={sink} media.class=Audio/Sink priority.session=-200}}",
                f"--playback-props={{node.name={source} media.class=Audio/Source priority.session=-200}}"]
    player = ["pw-cat", "--playback", "--raw", "--rate=48000", "--channels=1", "--format=s16",
              f"--channel-map=[ {channel} ]", f"--target={sink}", str(samples)]
    with running_client(loopback) as relay:
        deadline = time.monotonic() + 4
        while True:
            try:
                node_record(sink)
                node_record(source)
                break
            except StopIteration:
                assert relay.poll() is None and time.monotonic() < deadline, "Fixture loopback did not start"
                time.sleep(.025)
        with running_client(player):
            yield


@contextmanager
def oscillator_fixture(runtime, source, channel_map):
    # Generate the stimulus at the live graph clock. The baseline sink's
    # monitor supplies the clock while its WirePlumber session is active.
    nodes = [dict(type="builtin", name=f"tone{index}", label="sine",
                  control=dict(Freq=frequency, Ampl=amplitude / 32768))
             for index, (frequency, amplitude) in enumerate(FIXTURE_TONES, 1)]
    nodes.append(dict(type="builtin", name="mix", label="mixer"))
    graph = dict(nodes=nodes, inputs=[None], outputs=["mix:Out"], links=[
        {"output": f"tone{index}:Out", "input": f"mix:In {index}"}
        for index in range(1, len(FIXTURE_TONES) + 1)
    ])
    args = {
        "filter.graph": graph,
        "audio.channels": 1,
        "audio.position": [channel_map.upper()],
        "capture.props": {"node.name": "logilux_fixture_tone_clock", "audio.position": ["MONO"],
                          "stream.capture.sink": True, "target.object": "logilux_qa_baseline",
                          "node.dont-fallback": True},
        "playback.props": {"node.name": source, "media.class": "Audio/Source", "priority.session": -200},
    }
    config = runtime / "microphone-tones.conf"
    config.write_text(f"""
context.spa-libs = {{
    audio.convert.* = audioconvert/libspa-audioconvert
    support.* = support/libspa-support
}}
context.modules = [
    {{ name = libpipewire-module-protocol-native }}
    {{ name = libpipewire-module-client-node }}
    {{ name = libpipewire-module-adapter }}
    {{ name = libpipewire-module-filter-chain args = {json.dumps(args)} }}
]
""")
    with running_client(["pipewire", "-c", str(config)]) as oscillator:
        deadline = time.monotonic() + 4
        while True:
            try:
                node_record(source)
                break
            except StopIteration:
                assert oscillator.poll() is None and time.monotonic() < deadline, "Fixture tone source did not start"
                time.sleep(.025)
        yield


def expect_activity(lease, *expected):
    observed = None
    deadline = time.monotonic() + 6
    while time.monotonic() < deadline:
        lease.stdin.write('?')
        lease.stdin.flush()
        ready, _, _ = select.select([lease.stdout], [], [], 1)
        assert ready, 'Microphone activity query timed out'
        observed = lease.stdout.read(1)
        assert observed in ('0', '1', *expected), ('Invalid microphone activity reply', observed)
        if observed in expected:
            return
        time.sleep(.075)
    raise AssertionError(f'Microphone activity stayed {observed}; expected {expected}')


def verify_activity(helper, spec, recorder, recorder_env, endpoints_before):
    with effect_lease(helper, 'start-mic', spec) as lease:
        expect_activity(lease, '0')
        setup_name = 'logilux_microphone_setup'
        source = spec['source']['source']
        setup = [*capture_command(source), f'--property=node.name={setup_name}']
        with running_client(setup, stdout=subprocess.DEVNULL):
            deadline = time.monotonic() + 4
            while True:
                rows = json.loads(command('pw-dump'))
                node_ids = {row['info']['props'].get('node.name'): row['id']
                            for row in rows if row['type'] == 'PipeWire:Interface:Node'}
                if any(row['info']['state'] == 'active'
                       and row['info']['output-node-id'] == node_ids.get(source)
                       and row['info']['input-node-id'] == node_ids.get(setup_name)
                       for row in rows if row['type'] == 'PipeWire:Interface:Link'):
                    break
                assert time.monotonic() < deadline, 'Setup stream never acquired an active link'
                time.sleep(.025)
            # Keep the setup stream attached across several activity observations.
            for _ in range(3):
                time.sleep(.075)
                expect_activity(lease, '0')
        with running_client(recorder, env=recorder_env, stdout=subprocess.DEVNULL):
            expect_activity(lease, '1')
            assert endpoints() == endpoints_before
        expect_activity(lease, '0')
        assert endpoints() == endpoints_before


def main(helper, auxiliary, alsa, graph_rate):
    runtime = Path(os.environ["PIPEWIRE_RUNTIME_DIR"])
    assert runtime.parent.name.startswith("logilux-audio-qa-")
    assert os.environ["LOGILUX_PRIVATE_AUDIO"] == os.environ["LOGILUX_PRIVATE_EQ_LEASES"] == "1"
    if graph_rate is not None:
        command("pw-metadata", "-n", "settings", "0", "clock.force-rate", str(graph_rate))
    source = "logilux_input_fixture"
    channel_map = "aux0" if auxiliary else "mono"
    fixture = oscillator_fixture if alsa and not os.environ.get("LOGILUX_PRIVATE_WP_RESTART") else input_fixture
    with fixture(runtime, source, channel_map):
        serial = int(node_record(source)["info"]["props"]["object.serial"])
        spec = dict(source=dict(source=source, node=source, serial=serial, monitor=False,
                                layout="AuxMono" if auxiliary else "Mono"),
                    graph=uuid.uuid4().hex, config=voice_config(6.))
        devices = endpoints()
        defaults = tuple(command("pactl", f"get-default-{kind}") for kind in ("sink", "source"))
        probe = command(helper, "probe-mic", json.dumps(spec))
        assert probe.endswith(" 2 yes"), probe
        with effect_lease(helper, "start-mic", {**spec, "report_cookie": True}) as lease:
            assert endpoints() == devices
            cookie = lease.server_cookie
        # A new core can reuse the old serial. The same-core identity mismatch
        # must still fail, while a retired core cannot own this graph.
        replaced = copy.deepcopy(spec)
        replaced["source"]["node"] = "different_node_reusing_fixture_serial"
        replaced["server_cookie"] = cookie
        checked = subprocess.run([helper, "verify-mic-detached", json.dumps(replaced)],
                                 capture_output=True, text=True, timeout=3)
        assert checked.returncode != 0, checked.stdout
        replaced["server_cookie"] = cookie ^ 1
        checked = subprocess.run([helper, "verify-mic-detached", json.dumps(replaced)],
                                 capture_output=True, text=True, timeout=3)
        assert checked.returncode != 0, checked.stdout
        endpoint = Path(os.environ.get("PIPEWIRE_RUNTIME_DIR", os.environ["XDG_RUNTIME_DIR"])) / os.environ.get("PIPEWIRE_REMOTE", "pipewire-0")
        assert command("env", f"LOGILUX_DIRECT_MICROPHONE_RECOVERY_SOCKET={endpoint}",
                       helper, "verify-mic-detached", json.dumps(replaced)) == "Detached"
        # Closing before the handoff query must release the still-warm input.
        with effect_lease(helper, "start-mic-handoff", spec):
            assert endpoints() == devices
        # The setup stream is not a recording client.
        with effect_lease(helper, "start-mic-handoff", spec) as lease:
            lease.stdin.write("!")
            lease.stdin.flush()
            ready, _, _ = select.select([lease.stdout], [], [], 2)
            assert ready and lease.stdout.read(1) == "0", "The setup stream counted as a recorder"
        stream_name = "logilux_retained_capture_fixture"
        recorder = [*capture_command(source), f"--channel-map={channel_map}",
                    f"--property=node.name={stream_name}"]
        recorder_env = None
        if alsa:
            # Only expose the PipeWire PCM to this recorder, even on a host
            # with its own ALSA aliases or default hardware device.
            config = runtime / "logilux-alsa.conf"
            config.write_text("pcm.pipewire { type pipewire }\n")
            recorder_env = dict(os.environ, ALSA_CONFIG_PATH=str(config), PIPEWIRE_NODE=source,
                                PIPEWIRE_PROPS=f"node.name={stream_name}")
            recorder = ["arecord", "-q", "-D", "pipewire", "-t", "raw", "-f", "S16_LE",
                        "-c", "1", "-r", "48000", "--buffer-time=40000", "--period-time=10000"]
        verify_activity(helper, spec, recorder, recorder_env, devices)
        with tempfile.TemporaryFile(dir=runtime) as recording, running_client(
            recorder, env=recorder_env, stdout=recording,
        ):
            def sample_pcm():
                deadline = time.monotonic() + 4
                # The ALSA client can still have PCM queued in the plugin
                # when a live update returns. Measure after that backlog.
                advance = 57600 if alsa else 28800
                earliest = os.fstat(recording.fileno()).st_size + advance
                while (end := os.fstat(recording.fileno()).st_size) < earliest:
                    assert time.monotonic() < deadline, "Capture stopped producing PCM"
                    time.sleep(.025)
                end -= end % 2
                return os.pread(recording.fileno(), 19200, end - 19200)

            def sample():
                return rms_amplitude(sample_pcm())

            baseline_pcm = sample_pcm()
            baseline = rms_amplitude(baseline_pcm)
            assert baseline > 2000, baseline
            stream_properties = node_record(stream_name)["info"]["props"]
            first_stream = stream_properties["object.serial"]
            if alsa:
                assert stream_properties.get("target.object") == source, stream_properties
            with effect_lease(helper, "start-mic", spec):
                boosted = sample()
                assert 1.85 < boosted / baseline < 2.10, (baseline, boosted)
                updated = copy.deepcopy(spec)
                updated["config"] = voice_config(0.)
                assert command(helper, "set-mic", json.dumps(updated)) == "Verified"
                flat_pcm = sample_pcm()
                flat = rms_amplitude(flat_pcm)
                assert 0.90 < flat / baseline < 1.10, (baseline, flat)

                def update_and_capture():
                    assert command(helper, "set-mic", json.dumps(updated)) == "Verified"
                    pcm = sample_pcm()
                    assert node_record(stream_name)["info"]["props"]["object.serial"] == first_stream
                    assert endpoints() == devices
                    assert tuple(command("pactl", f"get-default-{kind}")
                                 for kind in ("sink", "source")) == defaults
                    return pcm

                def capture_character(character):
                    updated["config"]["character"] = character
                    return update_and_capture()

                carrier = tone_amplitude(flat_pcm, 375)
                pitch_levels = {}
                for character, semitones in (("giant", -7), ("chipmunk", 7)):
                    shifted_hz = 375 * 2 ** (semitones / 12)
                    shifted_pcm = capture_character(character)
                    shifted_level = tone_amplitude(shifted_pcm, shifted_hz) / carrier
                    original_level = tone_amplitude(shifted_pcm, 375) / carrier
                    assert tone_amplitude(flat_pcm, shifted_hz) < .10 * carrier
                    assert shifted_level > .20 and shifted_level > 4 * original_level, (
                        character, shifted_hz, shifted_level, original_level,
                    )
                    pitch_levels[character] = dict(hz=shifted_hz, shifted=shifted_level,
                                                   original=original_level)

                robot_pcm = capture_character("robot")
                for sideband_hz in (305, 445):
                    unprocessed = tone_amplitude(flat_pcm, sideband_hz) / carrier
                    processed = tone_amplitude(robot_pcm, sideband_hz) / carrier
                    assert unprocessed < .10 and .25 < processed < .50, (
                        sideband_hz, unprocessed, processed,
                    )

                radio_pcm = capture_character("radio")
                radio_levels = {frequency: tone_amplitude(radio_pcm, frequency)
                                / tone_amplitude(flat_pcm, frequency)
                                for frequency in (50, 375, 12000)}
                assert radio_levels[375] > .40, radio_levels
                for frequency in (50, 12000):
                    assert radio_levels[frequency] < .25 * radio_levels[375], radio_levels

                off_pcm = capture_character("off")
                for frequency in (50, 375, 12000):
                    restored_level = tone_amplitude(off_pcm, frequency) / tone_amplitude(flat_pcm, frequency)
                    assert .90 < restored_level < 1.10, (frequency, restored_level)
                cleanup_levels = {}
                for effect, frequency, target, reference, threshold, bounds in (
                    ("de_popper", 375, 375, 12000, -30.0, (.20, .30)),
                    ("de_esser", 10000, 12000, 375, -45.0, (.53, .72)),
                ):
                    band = updated["config"]["blue_voice"][effect]
                    band.update(enabled=True, frequency=frequency, width=2.0, threshold=threshold,
                                max_attenuation=-20.0, attack=1.0, release=80.0)
                    cleaned = update_and_capture()
                    target_gain = tone_amplitude(cleaned, target) / tone_amplitude(off_pcm, target)
                    retained_gain = tone_amplitude(cleaned, reference) / tone_amplitude(off_pcm, reference)
                    assert bounds[0] < target_gain < bounds[1], (effect, target_gain)
                    assert .88 < retained_gain < 1.12, (effect, retained_gain)
                    cleanup_levels[effect] = dict(target=target_gain, retained=retained_gain)
                    band["enabled"] = False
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
                with effect_lease(helper, "start-mic", restarted) as lease:
                    assert 1.85 < sample() / baseline < 2.10
                    Path(restart_request).touch(exist_ok=False)
                    expect_activity(lease, '2', '3')
                    deadline = time.monotonic() + 6
                    while not command(helper, "probe-mic", json.dumps(spec)).endswith(" 2 yes"):
                        assert time.monotonic() < deadline, "WirePlumber did not restore the policy"
                        time.sleep(.025)
                assert 0.90 < sample() / baseline < 1.10
            assert node_record(stream_name)["info"]["props"]["object.serial"] == first_stream
            assert endpoints() == devices
        print(json.dumps(dict(layout=channel_map, client="ALSA PipeWire PCM" if alsa else "PulseAudio",
                              forced_graph_rate=graph_rate,
                              baseline=baseline, boosted=boosted, flat=flat, restored=restored,
                              pitch_levels=pitch_levels, robot_sidebands_hz=[305, 445], radio_levels=radio_levels,
                              cleanup_levels=cleanup_levels, retained_capture=first_stream,
                              unchanged_devices=True)))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("helper")
    parser.add_argument("--aux", action="store_true", help="Use a one-channel AUX0 capture profile")
    parser.add_argument("--alsa", action="store_true", help="Record through the ALSA PipeWire PCM")
    parser.add_argument("--graph-rate", type=int, choices=(32000, 44100, 48000, 88200, 96000, 176400, 192000),
                        help="Force the graph rate of this private PipeWire server")
    args = parser.parse_args()
    main(args.helper, args.aux, args.alsa, args.graph_rate)
