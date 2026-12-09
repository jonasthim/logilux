/* Inert authentication fixture. Copy/setuid ONLY inside a disposable container.
 * It refuses execution outside a container and is never part of installed files.
 */
#include <unistd.h>
int main(int argc, char **argv) {
    if (access("/.dockerenv", F_OK) && access("/run/.containerenv", F_OK)) return 125;
    if (argc < 2 || geteuid() != 0 || setgid(0) || setuid(0)) return 125;
    execv(argv[1], &argv[1]);
    return 127;
}
