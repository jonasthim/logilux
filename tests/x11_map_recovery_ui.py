"""Use a private X11 window manager that ignores the first Logilux map request."""

import io
import os
import runpy
import sys
import threading
from contextlib import suppress
from pathlib import Path

from Xlib import X, display
from Xlib.error import ConnectionClosedError

from native_session import NativeSession


def main():
    directory = Path(__file__).resolve().parent
    os.environ.setdefault(
        "LOGILUX_UI_OUT", str(directory.parent / "target/x11-first-map-recovery")
    )
    os.environ.update(LOGILUX_UI_BACKEND="x11", LOGILUX_UI_DESKTOP="0")
    original_start = NativeSession.start
    dropped = []
    mapped = []
    errors = []
    started = threading.Event()
    configure_fields = (
        ("x", X.CWX),
        ("y", X.CWY),
        ("width", X.CWWidth),
        ("height", X.CWHeight),
        ("border_width", X.CWBorderWidth),
        ("stack_mode", X.CWStackMode),
    )

    def manage(display_name):
        connection = None
        try:
            connection = display.Display(display_name)
            connection.screen().root.change_attributes(
                event_mask=X.SubstructureRedirectMask
            )
            connection.sync()
            started.set()
            while True:
                event = connection.next_event()
                if event.type == X.MapRequest:
                    if event.window.get_wm_name() == "Logilux" and not dropped:
                        dropped.append(event.window.id)
                        continue
                    event.window.map()
                    connection.sync()
                    if event.window.id in dropped:
                        mapped.append(event.window.id)
                elif event.type == X.ConfigureRequest:
                    changes = {
                        field: getattr(event, field)
                        for field, mask in configure_fields
                        if event.value_mask & mask
                    }
                    if changes:
                        event.window.configure(**changes)
        except ConnectionClosedError:
            pass
        except Exception as error:
            errors.append(error)
        finally:
            started.set()
            if connection is not None:
                with suppress(ConnectionClosedError):
                    connection.close()

    def start_with_delayed_map(session):
        original_start(session)
        worker = threading.Thread(target=manage, args=(session.display,), daemon=True)
        worker.start()
        assert started.wait(3) and not errors, errors

    stdin = sys.stdin
    try:
        # Run the existing isolated desktop fixture through its first visible frame.
        NativeSession.start = start_with_delayed_map
        sys.stdin = io.StringIO("")
        runpy.run_path(str(directory / "native_ui.py"), run_name="__main__")
    finally:
        NativeSession.start = original_start
        sys.stdin = stdin
    assert not errors, errors
    assert len(dropped) == 1 and mapped == dropped, (dropped, mapped)
    print("Logilux recovered its visible first frame after one ignored X11 map request.")


if __name__ == "__main__":
    main()
