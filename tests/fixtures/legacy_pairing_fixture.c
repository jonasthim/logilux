/* An emulated pairing receiver for Logilux's disposable HID++ guest. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <linux/input.h>
#include <linux/uhid.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static const uint8_t descriptor[] = {
    0x06, 0x00, 0xff, 0x09, 0x01, 0xa1, 0x01,
    0x85, 0x10, 0x75, 0x08, 0x95, 0x06, 0x09, 0x01, 0x81, 0x02,
    0x09, 0x01, 0x91, 0x02,
    0x85, 0x11, 0x75, 0x08, 0x95, 0x13, 0x09, 0x01, 0x81, 0x02,
    0x09, 0x01, 0x91, 0x02, 0xc0,
};

static void send_uhid(int fd, const struct uhid_event *event) {
    if (write(fd, event, sizeof(*event)) != (ssize_t)sizeof(*event)) {
        perror("write UHID event");
        exit(1);
    }
}

static void send_report(int fd, const uint8_t *report, uint16_t length) {
    struct uhid_event event = { .type = UHID_INPUT2 };
    event.u.input2.size = length;
    memcpy(event.u.input2.data, report, length);
    send_uhid(fd, &event);
}

static int pair_mode;

static void answer_pair(int fd, const uint8_t *request, size_t length) {
    static int paired;
    static int opened;
    static unsigned attempts;
    if (length != 7 || request[0] != 0x10 || request[1] != 0xff) exit(21);
    if (request[2] == 0x80 && request[3] == 0xb2) {
        if (request[4] == 1 && !request[5] && request[6] == 15 && !paired && !opened) {
            opened = 1;
            printf("PAIR_OPEN %u\n", ++attempts);
        } else if (request[4] == 2 && !request[5] && !request[6] && opened) {
            opened = 0;
            printf("PAIR_CLOSE %u\n", attempts);
        } else {
            fputs("Unexpected pairing window write\n", stderr);
            exit(22);
        }
        const uint8_t acknowledgement[] = {0x10, 0xff, 0x80, 0xb2, 0, 0, 0};
        send_report(fd, acknowledgement, sizeof(acknowledgement));
    } else if (request[2] == 0x81 && request[3] == 0x02 && !request[4] && !request[5] && !request[6]) {
        if (opened && attempts == 2) paired = 1;
        uint8_t reply[7] = {0x10, 0xff, 0x81, 0x02, 0, paired, 0};
        send_report(fd, reply, sizeof(reply));
    } else if (request[2] == 0x83 && request[3] == 0xb5 && !request[5] && !request[6]) {
        uint8_t selector = request[4];
        uint8_t reply[20] = {0x11, 0xff, 0x83, 0xb5, selector};
        if (paired && selector == 0x21) {
            reply[7] = 0x40; reply[8] = pair_mode == 1 ? 0x74 : 0x70; reply[11] = 2;
        } else if (paired && selector == 0x41) {
            reply[5] = 4; memcpy(reply + 6, pair_mode == 1 ? "G305" : "G703", 4);
        } else if (paired && selector == 0x31) {
            reply[5] = 1; reply[6] = 2; reply[7] = 3; reply[8] = 4;
        } else {
            if (selector < 0x20 || selector > 0x26) exit(23);
            reply[0] = 0x10; reply[2] = 0x8f; reply[3] = 0x83; reply[4] = 0xb5; reply[5] = 2;
            send_report(fd, reply, 7);
            return;
        }
        send_report(fd, reply, sizeof(reply));
    } else {
        fputs("Unexpected HID operation during selected pairing\n", stderr);
        exit(24);
    }
    fflush(stdout);
}

static void answer(int fd, const uint8_t *request, size_t length) {
    static unsigned serial_reads;
    static int paired = 1;
    /* A register-only receiver rejects HID++2 root ping before legacy inventory. */
    if (length == 7 && request[0] == 0x10 && request[1] == 0xff && request[2] == 0 && (request[3] >> 4) == 1) {
        uint8_t rejection[7] = {0x10, 0xff, 0x8f, 0, request[3], 1, 0};
        puts("HIDPP2_REJECT");
        fflush(stdout);
        send_report(fd, rejection, sizeof(rejection));
        return;
    }
    if (pair_mode) {
        answer_pair(fd, request, length);
        return;
    }
    if (length != 7 || request[0] != 0x10 || request[1] != 0xff || request[6]) exit(11);
    if (request[2] == 0x80 && request[3] == 0xb2) {
        if (request[4] != 3 || request[5] != 2 || !paired || serial_reads < 4) {
            fputs("Unexpected removal write\n", stderr);
            exit(12);
        }
        paired = 0;
        puts("REMOVE 02");
        const uint8_t acknowledgement[] = {0x10, 0xff, 0x80, 0xb2, 0, 0, 0};
        send_report(fd, acknowledgement, sizeof(acknowledgement));
    } else if (request[2] == 0x81 && request[3] == 0x02 && !request[4] && !request[5]) {
        uint8_t reply[7] = {0x10, 0xff, 0x81, 0x02, 0, 1 + paired, 0};
        send_report(fd, reply, sizeof(reply));
    } else if (request[2] == 0x83 && request[3] == 0xb5 && !request[5]) {
        uint8_t selector = request[4];
        uint8_t reply[20] = {0x11, 0xff, 0x83, 0xb5, selector};
        if (paired && selector == 0x21) {
            reply[7] = 0x40; reply[8] = 0xab; reply[11] = 2;
        } else if (paired && selector == 0x41) {
            reply[5] = 5; memcpy(reply + 6, "Mouse", 5);
        } else if (paired && selector == 0x31) {
            reply[5] = 1; reply[6] = 2; reply[7] = 3; reply[8] = ++serial_reads == 1 ? 4 : 5;
        } else if (selector == 0x26) {
            reply[7] = 0x40; reply[8] = 0x28; reply[11] = 1;
        } else if (selector == 0x46) {
            reply[5] = 8; memcpy(reply + 6, "Keyboard", 8);
        } else {
            if ((selector < 0x20 || selector > 0x26) && selector != 0x36) exit(13);
            reply[0] = 0x10; reply[2] = 0x8f; reply[3] = 0x83; reply[4] = 0xb5; reply[5] = 2;
            send_report(fd, reply, 7);
            return;
        }
        send_report(fd, reply, sizeof(reply));
    } else {
        fputs("Unexpected HID operation\n", stderr);
        exit(14);
    }
    fflush(stdout);
}

