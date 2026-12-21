/* Modern pairing receiver for Logilux's disposable HID++ guest. */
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

static int overlap_receiver;

static void answer(int fd, const uint8_t *request, size_t length) {
    if (length != 7 && length != 20) exit(1);
    static unsigned arrival_count = 0;
    static int removed = 0;
    static uint8_t prior_remove_header = 0;
    static unsigned removal_attempts = 0;
    static int initial_identity_complete = 0;
    static int feature_rejected = 0;
    static unsigned extended_identity_reads = 0;
    uint8_t endpoint = request[1];
    uint8_t function = request[3] >> 4;
    uint8_t reply[20] = {0x11, endpoint, request[2], request[3]};
    /* Slot 4 answers the initial probe, then the receiver reports its removal.
       Repeat on the normal device poll to exercise retiring the Gear endpoint. */
    const int departing = endpoint == 4 && arrival_count < 2;
    if (endpoint != 0xff && (endpoint != 2 || removed) && endpoint != 5 &&
        (endpoint != 7 || overlap_receiver) && !departing) {
        reply[2] = 0xff;
        reply[3] = request[2];
        reply[4] = request[3];
        reply[5] = 2;
    } else if (request[2] == 0 && function == 1) {
        reply[4] = 2;
        reply[6] = request[6];
    } else if (request[2] == 0 && function == 0) {
        if (request[4] == 0 && request[5] == 5) reply[4] = 1;
        if (endpoint == 7 && request[4] == 0 && request[5] == 3) reply[4] = 2;
        if (endpoint == 0xff && request[4] == 0x18 && request[5] == 0x94) {
            if (overlap_receiver && initial_identity_complete && !feature_rejected) {
                feature_rejected = 1;
                reply[2] = 0xff;
                reply[3] = request[2];
                reply[4] = request[3];
                reply[5] = 2;
                puts("FEATURE_REJECT");
                fflush(stdout);
            } else {
                reply[4] = 9;
                reply[6] = 2;
            }
        }
        if (endpoint == 0xff && request[4] == 0x18 && request[5] == 0x95) {
            reply[4] = 10;
            reply[6] = 1;
        }
    } else if (endpoint == 7 && request[2] == 2 && function == 0) {
        const uint8_t identity[] = {0, 1, 2, 3, 7, 0, 0, 4, 5, 6, 7, 8, 9};
        memcpy(reply + 4, identity, sizeof(identity));
        if (++extended_identity_reads >= 7) {
            reply[8] = 8;
            puts("IDENTITY_CHANGED 7");
            fflush(stdout);
        }
    } else if (request[2] == 1 && function == 0) {
        reply[4] = endpoint == 7 ? sizeof("Extended Keys") - 1 : 0;
    } else if (endpoint == 7 && request[2] == 1 && function == 1 && request[4] == 0) {
        memcpy(reply + 4, "Extended Keys", sizeof("Extended Keys") - 1);
    } else if (request[2] == 1 && function == 2) {
        reply[4] = endpoint == 0xff ? 7 : endpoint == 2 ? 3 : 0;
        printf("TYPE_READ %u\n", endpoint);
        fflush(stdout);
    } else if (endpoint == 0xff && request[2] == 9 && function <= 1) {
        if (function == 0) reply[4] = 0xa0;
        else {
            const uint8_t data[] = {0x12, 0x34, 3, 0x21, 0x43, 0x65, 0x87};
            memcpy(reply + 4, data, sizeof(data));
        }
    } else if (endpoint == 0xff && request[2] == 10 && function == 2) {
        for (size_t byte = 4; byte < length; byte++) {
            if (request[byte] != 0) exit(4);
        }
        const uint8_t awake[20] = {0x11, 0xff, 10, 0x10, 2, 1, 2, 0xab, 0x40};
        const uint8_t extended[20] = {0x11, 0xff, 10, 0x10, 7, 1,
            overlap_receiver ? 0x41 : 0x01, 0x29, 0x40};
        const uint8_t sleep[20] = {0x11, 0xff, 10, 0, 7, 1};
        const uint8_t remove[20] = {0x11, 0xff, 10, 0, 4, 2};
        arrival_count++;
        puts("ARRIVAL_REQUEST");
        fflush(stdout);
        if (!removed) send_report(fd, awake, sizeof(awake));
        send_report(fd, reply, sizeof(reply));
        send_report(fd, extended, sizeof(extended));
        send_report(fd, sleep, sizeof(sleep));
        if (arrival_count <= 2) send_report(fd, remove, sizeof(remove));
        return;
    } else if (endpoint == 0xff && request[2] == 9 && function == 4 && request[4] == 2 && !removed) {
        for (size_t byte = 5; byte < length; byte++) {
            if (request[byte] != 0) exit(4);
        }
        reply[4] = 2;
        removal_attempts++;
        printf("REMOVE 2 %u\n", request[3] & 0x0f);
        fflush(stdout);
        if (prior_remove_header != 0) {
            uint8_t stale[20];
            memcpy(stale, reply, sizeof(stale));
            stale[3] = prior_remove_header;
            send_report(fd, stale, sizeof(stale));
        }
        prior_remove_header = request[3];
        if (removal_attempts < 3) return;
        removed = 1;
    } else if (endpoint == 0xff && request[2] == 9 && function >= 5 && function <= 7 && (request[4] == 2 || request[4] == 5 || request[4] == 7)) {
        uint8_t slot = request[4];
        reply[4] = slot;
        if (slot == 2 && removed) {
            reply[2] = 0xff;
            reply[3] = request[2];
            reply[4] = request[3];
            reply[5] = 2;
        } else if (function == 5) {
            const char *name = slot == 2 ? "Fixture Mouse" : slot == 5 ? "Fixture Keys" : overlap_receiver ? "Sleeping Keys" : "Extended Keys";
            memcpy(reply + 5, name, strlen(name));
        } else if (function == 6) {
            if (slot == 5 && arrival_count == 3) reply[4] = 4;
            reply[6] = 0x40;
            reply[7] = slot == 2 ? 0xab : slot == 5 ? 0x28 : 0x29;
            reply[10] = slot == 2 ? 2 : 1;
        }
        if (function == 7 && slot == 7 && arrival_count == 1) initial_identity_complete = 1;
        printf("SLOT_READ %u %u\n", function, slot);
        fflush(stdout);
    } else {
        fprintf(stderr, "Unexpected operation endpoint=%u feature=%u function=%u\n", endpoint, request[2], function);
        exit(3);
    }
    send_report(fd, reply, sizeof(reply));
}

