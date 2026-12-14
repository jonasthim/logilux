#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <stdio.h>

int main(void) {
    Display *display = XOpenDisplay(":0");
    if (!display) {
        fputs("Cannot open guest Xorg display\n", stderr);
        return 1;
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
