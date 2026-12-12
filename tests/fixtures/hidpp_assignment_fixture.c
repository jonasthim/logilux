/* An emulated button table for Logilux's disposable HID++ guest. */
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

static unsigned int activations;
static unsigned int active_readbacks;
static uint8_t diverted;
static uint8_t onboard_mode = 1;
static int macro_service;
static int corrupt_restore_ack;

static void answer(int fd, const uint8_t *request, size_t length) {
    if (length != 7 && length != 20) {
        fputs("Unexpected HID++ request length\n", stderr);
        exit(1);
    }
    uint8_t reply[20] = {0x10, request[1], request[2], request[3]};
    uint16_t reply_length = 7;
    uint8_t function = request[3] >> 4;
    if (macro_service && request[2] == 0x7e && request[4] <= 2) {
        if (request[4] == 2) {
            corrupt_restore_ack = 1;
            return;
        }
        uint8_t pressed[20] = {0x11, 0xff, 7, 0, 0, request[4] ? 0x56 : 0};
        if (diverted) {
            send_report(fd, pressed, sizeof(pressed));
        }
        return;
    }
    if (request[2] == 0 && function == 1) {
        reply[4] = 2;
        reply[6] = request[6];
    } else if (request[2] == 0 && function == 0) {
        if (request[4] == 0x1b && request[5] == 0x04) {
            reply[4] = 7;
            reply[6] = 2;
        } else if (request[4] == 0x81 && request[5] == 0x00) {
            reply[4] = 8;
        }
    } else if (request[2] == 8 && function == 1 && (request[4] == 1 || request[4] == 2)) {
        onboard_mode = request[4];
    } else if (request[2] == 8 && function == 2) {
        reply[4] = onboard_mode;
    } else if (request[2] == 7 && function == 0) {
        reply[4] = 2;
    } else if (request[2] == 7 && function == 1 && request[4] < 2) {
        reply[0] = 0x11;
        reply_length = 20;
        reply[5] = request[4] ? 0x56 : 0x53;
        reply[7] = request[4] ? 0x3e : 0x3c;
        reply[8] = macro_service && request[4] == 1 ? 0x21 : 0x31;
        reply[10] = 1;
        reply[11] = 1;
    } else if (request[2] == 7 && function == 2 && request[4] == 0 &&
               (request[5] == 0x53 || request[5] == 0x56)) {
        static const uint8_t events[][20] = {
            {0x11, 0xff, 7, 0, 0, 0x53},
            {0x11, 0xff, 7, 0, 0, 0x53, 0, 0x56},
            {0x11, 0xff, 7, 0, 0, 0x56},
            {0x11, 0xff, 7, 0},
        };
        if (macro_service) {
            /* Emit input only on the guest test's explicit button operation. */
        } else if (request[5] == 0x56) {
            /* The second control stays held until the guest removes the device. */
            send_report(fd, events[2], sizeof(events[2]));
        } else {
            for (size_t index = 0; index < sizeof(events) / sizeof(events[0]); index++) {
                send_report(fd, events[index], sizeof(events[index]));
            }
        }
        reply[0] = 0x11;
        reply_length = 20;
        reply[5] = request[5];
        reply[8] = request[5];
        if (request[5] == 0x56) {
            reply[6] = diverted;
            reply[8] = 0x53;
            reply[9] = 0x01;
            if (!macro_service && activations == 3 && diverted && active_readbacks++ > 0) {
                /* Simulate a competing client changing the native mapping. */
                reply[8] = 0x56;
            }
        }
    } else if (request[2] == 7 && function == 3 && length == 20 &&
               request[4] == 0 && request[5] == 0x56 &&
               (request[6] == 0x02 || request[6] == 0x03) &&
               request[7] == 0 && request[8] == 0) {
        diverted = request[6] & 1;
        active_readbacks = 0;
        if (!macro_service && diverted && ++activations == 2) {
            /* Accept the write and lose only its acknowledgement. */
            return;
        }
        reply[0] = 0x11;
        reply_length = 20;
        memcpy(reply + 4, request + 4, 5);
        if (!diverted && corrupt_restore_ack) {
            corrupt_restore_ack = 0;
            reply[6] ^= 0x01;
        }
    } else {
        fprintf(stderr, "Unexpected HID++ feature %u function %u\n", request[2], function);
        exit(1);
    }
    send_report(fd, reply, reply_length);
}

int main(int argc, char **argv) {
    macro_service = argc == 2 && strcmp(argv[1], "--macro-service") == 0;
    int fd = open("/dev/uhid", O_RDWR | O_CLOEXEC);
    if (fd < 0) {
        perror("open guest /dev/uhid");
        return 1;
    }
    struct uhid_event create = { .type = UHID_CREATE2 };
    memcpy(create.u.create2.name, "Logilux test G502 X", sizeof("Logilux test G502 X"));
    memcpy(create.u.create2.uniq, "logilux-hidraw-fixture", sizeof("logilux-hidraw-fixture"));
    create.u.create2.bus = BUS_VIRTUAL;
    create.u.create2.vendor = 0x046d;
    create.u.create2.product = 0xc099;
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
            perror("read UHID event");
            return 1;
        }
        if (event.type == UHID_OUTPUT) {
            answer(fd, event.u.output.data, event.u.output.size);
        }
    }
}
