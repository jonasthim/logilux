"""Move a private test stream between the service preflight and its curve write."""

import json
import os
from pathlib import Path
import subprocess
import sys
import time


def move_stream(stream, sink):
    deadline = time.monotonic() + 2
    while time.monotonic() < deadline:
        subprocess.run(["pactl", "move-sink-input", str(stream), str(sink)], check=True)
        retry_at = min(deadline, time.monotonic() + 0.2)
        while time.monotonic() < retry_at:
            inputs = json.loads(subprocess.check_output(["pactl", "-f", "json", "list", "sink-inputs"]))
            if any(row["index"] == stream and row["sink"] == sink for row in inputs):
                return
            time.sleep(0.015)
    raise RuntimeError("The fixture could not move its original playback stream")


def main():
    assert os.environ.get("LOGILUX_PRIVATE_AUDIO") == "1"
    marker = Path(__file__).with_name("move-before-update")
    with subprocess.Popen(sys.argv[1:], stdin=subprocess.PIPE, stdout=subprocess.PIPE) as helper:
        sys.stdout.buffer.write(helper.stdout.readline())
        sys.stdout.buffer.flush()
        while frame := sys.stdin.buffer.read(40):
            assert len(frame) == 40
            if marker.exists():
                stream, sink = json.loads(marker.read_text())
                move_stream(stream, sink)
                marker.unlink()
            helper.stdin.write(frame)
            helper.stdin.flush()
            reply = helper.stdout.readline()
            if not reply:
                break
            sys.stdout.buffer.write(reply)
            sys.stdout.buffer.flush()
        helper.stdin.close()
        return helper.wait()


if __name__ == "__main__":
    sys.exit(main())
