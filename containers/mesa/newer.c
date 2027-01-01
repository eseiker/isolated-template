// What Mesa uses of a libwayland newer than Debian 13's, for systems that have an older one. With wl_fixes_interface from wayland-scanner
#define _GNU_SOURCE
#include <errno.h>
#include <poll.h>
#include <time.h>
#include <wayland-client.h>

struct wl_event_queue *wl_display_create_queue_with_name(struct wl_display *display, const char *name) {
    return wl_display_create_queue(display);
}

// Like poll(), until the end, or for ever without one
static int wait_for(struct wl_display *display, short events, const struct timespec *end) {
    struct pollfd fd = {.fd = wl_display_get_fd(display), .events = events};
    for (;;) {
        struct timespec now, left = {0};
        if (end) {
            clock_gettime(CLOCK_MONOTONIC, &now);
            left.tv_sec = end->tv_sec - now.tv_sec;
            left.tv_nsec = end->tv_nsec - now.tv_nsec;
            if (left.tv_nsec < 0) left.tv_sec--, left.tv_nsec += 1000000000;
            if (left.tv_sec < 0) left = (struct timespec){0};
        }
        int ready = ppoll(&fd, 1, end ? &left : NULL, NULL);
        if (ready != -1 || errno != EINTR) return ready;
    }
}

int wl_display_dispatch_queue_timeout(struct wl_display *display, struct wl_event_queue *queue, const struct timespec *timeout) {
    struct timespec end;
    if (timeout) {
        clock_gettime(CLOCK_MONOTONIC, &end);
        end.tv_sec += timeout->tv_sec;
        end.tv_nsec += timeout->tv_nsec;
        if (end.tv_nsec >= 1000000000) end.tv_sec++, end.tv_nsec -= 1000000000;
    }
    if (wl_display_prepare_read_queue(display, queue) == -1) return wl_display_dispatch_queue_pending(display, queue);
    int ready = 1;
    while (ready > 0 && wl_display_flush(display) == -1) {
        if (errno == EPIPE) break; // What the compositor said before it left is still to be read
        ready = errno == EAGAIN ? wait_for(display, POLLOUT, timeout ? &end : NULL) : -1;
    }
    while (ready > 0 && (ready = wait_for(display, POLLIN, timeout ? &end : NULL)) > 0) {
        if (wl_display_read_events(display) == -1) return -1;
        int dispatched = wl_display_dispatch_queue_pending(display, queue);
        if (dispatched) return dispatched;
        // It was for another queue. 0 would mean that the time is up
        if (wl_display_prepare_read_queue(display, queue) == -1) return wl_display_dispatch_queue_pending(display, queue);
    }
    wl_display_cancel_read(display);
    return ready;
}
