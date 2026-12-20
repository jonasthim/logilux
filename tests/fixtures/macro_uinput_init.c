/* Bootstrap only the disposable kernel used by macro_uinput_acceptance.py. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <sys/mount.h>
#include <sys/reboot.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <unistd.h>

#include "guest_modules.h"

static void finish(int code) {
    printf("LOGILUX_GUEST_EXIT=%d\n", code);
    fflush(stdout);
    reboot(RB_POWER_OFF);
    _exit(code ? code : 1);
}

static void require(int success, const char *what) {
    if (!success) {
        perror(what);
        finish(100);
    }
}

static void load_modules(void) {
    for (const char *const *entry = guest_modules; *entry; entry++) {
        const char *path = *entry;
        int module = open(path, O_RDONLY | O_CLOEXEC);
        require(module >= 0, path);
        require(syscall(SYS_finit_module, module, "", 0) == 0, path);
        close(module);
    }
}

int main(void) {
    require(mount("proc", "/proc", "proc", 0, NULL) == 0, "mount proc");
    require(mount("sysfs", "/sys", "sysfs", 0, NULL) == 0, "mount sysfs");
    require(mount("devtmpfs", "/dev", "devtmpfs", 0, NULL) == 0, "mount devtmpfs");
    load_modules();
    const char *test = NULL;
    if (access("/onboard_shift_write_guest.py", F_OK) == 0) {
        test = "/onboard_shift_write_guest.py";
    } else if (access("/hidpp_portal_guest.py", F_OK) == 0) {
        test = "/hidpp_portal_guest.py";
    } else if (access("/profile_mouse_buttons_guest.py", F_OK) == 0) {
        test = "/profile_mouse_buttons_guest.py";
        require(access("/dev/uinput", F_OK) == 0, "missing guest /dev/uinput");
    } else if (access("/profile_gaming_keys_guest.py", F_OK) == 0) {
        test = "/profile_gaming_keys_guest.py";
        require(access("/dev/uinput", F_OK) == 0, "missing guest /dev/uinput");
    } else if (access("/hidpp_assignment_guest.py", F_OK) == 0) {
        test = "/hidpp_assignment_guest.py";
    }
    if (test) {
        require(access("/dev/uhid", F_OK) == 0, "missing guest /dev/uhid");
    } else {
        test = "/macro_uinput_guest.py";
        require(access("/dev/uinput", F_OK) == 0, "missing guest /dev/uinput");
        if (access("/macro_uinput_wayland.py", F_OK) == 0) {
            test = "/macro_uinput_wayland.py";
        } else if (access("/profile_lua_input_guest.py", F_OK) == 0) {
            test = "/profile_lua_input_guest.py";
        }
    }
    pid_t child = fork();
    require(child >= 0, "fork guest test");
    if (child == 0) {
        execl("/usr/bin/python3", "python3", "-u", test, NULL);
        perror("exec guest test");
        _exit(101);
    }
    int status;
    while (waitpid(child, &status, 0) < 0) {
        require(errno == EINTR, "wait for guest test");
    }
    finish(WIFEXITED(status) ? WEXITSTATUS(status) : 102);
}
