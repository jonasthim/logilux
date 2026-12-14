/* An emulated button table for Logilux's disposable HID++ guest. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <linux/input.h>
#include <linux/uhid.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/syscall.h>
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
static uint8_t alternate_diversion;
static uint8_t back_target = 0x53;
static uint8_t back_analytics;
static uint8_t held_buttons[2];
static uint8_t onboard_mode = 1;
static int shutdown_pidfd = -1;
static int macro_service;
static int receiver_service;
static int corrupt_restore_ack;
static unsigned int refused_restore_writes;
static int receiver_slot_replaced;
static int slow_profile_reads;
static int sibling_available_for_arming;
/* Keep the sibling and replacement in distinguishable, already diverted states. */
static uint8_t receiver_diversion[3] = {0, 0, 1};
static uint8_t replacement_diversion = 1;
static uint8_t receiver_back_targets[3] = {0, 0x53, 0x53};
/* The replacement reports the same target as an active profile would write. */
static uint8_t replacement_back_target = 0x56;

static uint8_t *back_target_for(uint8_t endpoint) {
    if (!receiver_service || endpoint == 0xff) {
        return &back_target;
    }
    if (endpoint == 1 && receiver_slot_replaced) {
        return &replacement_back_target;
    }
    return &receiver_back_targets[endpoint];
}


static uint8_t *diversion_for(uint8_t endpoint) {
    if (!receiver_service || endpoint == 0xff) {
        return &diverted;
    }
    if (endpoint == 1 && receiver_slot_replaced) {
        return &replacement_diversion;
    }
    return &receiver_diversion[endpoint];
}

static void report_direct_buttons(int fd) {
    uint8_t report[20] = {0x11, 0xff, 7};
    size_t index = 5;
    if (held_buttons[0] && alternate_diversion) {
        report[index] = 0x53;
        index += 2;
    }
    if (held_buttons[1] && diverted) {
        report[index] = 0x56;
    }
    send_report(fd, report, sizeof(report));
}

static void fixture_action(int fd, uint8_t action, uint8_t endpoint) {
    if (action == 2) {
        corrupt_restore_ack = 1;
    } else if (action == 5 || action == 7) {
        refused_restore_writes = action == 5 ? 2 : 1;
    } else if (receiver_service && (action == 3 || action == 4)) {
        receiver_slot_replaced = action == 3;
    } else if (receiver_service && (action == 10 || action == 11)) {
        slow_profile_reads = action == 10;
    } else if (receiver_service && action == 6) {
        receiver_diversion[2] = 0;
        sibling_available_for_arming = 1;
    } else if (!receiver_service && (action == 8 || action == 9)) {
        held_buttons[0] = action - 8;
        if (alternate_diversion) {
            report_direct_buttons(fd);
        }
    } else if (!receiver_service && action <= 1) {
        held_buttons[1] = action;
        if (diverted) {
            report_direct_buttons(fd);
        }
    } else if (action <= 1) {
        if (endpoint != 1 && endpoint != 2) {
            exit(1);
        }
        uint8_t pressed[20] = {0x11, endpoint, 7, 0, 0, action ? 0x56 : 0};
        if (*diversion_for(endpoint)) {
            send_report(fd, pressed, sizeof(pressed));
        }
    }
}

