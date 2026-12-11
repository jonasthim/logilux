#!/usr/bin/env python3
"""Verify exact device permission restoration in a private PipeWire server."""
from contextlib import contextmanager
import json
import os
from pathlib import Path
import subprocess
import sys

from in_place_surround import command, pipewire_objects, wait_for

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


@contextmanager
def client_fixture(binary, lease):
    with subprocess.Popen([binary, lease]) as process:
        try:
            client = wait_for(lambda: fixture_client(lease), "The private permission client did not register")
            yield client
        finally:
            process.terminate()
            process.wait(timeout=4)


def main(snapshot, client_binary):
    runtime = Path(os.environ["PIPEWIRE_RUNTIME_DIR"])
    assert runtime.parent.name.startswith("logilux-audio-qa-")
    assert os.environ["LOGILUX_PRIVATE_AUDIO"] == "1"
    assert os.environ["XDG_RUNTIME_DIR"] == str(runtime)

    sink = wait_for(lambda: sink_id("logilux_qa_baseline"), "The private playback sink did not register")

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

        frontend_name = "logilux_qa_unrouted_surround"
        module = command("pactl", "load-module", "module-null-sink", f"sink_name={frontend_name}")
        try:
            frontend = wait_for(lambda: sink_id(frontend_name), "The private surround sink did not register")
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
        finally:
            command("pactl", "unload-module", module)
    print("Explicit read/execute access restored. Denied and inherited entries stayed unchanged.")
    print("A different per-object permission written while hidden survived fixture cleanup.")
    print("An unrouted surround sink was restricted to match the original sink's client access.")


if __name__ == "__main__":
    main(*sys.argv[1:])
