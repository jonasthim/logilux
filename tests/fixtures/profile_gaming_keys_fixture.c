/* Emulated gaming-key and mouse-button interfaces in the disposable UHID guest. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <linux/input.h>
#include <linux/uhid.h>
#include <poll.h>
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
static unsigned enabled;
static unsigned enables;
static unsigned disables;
static unsigned m_led;
static unsigned m_led_writes;
static unsigned m_led_last_id;
static unsigned m_led_previous_id;
static uint8_t stale_mled[7];
static int stale_mled_pending;
static int lose_enable;
static int lose_mled;
static int receiver;
static int replacement;
static int mouse;

static void send_uhid(int fd, const struct uhid_event *event) {
    if (write(fd, event, sizeof(*event)) != (ssize_t)sizeof(*event)) {
        perror("write guest UHID event");
        exit(1);
    }
}

static void send_report(int fd, const uint8_t *report, uint16_t length) {
    struct uhid_event event = { .type = UHID_INPUT2 };
    event.u.input2.size = length;
    memcpy(event.u.input2.data, report, length);
    send_uhid(fd, &event);
}

static void answer(int fd, const uint8_t *request, size_t length) {
    if (length < 7) return;
    const uint8_t endpoint = request[1];
    if (endpoint != (receiver ? 1 : 0xff)) {
        return;
    }
    uint8_t reply[20] = {0x10, endpoint, request[2], request[3]};
    uint16_t reply_length = 7;
    const uint8_t function = request[3] >> 4;
    if (request[2] == 0 && function == 1) {
        reply[4] = 2;
        reply[6] = request[6];
    } else if (request[2] == 0 && function == 0) {
        const uint16_t feature = ((uint16_t)request[4] << 8) | request[5];
        if (!mouse && feature == 0x8010) reply[4] = 12;
        if (!mouse && feature == 0x8020) reply[4] = 15;
        if (mouse && feature == 0x8110) reply[4] = 13;
        if (receiver && feature == 3) reply[4] = 3;
        if (receiver && feature == 5) reply[4] = 5;
    } else if (receiver && request[2] == 3 && function == 0) {
        reply[0] = 0x11;
        reply_length = 20;
        reply[8] = replacement ? 2 : 1;
        reply[12] = 1;
        reply[14] = 2;
        reply[16] = 3;
    } else if (receiver && request[2] == 5 && function == 2) {
        reply[4] = mouse ? 3 : 0;
    } else if (mouse && request[2] == 13 && function == 0) {
        reply[4] = 11;
    } else if (mouse && request[2] == 13 && (function == 1 || function == 2)) {
        enabled = function == 1;
        if (enabled) {
            enables++;
            if (lose_enable) {
                lose_enable = 0;
                return;
            }
        } else {
            disables++;
        }
    } else if (!mouse && request[2] == 12 && function == 2 && request[4] <= 1) {
        enabled = request[4];
        if (enabled) {
            enables++;
            if (lose_enable) {
                lose_enable = 0;
                return; /* The setter took effect before its reply was lost. */
            }
        } else {
            disables++;
        }
    } else if (!mouse && request[2] == 15 && function == 0) {
        reply[4] = 3;
    } else if (!mouse && request[2] == 15 && function == 1 &&
               (request[4] == 1 || request[4] == 2 || request[4] == 4)) {
        m_led = request[4];
        m_led_writes++;
        m_led_previous_id = m_led_last_id;
        m_led_last_id = request[3] & 15;
        if (lose_mled) {
            lose_mled = 0;
            memcpy(stale_mled, reply, sizeof(stale_mled));
            stale_mled_pending = 1;
            return;
        }
        if (stale_mled_pending) {
            stale_mled_pending = 0;
            send_report(fd, stale_mled, sizeof(stale_mled));
        }
    } else {
        fprintf(stderr, "Unexpected HID++ feature %u function %u\n", request[2], function);
        exit(1);
    }
    send_report(fd, reply, reply_length);
}

