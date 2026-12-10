/* Owned proof helper: stop after Hello, before any helper-side parent guard.
 * No camera, device interface or user state is accessed. */
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

int main(int argc, char **argv) {
    if (argc != 4 || strcmp(argv[1], "camera-preview-helper")) return 2;
    unsigned char hello[44];
    size_t read_bytes = 0;
    while (read_bytes < sizeof(hello)) {
        ssize_t count = read(STDIN_FILENO, hello + read_bytes, sizeof(hello) - read_bytes);
        if (count <= 0) return 3;
        read_bytes += (size_t)count;
    }
    if (memcmp(hello, "LPVX", 4) || hello[4] != 1 || hello[6] != 1) return 4;
    /* A stopped orphaned process group can receive HUP/CONT independently of
     * the pre-exec parent-death guard. Ignore HUP so only SIGKILL can satisfy
     * the ownership proof; this fixture never installs its own parent guard. */
    if (signal(SIGHUP, SIG_IGN) == SIG_ERR) return 9;
    char temporary[1024], path[1024];
    int a = snprintf(temporary, sizeof(temporary), "%s/startup-helper.pid.new", argv[2]);
    int b = snprintf(path, sizeof(path), "%s/startup-helper.pid", argv[2]);
    if (a < 0 || b < 0 || (size_t)a >= sizeof(temporary) || (size_t)b >= sizeof(path)) return 5;
    FILE *file = fopen(temporary, "w");
    if (!file) return 6;
    if (fprintf(file, "%ld\n", (long)getpid()) < 0 || fclose(file) || rename(temporary, path)) return 7;
    if (raise(SIGSTOP)) return 8;
    for (;;) pause();
}
