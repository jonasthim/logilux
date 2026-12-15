#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <X11/extensions/XTest.h>
#include <X11/keysym.h>
#include <stdio.h>
#include <string.h>

static int activate_test_keyboard(Display *display) {
    Window old_focus;
    int revert;
    XGetInputFocus(display, &old_focus, &revert);
    KeyCode shift = XKeysymToKeycode(display, XK_Shift_L);
    if (!shift) {
        return 1;
    }
    XSetInputFocus(display, DefaultRootWindow(display), RevertToPointerRoot, CurrentTime);
    int pressed = XTestFakeKeyEvent(display, shift, True, CurrentTime);
    int released = XTestFakeKeyEvent(display, shift, False, CurrentTime);
    XSync(display, False);
    XSetInputFocus(display, old_focus, revert, CurrentTime);
    XSync(display, False);
    return pressed && released ? 0 : 1;
}

int main(int argc, char **argv) {
    Display *display = XOpenDisplay(":0");
    if (!display) {
        fputs("Cannot open guest Xorg display\n", stderr);
        return 1;
    }
    if (argc == 2 && strcmp(argv[1], "activate-xtest") == 0) {
        int result = activate_test_keyboard(display);
        XCloseDisplay(display);
        return result;
    }
    Window window = XCreateSimpleWindow(display, DefaultRootWindow(display), 0, 0, 160, 100, 0, 0, 0);
    XSelectInput(display, window, KeyPressMask | KeyReleaseMask | StructureNotifyMask);
    XMapWindow(display, window);
    XEvent event;
    do {
        XNextEvent(display, &event);
    } while (event.type != MapNotify || event.xmap.window != window);
    XSetInputFocus(display, window, RevertToPointerRoot, CurrentTime);
    Window focused;
    int revert;
    XGetInputFocus(display, &focused, &revert);
    if (focused != window) {
        return 2;
    }
    setvbuf(stdout, NULL, _IOLBF, 0);
    puts("READY");
    for (int count = 0; count < 16;) {
        XNextEvent(display, &event);
        if (event.type != KeyPress && event.type != KeyRelease) {
            continue;
        }
        if (event.xkey.send_event || event.xkey.window != window) {
            return 3;
        }
        char text[8];
        KeySym symbol = NoSymbol;
        XLookupString(&event.xkey, text, sizeof(text), &symbol, NULL);
        printf("%s %u %lx\n", event.type == KeyPress ? "press" : "release", event.xkey.keycode, symbol);
        count++;
    }
    XCloseDisplay(display);
    return 0;
}