static void answer(int fd, const uint8_t *request, size_t length) {
    if (length != 7 && length != 20) {
        fputs("Unexpected HID++ request length\n", stderr);
        exit(1);
    }
    uint8_t endpoint = request[1];
    if (!macro_service && request[2] == 0x7d) {
        back_analytics = request[4];
        return;
    }
    if (macro_service && request[2] == 0x7e) {
        fixture_action(fd, request[4], request[5]);
        return;
    }
    if (receiver_service && endpoint != 0xff && endpoint != 1 && endpoint != 2) {
        /* No device is paired in this slot. */
        return;
    }
    uint8_t *button_diverted = diversion_for(endpoint);
    uint8_t reply[20] = {0x10, endpoint, request[2], request[3]};
    uint16_t reply_length = 7;
    uint8_t function = request[3] >> 4;
    if (request[2] == 0 && function == 1) {
        reply[4] = 2;
        reply[6] = request[6];
    } else if (request[2] == 0 && function == 0) {
        if (request[4] == 0x1b && request[5] == 0x04) {
            reply[4] = 7;
            reply[6] = 2;
        } else if (request[4] == 0x81 && request[5] == 0x00) {
            reply[4] = 8;
        } else if (receiver_service && request[4] == 0) {
            if (request[5] == 3 || request[5] == 5) {
                reply[4] = request[5];
            }
        }
    } else if (receiver_service && request[2] == 3 && function == 0) {
        reply[0] = 0x11;
        reply_length = 20;
        reply[5] = endpoint == 1 && receiver_slot_replaced ? 0x81 : endpoint;
    } else if (receiver_service && request[2] == 5 && (function == 0 || function == 2)) {
        if (function == 2) {
            reply[4] = endpoint == 0xff ? 7 : 3;
        }
    } else if (request[2] == 8 && function == 1 && (request[4] == 1 || request[4] == 2)) {
        onboard_mode = request[4];
        if (shutdown_pidfd >= 0 && onboard_mode == 2) {
            /* Stop the exact guest daemon while its setter is unanswered. */
            if (syscall(SYS_pidfd_send_signal, shutdown_pidfd, SIGTERM, NULL, 0) < 0) {
                perror("signal guest lighting daemon");
                exit(1);
            }
            close(shutdown_pidfd);
            shutdown_pidfd = -1;
            uint8_t notice[20] = {0x11, endpoint, 0x7c, 0, onboard_mode};
            send_report(fd, notice, sizeof(notice));
            return;
        }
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
        if (request[5] == 0x53) {
            reply[8] = *back_target_for(endpoint);
            if (!receiver_service) {
                reply[6] = alternate_diversion;
                reply[9] = back_analytics;
            }
        } else if (request[5] == 0x56) {
            reply[6] = *button_diverted;
            reply[8] = 0x53;
            reply[9] = 0x01;
            if (!macro_service && activations == 3 && diverted && active_readbacks++ > 0) {
                /* Simulate a competing client changing the native mapping. */
                reply[8] = 0x56;
            }
        }
    } else if (request[2] == 7 && function == 3 && length == 20 &&
               request[4] == 0 && request[5] == 0x53 && request[6] == 0 &&
               request[7] == 0 && (request[8] == 0x53 || request[8] == 0x56)) {
        if (receiver_service && (endpoint == 0xff || (endpoint == 1 && receiver_slot_replaced))) {
            fputs("Unexpected mapping write to the receiver or a replacement unit\n", stderr);
            exit(1);
        }
        *back_target_for(endpoint) = request[8];
        reply[0] = 0x11;
        reply_length = 20;
        memcpy(reply + 4, request + 4, 5);
    } else if (request[2] == 7 && function == 3 && length == 20 &&
               request[4] == 0 && (request[5] == 0x56 ||
                   (request[5] == 0x53 && macro_service && !receiver_service)) &&
               (request[6] == 0x02 || request[6] == 0x03) &&
               request[7] == 0 && request[8] == 0) {
        if (receiver_service &&
            !((endpoint == 1 && !receiver_slot_replaced) ||
              (endpoint == 2 && sibling_available_for_arming))) {
            fputs("Unexpected write to a sibling or replacement receiver slot\n", stderr);
            exit(1);
        }
        if (request[6] == 0x02 && refused_restore_writes > 0) {
            --refused_restore_writes;
            reply[0] = 0x11;
            memcpy(reply + 4, request + 4, 5);
            reply[6] ^= 0x01;
            send_report(fd, reply, sizeof(reply));
            return;
        }
        if (request[5] == 0x53) {
            button_diverted = &alternate_diversion;
        }
        *button_diverted = request[6] & 1;
        active_readbacks = 0;
        if (!macro_service && *button_diverted && ++activations == 2) {
            /* Accept the write and lose only its acknowledgement. */
            return;
        }
        reply[0] = 0x11;
        reply_length = 20;
        memcpy(reply + 4, request + 4, 5);
        if (!*button_diverted && corrupt_restore_ack) {
            corrupt_restore_ack = 0;
            reply[6] ^= 0x01;
        }
    } else {
        fprintf(stderr, "Unexpected HID++ feature %u function %u\n", request[2], function);
        exit(1);
    }
    const uint8_t software_id = request[3] & 0x0f;
    if (slow_profile_reads && endpoint != 0xff && software_id >= 2 && software_id <= 5) {
        usleep(40000);
    }
    send_report(fd, reply, reply_length);
}

int main(int argc, char **argv) {
    receiver_service = argc == 2 && strcmp(argv[1], "--macro-receiver") == 0;
    macro_service = receiver_service || (argc >= 2 && strcmp(argv[1], "--macro-service") == 0);
    const char *serial = argc == 3 && macro_service ? argv[2] : "logilux-hidraw-fixture";
    if (argc == 3 && strcmp(argv[1], "--shutdown-on-mode-write") == 0) {
        char *end;
        long fd_value = strtol(argv[2], &end, 10);
        if (end == argv[2] || *end != '\0' || fd_value < 3 || fd_value > INT_MAX ||
            fcntl((int)fd_value, F_GETFD) < 0) {
            fputs("Expected an inherited guest daemon descriptor\n", stderr);
            return 1;
        }
        shutdown_pidfd = (int)fd_value;
    }
    int fd = open("/dev/uhid", O_RDWR | O_CLOEXEC);
    if (fd < 0) {
        perror("open guest /dev/uhid");
        return 1;
    }
    struct uhid_event create = { .type = UHID_CREATE2 };
    memcpy(create.u.create2.name, "Logilux test G502 X", sizeof("Logilux test G502 X"));
    snprintf((char *)create.u.create2.uniq, sizeof(create.u.create2.uniq), "%s", serial);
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
