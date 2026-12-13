"""Exercise initial map recovery and respect for an iconic window on X11."""

import io
import os
import runpy
import sys
import threading
from contextlib import suppress
from pathlib import Path

from Xlib import X, Xutil, display
from Xlib.error import ConnectionClosedError

from native_session import NativeSession


def check_startup(directory, output, *, iconic):
    os.environ.update(
        LOGILUX_UI_BACKEND="x11",
        LOGILUX_UI_DESKTOP="0",
        LOGILUX_UI_OUT=str(output),
    )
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
            wm_state = connection.intern_atom("WM_STATE")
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
                        if iconic:
                            event.window.change_property(
                                wm_state, wm_state, 32, [Xutil.IconicState, X.NONE]
                            )
                            connection.sync()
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
        try:
            runpy.run_path(str(directory / "native_ui.py"), run_name="__main__")
        except AssertionError as error:
            if not iconic or error.args[0][0] != "Window did not appear within 15 seconds":
                raise
        else:
            assert not iconic, "Logilux remapped its iconic window"
    finally:
        NativeSession.start = original_start
        sys.stdin = stdin
    assert not errors, errors
    assert len(dropped) == 1 and mapped == ([] if iconic else dropped), (dropped, mapped)


def main():
    directory = Path(__file__).resolve().parent
    root = Path(
        os.environ.get(
            "LOGILUX_UI_OUT", directory.parent / "target/x11-first-map-recovery"
        )
    )
    check_startup(directory, root / "unmapped", iconic=False)
    print("Logilux recovered its visible first frame after one ignored X11 map request.")
    check_startup(directory, root / "iconic", iconic=True)
    print("Logilux left its iconic X11 window unmapped.")


if __name__ == "__main__":
    main()