int main(int argc, char **argv) {
    if (argc == 2 && strcmp(argv[1], "pair") == 0) pair_mode = 1;
    else if (argc == 2 && strcmp(argv[1], "wrong") == 0) pair_mode = 2;
    else if (argc != 1) return 1;
    int fd = open("/dev/uhid", O_RDWR | O_CLOEXEC);
    if (fd < 0) {
        perror("open guest /dev/uhid");
        return 1;
    }
    struct uhid_event create = { .type = UHID_CREATE2 };
    memcpy(create.u.create2.name, "Logilux Pairing QA", sizeof("Logilux Pairing QA"));
    memcpy(create.u.create2.uniq, "logilux-pairing-qa", sizeof("logilux-pairing-qa"));
    create.u.create2.bus = BUS_USB;
    create.u.create2.vendor = 0x046d;
    create.u.create2.product = pair_mode ? 0xc53f : 0xc539;
    create.u.create2.rd_size = sizeof(descriptor);
    memcpy(create.u.create2.rd_data, descriptor, sizeof(descriptor));
    send_uhid(fd, &create);
    for (;;) {
        struct uhid_event event = {0};
        ssize_t size = read(fd, &event, sizeof(event));
        if (size < 0 && errno == EINTR) {
            continue;
        }
        if (size <= 0) {
            return 1;
        }
        if (event.type == UHID_OUTPUT) {
            answer(fd, event.u.output.data, event.u.output.size);
        }
    }
}
