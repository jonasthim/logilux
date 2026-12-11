#!/usr/bin/env python3
"""Verify exact device permission restoration in a private PipeWire server."""
from contextlib import contextmanager
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import uuid

from in_place_audio import effect_lease
from in_place_surround import (RATE, command, measure, pipewire_objects, play_tones,
                               sink_inventory, spectrum, wait_for)

INHERITED = 0xFFFFFFFF
READ = 0o400
EXECUTE = 0o100
LINK = 0o020


def fixture_client(lease):
    for obj in pipewire_objects():
        props = obj.get("info", {}).get("props", {})
        if obj["type"] == "PipeWire:Interface:Client" and props.get("logilux.qa.filter-lease") == lease:
            return obj["id"], int(props["object.serial"])
    return None


def sink_id(name):
    return next((obj["id"] for obj in pipewire_objects()
                 if obj.get("info", {}).get("props", {}).get("node.name") == name), None)


def effective(rows, node):
    explicit = rows.get(node, INHERITED)
    return rows[INHERITED] if explicit == INHERITED else explicit


def verify_render(runtime, sink_name, frontend_name, render_name, channel_map, channels):
    for channel in ("FL", "FR"):
        command("pw-link", f"{render_name}:output_{channel}", f"{sink_name}:playback_{channel}")
    recorder = ["parec", "--raw", f"--rate={RATE}", "--format=s16le", "--channels=2",
                f"--device={sink_name}.monitor"]
    with tempfile.TemporaryDirectory(dir=runtime) as directory:
        audio = Path(directory) / "stereo.raw"
        with audio.open("wb") as file, subprocess.Popen(recorder, stdout=file) as capture:
            try:
                frequencies = range(600, 600 + 300 * channels, 300)

                def captured():
                    data = audio.read_bytes()
                    if len(data) >= RATE * 4 and spectrum(data, [600])[0][0] > 0.02:
                        return data
                    return None

                with play_tones(audio, channel_map, 8, remix=True, sink=frontend_name):
                    pcm = wait_for(captured, "The manually linked surround output did not deliver audio")
                    measure(pcm, frequencies, channels)
                assert capture.poll() is None, capture.returncode
            finally:
                capture.terminate()
                capture.wait(timeout=4)


@contextmanager
def client_fixture(binary, lease):
    with subprocess.Popen([binary, lease]) as process:
        try:
            client = wait_for(lambda: fixture_client(lease), "The private permission client did not register")
            yield client
        finally:
            process.terminate()
            process.wait(timeout=4)


