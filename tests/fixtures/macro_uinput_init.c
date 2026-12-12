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

int main(void) {
    require(mount("proc", "/proc", "proc", 0, NULL) == 0, "mount proc");
    require(mount("sysfs", "/sys", "sysfs", 0, NULL) == 0, "mount sysfs");
    require(mount("devtmpfs", "/dev", "devtmpfs", 0, NULL) == 0, "mount devtmpfs");
    if (access("/dev/uinput", F_OK) != 0) {
        int module = open("/uinput.ko", O_RDONLY | O_CLOEXEC);
        require(module >= 0, "open uinput module");
        require(syscall(SYS_finit_module, module, "", 0) == 0, "load uinput module");
        close(module);
    }
    pid_t child = fork();
    require(child >= 0, "fork guest test");
    if (child == 0) {
        execl("/usr/bin/python3", "python3", "-u", "/macro-uinput.py", NULL);
        perror("exec guest test");
        _exit(101);
    }
    int status;
    while (waitpid(child, &status, 0) < 0) {
        require(errno == EINTR, "wait for guest test");
    }
    finish(WIFEXITED(status) ? WEXITSTATUS(status) : 102);
}