static int command(int fd) {
    char line[80];
    if (fgets(line, sizeof(line), stdin) == NULL) return 0;
    if (strcmp(line, "state\n") == 0) {
        printf("%u %u %u\n", enabled, enables, disables);
    } else if (strcmp(line, "mled\n") == 0) {
        printf("%u %u\n", m_led, m_led_writes);
    } else if (strcmp(line, "mled ids\n") == 0) {
        printf("%u %u\n", m_led_previous_id, m_led_last_id);
    } else if (strcmp(line, "lose mled\n") == 0) {
        lose_mled = 1;
        puts("ok");
    } else if (strcmp(line, "lose enable\n") == 0) {
        lose_enable = 1;
        puts("ok");
    } else if (receiver && strcmp(line, "replace\n") == 0) {
        replacement = 1;
        enabled = 1; /* Replacement was already routed by another owner. */
        puts("ok");
    } else if (receiver && strcmp(line, "original\n") == 0) {
        replacement = 0;
        enabled = 1;
        puts("ok");
    } else {
        char key;
        unsigned int mask;
        if (sscanf(line, "%c %x", &key, &mask) != 2 || (mouse ? key != 'b' : (key != 'g' && key != 'm'))) {
            fputs("Invalid test command\n", stderr);
            exit(1);
        }
        if (enabled) {
            uint8_t report[20] = {0x11, receiver ? 1 : 0xff, mouse ? 13 : (key == 'g' ? 12 : 15), 0};
            if (mouse) {
                report[4] = (uint8_t)(mask >> 8);
                report[5] = (uint8_t)mask;
            } else {
                for (size_t byte = 0; byte < 4; byte++) report[4 + byte] = (uint8_t)(mask >> (byte * 8));
            }
            send_report(fd, report, sizeof(report));
        }
        puts("ok");
    }
    fflush(stdout);
    return 1;
}

int main(int argc, char **argv) {
    receiver = argc == 2 && (strcmp(argv[1], "--receiver") == 0 || strcmp(argv[1], "--mouse-receiver") == 0);
    mouse = argc == 2 && (strcmp(argv[1], "--mouse") == 0 || strcmp(argv[1], "--mouse-receiver") == 0);
    int fd = open("/dev/uhid", O_RDWR | O_CLOEXEC);
    if (fd < 0) {
        perror("open guest /dev/uhid");
        return 1;
    }
    struct uhid_event create = { .type = UHID_CREATE2 };
    snprintf((char *)create.u.create2.name, sizeof(create.u.create2.name), "Logilux test %s", mouse ? "G502 HERO" : "G915");
    snprintf((char *)create.u.create2.uniq, sizeof(create.u.create2.uniq), "logilux-%s-fixture", mouse ? "mouse-button" : "gaming-key");
    create.u.create2.bus = BUS_VIRTUAL;
    create.u.create2.vendor = 0x046d;
    create.u.create2.product = receiver ? 0xc539 : (mouse ? 0xc08b : 0xc33e);
    create.u.create2.rd_size = sizeof(descriptor);
    memcpy(create.u.create2.rd_data, descriptor, sizeof(descriptor));
    send_uhid(fd, &create);
    struct pollfd watched[] = {{fd, POLLIN, 0}, {STDIN_FILENO, POLLIN, 0}};
    for (;;) {
        if (poll(watched, 2, -1) < 0) {
            if (errno == EINTR) continue;
            perror("poll guest fixture");
            return 1;
        }
        if (watched[0].revents & POLLIN) {
            struct uhid_event event = {0};
            ssize_t size = read(fd, &event, sizeof(event));
            if (size <= 0) return 1;
            if (event.type == UHID_OUTPUT) answer(fd, event.u.output.data, event.u.output.size);
        }
        if (watched[1].revents & (POLLIN | POLLHUP)) {
            if (!command(fd)) return 0;
        }
    }
}