static int window_mode;
static int wrong_target;
static unsigned window_attempt;
static uint8_t open_id;
static int window_paired;

static void lock_event(int fd, uint8_t state) {
    const uint8_t event[20] = {0x11, 0xff, 9, 0, state, 0, 0};
    send_report(fd, event, sizeof(event));
}

static void delayed_open_notification(int fd) {
    // Leave the stale closed event visible to the daemon before the real
    // opened event. An early HID++ command here is a failed ordering check.
    struct pollfd incoming = { .fd = fd, .events = POLLIN };
    for (;;) {
        int ready = poll(&incoming, 1, 400);
        if (ready == 0) break;
        if (ready < 0 && errno == EINTR) continue;
        if (ready < 0) exit(6);
        struct uhid_event event = {0};
        ssize_t size = read(fd, &event, sizeof(event));
        if (size <= 0) exit(6);
        if (event.type == UHID_OUTPUT) {
            fprintf(stderr, "Pairing command arrived before the new open notification\n");
            exit(6);
        }
    }
    lock_event(fd, 1);
    printf("WINDOW_OPEN_NOTIFICATION %u\n", window_attempt);
    fflush(stdout);
}

static void window_arrival(int fd, uint8_t slot, uint8_t type, uint8_t pid) {
    const uint8_t event[20] = {0x11, 0xff, 10, 0x10, slot, 1, type, pid, 0x40};
    send_report(fd, event, sizeof(event));
}

