/* A generated producer that keeps sending frames even when test sysfs changes. */
#include <poll.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

int main(int argc, char **argv) {
    if (argc != 5 || strcmp(argv[1], "camera-preview-helper")) return 2;
    unsigned char header[44];
    if (fread(header, 1, sizeof(header), stdin) != sizeof(header)) return 3;
    if (memcmp(header, "LPVX", 4) || header[4] != 1 || header[6] != 1) return 4;

    header[6] = 2;  /* Frame, with one RGB pixel. */
    header[32] = 1;
    header[36] = 1;
    header[40] = 3;
    const unsigned char rgb[] = {17, 91, 150};
    struct pollfd control = { .fd = 0, .events = POLLIN };
    for (uint64_t sequence = 1; ; ++sequence) {
        for (size_t byte = 0; byte < sizeof(sequence); ++byte)
            header[24 + byte] = (unsigned char)(sequence >> (8 * byte));
        if (fwrite(header, 1, sizeof(header), stdout) != sizeof(header)
            || fwrite(rgb, 1, sizeof(rgb), stdout) != sizeof(rgb)
            || fflush(stdout) != 0) return 5;
        if (poll(&control, 1, 25) != 0) return 0;
    }
}