def main(snapshot, client_binary, audio_helper):
    runtime = Path(os.environ["PIPEWIRE_RUNTIME_DIR"])
    assert runtime.parent.name.startswith("logilux-audio-qa-")
    assert os.environ["LOGILUX_PRIVATE_AUDIO"] == "1"
    assert os.environ["XDG_RUNTIME_DIR"] == str(runtime)

    sink_name = "logilux_qa_baseline"
    sink = wait_for(lambda: sink_id(sink_name), "The private playback sink did not register")
    [original_sink] = [obj for obj in pipewire_objects() if obj["id"] == sink]
    serial = int(original_sink["info"]["props"]["object.serial"])
    default_sink = command("pactl", "get-default-sink")
    original_inventory = sink_inventory()

    def rejected(spec, reason, **env):
        result = subprocess.run([audio_helper, "stage-surround", json.dumps(spec)],
                                env=dict(os.environ, **env), capture_output=True, text=True, timeout=5)
        assert result.returncode != 0 and reason in result.stderr, result
        assert sink_inventory() == original_inventory

    def permissions(client):
        return {node: mask for node, mask in json.loads(command(snapshot, str(client[1])))
                if node == INHERITED or mask != INHERITED}

    def write(client, node, mask):
        assert fixture_client(leases[client]) == client
        command("pw-cli", "permissions", str(client[0]), str(node), str(mask))
        assert permissions(client)[node] == mask

    @contextmanager
    def hide_explicit(client):
        original = permissions(client).get(sink, INHERITED)
        if original == INHERITED or not original & READ:
            yield False
            return
        write(client, sink, 0)
        try:
            yield True
        finally:
            if permissions(client).get(sink, INHERITED) == 0:
                write(client, sink, original)

    with (
        client_fixture(client_binary, "visibility-restricted") as restricted,
        client_fixture(client_binary, "visibility-denied") as denied,
        client_fixture(client_binary, "visibility-inherited") as inherited,
    ):
        leases = {restricted: "visibility-restricted", denied: "visibility-denied",
                  inherited: "visibility-inherited"}
        write(restricted, sink, READ | EXECUTE)
        write(denied, sink, 0)
        restricted_before = permissions(restricted)
        denied_before = permissions(denied)
        inherited_before = permissions(inherited)
        assert inherited_before[INHERITED] & READ
        assert inherited_before.get(sink, INHERITED) == INHERITED
        with hide_explicit(denied) as hidden:
            assert hidden is False
        with hide_explicit(inherited) as hidden:
            assert hidden is False
        with hide_explicit(restricted) as hidden:
            assert hidden is True
            held = permissions(restricted)
            assert held == restricted_before | {sink: 0}
        assert permissions(restricted) == restricted_before
        assert permissions(denied) == denied_before
        assert permissions(inherited) == inherited_before

        with hide_explicit(restricted) as hidden:
            assert hidden is True
            write(restricted, sink, LINK)
        assert permissions(restricted) == restricted_before | {sink: LINK}
        write(restricted, sink, restricted_before[sink])

        for layout, channels, crash in (("Surround51", 6, False), ("Surround71", 8, True)):
            graph = uuid.uuid4().hex
            frontend_name = f"logilux_qa_surround_staged_{graph}"
            render_name = f"logilux_qa_surround_render_{graph}"
            spec = {"sink": sink_name, "serial": serial, "layout": layout, "graph": graph, "gains": [0.0] * 10}
            with effect_lease(audio_helper, "stage-surround", spec, crash=crash):
                frontend = wait_for(lambda: sink_id(frontend_name), "The staged surround sink did not register")
                render = wait_for(lambda: sink_id(render_name), "The staged playback node did not register")
                advertised = wait_for(lambda: sink_inventory().get(frontend_name),
                                      "PulseAudio did not see the staged surround sink")
                assert len(advertised[2].split(",")) == channels, advertised
                assert effective(permissions(denied), frontend) & READ
                for client in leases:
                    before = permissions(client)
                    original = effective(before, sink)
                    offered = effective(before, frontend)
                    if offered != original:
                        assert offered & original == original
                        write(client, frontend, original)
                        assert permissions(client) == before | {frontend: original}
                    assert effective(permissions(client), frontend) == original
                objects = pipewire_objects()
                assert not any(obj["type"] == "PipeWire:Interface:Link"
                               and obj["info"]["output-node-id"] == render for obj in objects)
                assert command("pactl", "get-default-sink") == default_sink
                verify_render(runtime, sink_name, frontend_name, render_name, advertised[2].split(","), channels)
            wait_for(lambda: sink_id(frontend_name) is None and sink_id(render_name) is None,
                     "The helper left a staged surround endpoint behind")
            wait_for(lambda: sink_inventory() == original_inventory,
                     "PulseAudio kept a staged surround endpoint after helper exit")
        rejected(spec, "Surround staging requires the private audio fixture", LOGILUX_PRIVATE_AUDIO="")
        rejected({**spec, "serial": 1}, "Selected PipeWire sink disappeared")
        rejected({**spec, "layout": "Stereo"}, "PipeWire surround requires a multichannel layout")
    print("Explicit read/execute access restored. Denied and inherited entries stayed unchanged.")
    print("A different per-object permission written while hidden survived fixture cleanup.")
    print("The 5.1 and 7.1 staged sinks matched the original access while playback stayed unlinked.")
    print("Explicit links delivered verified binaural PCM to the original sink.")
    print("Normal stop and forced helper exit removed both owned nodes.")


if __name__ == "__main__":
    main(*sys.argv[1:])
