/* Owned fixture: echo the connection argument in a terminal preview packet.
 * It waits for Hello and never touches a camera. */
#include <stdio.h>
#include <string.h>

int main(int argc, char **argv) {
    if ((argc != 4 && argc != 5) || strcmp(argv[1], "camera-preview-helper")) return 2;
    unsigned char header[44];
    if (fread(header, 1, sizeof(header), stdin) != sizeof(header)) return 3;
    if (memcmp(header, "LPVX", 4) || header[4] != 1 || header[6] != 1) return 4;
    const char *connection = argc == 5 ? argv[4] : "missing reserved connection";
    size_t length = strlen(connection);
    if (length == 0 || length > 128) return 5;
    header[6] = 5; /* Error */
    header[40] = (unsigned char)length;
    if (fwrite(header, 1, sizeof(header), stdout) != sizeof(header)) return 6;
    if (fwrite(connection, 1, length, stdout) != length) return 7;
    return fflush(stdout) == 0 ? 0 : 8;
}
