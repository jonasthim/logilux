#include <X11/Xatom.h>
#include <X11/Xlib.h>
#include <stdio.h>

int main(void) {
    Display *display = XOpenDisplay(NULL);
    if (!display) {
        return 2;
    }
    Window root = DefaultRootWindow(display);
    Window window = XCreateSimpleWindow(display, root, 5, 5, 100, 100, 0, 0, 0);
    Atom active = XInternAtom(display, "_NET_ACTIVE_WINDOW", False);
    Atom supported = XInternAtom(display, "_NET_SUPPORTED", False);
    XChangeProperty(display, root, supported, XA_ATOM, 32, PropModeReplace,
                    (unsigned char *)&active, 1);
    XMapWindow(display, window);
    XChangeProperty(display, root, active, XA_WINDOW, 32, PropModeReplace,
                    (unsigned char *)&window, 1);
    XSync(display, False);
    puts("READY");
    fflush(stdout);
    (void)getchar();
    XCloseDisplay(display);
    return 0;
}
