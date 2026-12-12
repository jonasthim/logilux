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

static void load_module(const char *path, int optional) {
    int module = open(path, O_RDONLY | O_CLOEXEC);
    if (module < 0 && optional && errno == ENOENT) {
        return;
    }
    require(module >= 0, path);
    require(syscall(SYS_finit_module, module, "", 0) == 0, path);
    close(module);
}

int main(void) {
    require(mount("proc", "/proc", "proc", 0, NULL) == 0, "mount proc");
    require(mount("sysfs", "/sys", "sysfs", 0, NULL) == 0, "mount sysfs");
    require(mount("devtmpfs", "/dev", "devtmpfs", 0, NULL) == 0, "mount devtmpfs");
    const char *test = "/macro_uinput_guest.py";
    if (access("/hidpp_assignment_guest.py", F_OK) == 0) {
        load_module("/hid.ko", 1);
        load_module("/hid_generic.ko", 1);
        load_module("/uhid.ko", 1);
        require(access("/dev/uhid", F_OK) == 0, "Find the guest UHID node");
        test = "/hidpp_assignment_guest.py";
    } else {
        load_module("/vkms.ko", 1);
        load_module("/evdev.ko", 1);
        if (access("/dev/uinput", F_OK) != 0) {
            load_module("/uinput.ko", 0);
        }
        if (access("/macro_uinput_wayland.py", F_OK) == 0) {
            test = "/macro_uinput_wayland.py";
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