static void answer_window(int fd, const uint8_t *request, size_t length) {
    const int keyboard = window_mode == 1;
    const int sleeping = window_mode == 5;
    const uint8_t expected_pids[] = {0, 0x9f, 0xbe, 0xbb, 0x70, 0x74};
    const uint8_t mouse_pid = wrong_target ? 0xab : expected_pids[window_mode];
    const uint8_t endpoint = request[1], function = request[3] >> 4;
    uint8_t reply[20] = {0x11, endpoint, request[2], request[3]};
    if (endpoint != 0xff && !(keyboard && endpoint == 5) && !(window_paired && endpoint == 2 && !sleeping)) {
        reply[2] = 0xff; reply[3] = request[2]; reply[4] = request[3]; reply[5] = 2;
    } else if (request[2] == 0 && function == 1) {
        reply[4] = 2; reply[6] = request[6];
    } else if (request[2] == 0 && function == 0) {
        if (endpoint == 0xff && request[4] == 0x18 && request[5] == 0x94) {
            reply[4] = 9; reply[6] = 2;
        } else if (endpoint == 0xff && request[4] == 0x18 && request[5] == 0x95) {
            reply[4] = 10; reply[6] = 1;
        }
    } else if (endpoint == 0xff && request[2] == 9 && function == 0) {
        reply[4] = 0xa0;
    } else if (endpoint == 0xff && request[2] == 9 && function == 1) {
        reply[6] = keyboard ? 2 : 1;
    } else if (endpoint == 0xff && request[2] == 9 && function == 2) {
        uint8_t mode = keyboard ? 7 : 1;
        if (request[4] != mode) exit(4);
        for (size_t byte = 5; byte < length; byte++) if (request[byte] != 0) exit(4);
        window_attempt++;
        open_id = request[3] & 0x0f;
        printf("WINDOW_OPEN %u %u %u\n", window_attempt, mode, open_id);
        fflush(stdout);
        if (window_attempt == 2) {
            lock_event(fd, 1);
            return; /* open command reached receiver, reply absent */
        }
        reply[4] = mode;
        send_report(fd, reply, sizeof(reply));
        if (window_attempt == 3) {
            lock_event(fd, 0); /* delayed earlier close, after the new acknowledgement */
            delayed_open_notification(fd);
            window_paired = 1;
            lock_event(fd, 0);
        }
        return;
    } else if (endpoint == 0xff && request[2] == 9 && function == 3) {
        for (size_t byte = 4; byte < length; byte++) if (request[byte] != 0) exit(4);
        uint8_t close_id = request[3] & 0x0f;
        printf("WINDOW_CLOSE %u %u\n", window_attempt, close_id);
        fflush(stdout);
        if (window_attempt == 2 && close_id == open_id) exit(5);
        lock_event(fd, 0);
    } else if (endpoint == 0xff && request[2] == 10 && function == 2) {
        if (keyboard) window_arrival(fd, 5, 1, 0x28);
        send_report(fd, reply, sizeof(reply));
        if (window_paired) {
            window_arrival(fd, 2, sleeping ? 0x42 : 2, mouse_pid);
            if (sleeping) {
                const uint8_t departure[20] = {0x11, 0xff, 10, 0, 2, 1};
                send_report(fd, departure, sizeof(departure));
                puts("PAIRED_SLEEP_NOTICE");
                fflush(stdout);
            }
        }
        return;
    } else if (endpoint == 0xff && request[2] == 9 && function >= 5 && function <= 7 &&
               ((keyboard && request[4] == 5) || (window_paired && request[4] == 2))) {
        uint8_t slot = request[4];
        reply[4] = slot;
        if (function == 5) {
            const char *name = slot == 5 ? "Fixture Keys" : "Fixture Mouse";
            memcpy(reply + 5, name, strlen(name));
        } else if (function == 6) {
            reply[6] = 0x40; reply[7] = slot == 5 ? 0x28 : mouse_pid;
            reply[10] = slot == 5 ? 1 : 2;
        }
    } else {
        fprintf(stderr, "Unexpected pairing window operation endpoint=%u feature=%u function=%u\n",endpoint,request[2],function);
        exit(3);
    }
    send_report(fd, reply, sizeof(reply));
}

int main(int argc, char **argv) {
    if (argc != 2 && argc != 3) return 1;
    if (argc == 3) {
        if (strcmp(argv[2], "window") != 0 && strcmp(argv[2], "wrong") != 0) return 1;
        if (strcmp(argv[1], "c541") == 0) window_mode = 1;
        else if (strcmp(argv[1], "c54f") == 0) window_mode = 2;
        else if (strcmp(argv[1], "c54d") == 0) window_mode = 3;
        else if (strcmp(argv[1], "c53a") == 0) window_mode = 4;
        else if (strcmp(argv[1], "c53f") == 0) window_mode = 5;
        else return 1;
        wrong_target = strcmp(argv[2], "wrong") == 0;
    } else if (strcmp(argv[1], "eeee") != 0 && strcmp(argv[1], "c541") != 0) return 1;
    overlap_receiver = strcmp(argv[1], "c541") == 0;
    int fd = open("/dev/uhid", O_RDWR | O_CLOEXEC);
    if (fd < 0) {
        perror("open guest /dev/uhid");
        return 1;
    }
    struct uhid_event create = { .type = UHID_CREATE2 };
    memcpy(create.u.create2.name, "Logilux Pairing QA", sizeof("Logilux Pairing QA"));
    snprintf((char *)create.u.create2.uniq, sizeof(create.u.create2.uniq), "logilux-pairing-qa-%s%s", argv[1], window_mode ? wrong_target ? "-wrong" : "-window" : "");
    create.u.create2.bus = BUS_USB;
    create.u.create2.vendor = 0x046d;
    create.u.create2.product = (uint32_t)strtoul(argv[1], NULL, 16);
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
            if (window_mode) answer_window(fd,event.u.output.data,event.u.output.size);
            else answer(fd, event.u.output.data, event.u.output.size);
        }
    }
}
