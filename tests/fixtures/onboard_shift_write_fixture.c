/* Relay HID++ reports between an emulated mouse and a private guest test. */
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
#include <sys/socket.h>
#include <sys/un.h>
#include <sys/stat.h>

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


static void exact(int fd, void *data, size_t count, int writing) {
    uint8_t *bytes = data;
    while (count != 0) {
        ssize_t size = writing ? write(fd, bytes, count) : read(fd, bytes, count);
        if (size < 0 && errno == EINTR) {
            continue;
        }
        if (size <= 0) {
            perror("relay guest HID report");
            exit(1);
        }
        bytes += size;
        count -= (size_t)size;
    }
}

int main(int argc, char **argv) {
    uint16_t product = 0xc09b;
    if (argc == 2 && strcmp(argv[1], "c07d") == 0) {
        product = 0xc07d;
    } else if (argc == 2 && strcmp(argv[1], "c332") == 0) {
        product = 0xc332;
    } else if (argc == 2 && strcmp(argv[1], "c08b") == 0) {
        product = 0xc08b;
    } else if (argc == 2 && strcmp(argv[1], "c08d") == 0) {
        product = 0xc08d;
    } else if (argc == 2 && strcmp(argv[1], "c092") == 0) {
        product = 0xc092;
    } else if (argc == 2 && strcmp(argv[1], "c094") == 0) {
        product = 0xc094;
    } else if (argc != 1) {
        return 1;
    }
    int fd = open("/dev/uhid", O_RDWR | O_CLOEXEC);
    int listener = socket(AF_UNIX, SOCK_STREAM, 0);
    struct sockaddr_un socket_path = { .sun_family = AF_UNIX, .sun_path = "/tmp/logilux-flash-qa.sock" };
    if (fd < 0 || listener < 0 || bind(listener, (struct sockaddr *)&socket_path, sizeof(socket_path)) < 0 ||
        chown(socket_path.sun_path, 1000, 1000) < 0 || chmod(socket_path.sun_path, 0600) < 0 ||
        listen(listener, 1) < 0) {
        perror("prepare guest UHID relay");
        return 1;
    }
    struct uhid_event create = { .type = UHID_CREATE2 };
    memcpy(create.u.create2.name, "Logilux flash QA", sizeof("Logilux flash QA"));
    memcpy(create.u.create2.uniq, "logilux-flash-qa-only", sizeof("logilux-flash-qa-only"));
    create.u.create2.bus = BUS_VIRTUAL;
    create.u.create2.vendor = 0x046d;
    create.u.create2.product = product;
    create.u.create2.rd_size = sizeof(descriptor);
    memcpy(create.u.create2.rd_data, descriptor, sizeof(descriptor));
    send_uhid(fd, &create);
    int relay = accept(listener, NULL, NULL);
    if (relay < 0) {
        perror("accept guest relay");
        return 1;
    }
    for (;;) {
        struct uhid_event event = {0};
        ssize_t size = read(fd, &event, sizeof(event));
        if (size < 0 && errno == EINTR) {
            continue;
        }
        if (size <= 0) {
            perror("read guest UHID");
            return 1;
        }
        if (event.type != UHID_OUTPUT) {
            continue;
        }
        uint16_t report_size = event.u.output.size;
        if (report_size != 7 && report_size != 20) {
            return 1;
        }
        uint8_t count = (uint8_t)report_size;
        exact(relay, &count, 1, 1);
        exact(relay, event.u.output.data, count, 1);
        uint8_t report[20];
        exact(relay, &count, 1, 0);
        if (count == 0) {
            /* The fixture deliberately withholds the device acknowledgement. */
            continue;
        }
        if (count != 7 && count != 20) {
            return 1;
        }
        exact(relay, report, count, 0);
        send_report(fd, report, count);
    }
}
