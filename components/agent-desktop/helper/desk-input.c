// desk-input: a private pointer + keyboard for one Wayland seat.
//
// Creates a wlr virtual pointer and a virtual keyboard bound to the named
// seat of a wlroots compositor (Claude's nested desk), then reads commands on
// stdin, one per line, and answers "ok" or "err <msg>" after each:
//
//   move X Y W H        absolute pointer position X,Y inside a W x H layout
//   glide X Y W H [MS]  same, but animate there smoothly (eased, ~120 Hz)
//   down|up BTN         press/release a button (left, right, middle)
//   click BTN [N]       click N times (default 1)
//   scroll DX DY        scroll by notches (positive DY = down)
//   type TEXT           type literal UTF-8 text (\n = Return, \t = Tab)
//   key COMBO           key chord, e.g. ctrl+s, ctrl+shift+t, Return, alt+F4
//
// With a second argument it serves the same commands on a unix socket.
//
// Because the devices belong to their own seat, the user's own pointer and
// keyboard (seat0) are never moved or focused by anything this does.
#define _GNU_SOURCE
#include <ctype.h>
#include <math.h>
#include <errno.h>
#include <linux/input-event-codes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <poll.h>
#include <time.h>
#include <unistd.h>
#include <wayland-client.h>
#include <xkbcommon/xkbcommon.h>

#include "virtual-keyboard-unstable-v1.h"
#include "wlr-virtual-pointer-unstable-v1.h"

#define MAX_SEATS 16
#define MAX_SYMS 240 /* keycodes 9..248 */

static struct wl_seat *seats[MAX_SEATS];
static char *seat_names[MAX_SEATS];
static int n_seats;
static struct zwlr_virtual_pointer_manager_v1 *ptr_mgr;
static struct zwp_virtual_keyboard_manager_v1 *kbd_mgr;
static struct zwlr_virtual_pointer_v1 *ptr;
static struct zwp_virtual_keyboard_v1 *kbd;
static struct wl_display *display;
static double cur_x = -1, cur_y = -1;

static xkb_keysym_t syms[MAX_SYMS];
static int n_syms, uploaded_syms = -1;

static uint32_t now_ms(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}

static void seat_caps(void *d, struct wl_seat *s, uint32_t c) { (void)d; (void)s; (void)c; }
static void seat_name(void *d, struct wl_seat *s, const char *name) {
    (void)s;
    seat_names[(intptr_t)d] = strdup(name);
}
static const struct wl_seat_listener seat_listener = { seat_caps, seat_name };

static void reg_global(void *d, struct wl_registry *r, uint32_t name, const char *iface, uint32_t ver) {
    (void)d;
    if (!strcmp(iface, wl_seat_interface.name) && n_seats < MAX_SEATS) {
        seats[n_seats] = wl_registry_bind(r, name, &wl_seat_interface, ver < 2 ? ver : 2);
        wl_seat_add_listener(seats[n_seats], &seat_listener, (void *)(intptr_t)n_seats);
        n_seats++;
    } else if (!strcmp(iface, zwlr_virtual_pointer_manager_v1_interface.name)) {
        ptr_mgr = wl_registry_bind(r, name, &zwlr_virtual_pointer_manager_v1_interface, 1);
    } else if (!strcmp(iface, zwp_virtual_keyboard_manager_v1_interface.name)) {
        kbd_mgr = wl_registry_bind(r, name, &zwp_virtual_keyboard_manager_v1_interface, 1);
    }
}
static void reg_remove(void *d, struct wl_registry *r, uint32_t n) { (void)d; (void)r; (void)n; }
static const struct wl_registry_listener reg_listener = { reg_global, reg_remove };

// --- keyboard -----------------------------------------------------------

static int sym_index(xkb_keysym_t sym) {
    for (int i = 0; i < n_syms; i++)
        if (syms[i] == sym) return i;
    if (n_syms >= MAX_SYMS) {
        // Keymap full: start over with just this symbol.
        n_syms = 0;
        uploaded_syms = -1;
    }
    syms[n_syms] = sym;
    return n_syms++;
}

static int upload_keymap(void) {
    if (uploaded_syms == n_syms) return 0;
    char *buf = NULL;
    size_t len = 0;
    FILE *f = open_memstream(&buf, &len);
    fprintf(f, "xkb_keymap {\nxkb_keycodes \"(unnamed)\" {\nminimum = 8;\nmaximum = %d;\n", 9 + MAX_SYMS);
    for (int i = 0; i < n_syms; i++) fprintf(f, "<K%d> = %d;\n", i, i + 9);
    fprintf(f, "};\nxkb_types \"(unnamed)\" { include \"complete\" };\n"
               "xkb_compatibility \"(unnamed)\" { include \"complete\" };\n"
               "xkb_symbols \"(unnamed)\" {\n");
    for (int i = 0; i < n_syms; i++) {
        char name[64];
        xkb_keysym_get_name(syms[i], name, sizeof name);
        fprintf(f, "key <K%d> {[%s]};\n", i, name);
    }
    // Real modifier keys so Control/Shift/Alt/Super masks have meaning.
    fprintf(f, "};\n};\n");
    fclose(f);

    int fd = memfd_create("desk-keymap", MFD_CLOEXEC);
    if (fd < 0) { free(buf); return -1; }
    if (write(fd, buf, len + 1) != (ssize_t)(len + 1)) { close(fd); free(buf); return -1; }
    zwp_virtual_keyboard_v1_keymap(kbd, WL_KEYBOARD_KEYMAP_FORMAT_XKB_V1, fd, len + 1);
    close(fd);
    free(buf);
    uploaded_syms = n_syms;
    wl_display_roundtrip(display);
    usleep(60000); // let clients apply the new keymap before keys arrive
    return 0;
}

enum { MOD_SHIFT = 1, MOD_CTRL = 4, MOD_ALT = 8, MOD_SUPER = 64 };

static void press_sym(xkb_keysym_t sym, uint32_t mods) {
    int idx = sym_index(sym);
    upload_keymap();
    if (mods) zwp_virtual_keyboard_v1_modifiers(kbd, mods, 0, 0, 0);
    zwp_virtual_keyboard_v1_key(kbd, now_ms(), idx + 1, WL_KEYBOARD_KEY_STATE_PRESSED);
    wl_display_flush(display);
    usleep(2000);
    zwp_virtual_keyboard_v1_key(kbd, now_ms(), idx + 1, WL_KEYBOARD_KEY_STATE_RELEASED);
    if (mods) zwp_virtual_keyboard_v1_modifiers(kbd, 0, 0, 0, 0);
    wl_display_flush(display);
    usleep(2000);
}

static int type_text(const char *s) {
    // Collect every symbol first so the keymap is uploaded once, not per char.
    const char *p = s;
    while (*p) {
        uint32_t cp;
        int n = 1;
        unsigned char c = *p;
        if (c < 0x80) cp = c;
        else if ((c & 0xE0) == 0xC0) { cp = c & 0x1F; n = 2; }
        else if ((c & 0xF0) == 0xE0) { cp = c & 0x0F; n = 3; }
        else { cp = c & 0x07; n = 4; }
        for (int i = 1; i < n; i++) {
            if (!p[i]) return -1;
            cp = (cp << 6) | (p[i] & 0x3F);
        }
        p += n;
        xkb_keysym_t sym;
        if (cp == '\n') sym = XKB_KEY_Return;
        else if (cp == '\t') sym = XKB_KEY_Tab;
        else sym = xkb_utf32_to_keysym(cp);
        if (sym == XKB_KEY_NoSymbol) continue;
        sym_index(sym);
    }
    upload_keymap();
    p = s;
    while (*p) {
        uint32_t cp;
        int n = 1;
        unsigned char c = *p;
        if (c < 0x80) cp = c;
        else if ((c & 0xE0) == 0xC0) { cp = c & 0x1F; n = 2; }
        else if ((c & 0xF0) == 0xE0) { cp = c & 0x0F; n = 3; }
        else { cp = c & 0x07; n = 4; }
        for (int i = 1; i < n; i++) cp = (cp << 6) | (p[i] & 0x3F);
        p += n;
        xkb_keysym_t sym = cp == '\n' ? XKB_KEY_Return : cp == '\t' ? XKB_KEY_Tab : xkb_utf32_to_keysym(cp);
        if (sym == XKB_KEY_NoSymbol) continue;
        press_sym(sym, 0);
    }
    return 0;
}

static int key_combo(char *combo) {
    uint32_t mods = 0;
    char *save = NULL, *tok, *last = NULL;
    for (tok = strtok_r(combo, "+", &save); tok; tok = strtok_r(NULL, "+", &save)) {
        if (last) {
            if (!strcasecmp(last, "ctrl") || !strcasecmp(last, "control")) mods |= MOD_CTRL;
            else if (!strcasecmp(last, "shift")) mods |= MOD_SHIFT;
            else if (!strcasecmp(last, "alt")) mods |= MOD_ALT;
            else if (!strcasecmp(last, "super") || !strcasecmp(last, "meta") || !strcasecmp(last, "cmd")) mods |= MOD_SUPER;
            else return -1;
        }
        last = tok;
    }
    if (!last) return -1;
    static const struct { const char *alias, *name; } aliases[] = {
        {"enter", "Return"}, {"esc", "Escape"}, {"del", "Delete"}, {"bs", "BackSpace"},
        {"backspace", "BackSpace"}, {"pgup", "Prior"}, {"pgdn", "Next"}, {"pageup", "Prior"},
        {"pagedown", "Next"}, {"space", "space"}, {"up", "Up"}, {"down", "Down"},
        {"left", "Left"}, {"right", "Right"}, {"tab", "Tab"}, {"home", "Home"}, {"end", "End"},
    };
    const char *name = last;
    for (size_t i = 0; i < sizeof aliases / sizeof *aliases; i++)
        if (!strcasecmp(last, aliases[i].alias)) name = aliases[i].name;
    xkb_keysym_t sym = xkb_keysym_from_name(name, XKB_KEYSYM_NO_FLAGS);
    if (sym == XKB_KEY_NoSymbol) sym = xkb_keysym_from_name(name, XKB_KEYSYM_CASE_INSENSITIVE);
    if (sym == XKB_KEY_NoSymbol) return -1;
    // With Ctrl/Alt chords apps expect the lowercase letter plus Shift.
    if (mods && sym >= XKB_KEY_A && sym <= XKB_KEY_Z) { sym += 32; mods |= MOD_SHIFT; }
    press_sym(sym, mods);
    return 0;
}

// --- pointer ------------------------------------------------------------

static int button_code(const char *b) {
    if (!b || !strcmp(b, "left")) return BTN_LEFT;
    if (!strcmp(b, "right")) return BTN_RIGHT;
    if (!strcmp(b, "middle")) return BTN_MIDDLE;
    return -1;
}

static void button(int code, int pressed) {
    zwlr_virtual_pointer_v1_button(ptr, now_ms(), code,
        pressed ? WL_POINTER_BUTTON_STATE_PRESSED : WL_POINTER_BUTTON_STATE_RELEASED);
    zwlr_virtual_pointer_v1_frame(ptr);
    wl_display_flush(display);
}

static void scroll(int axis, int notches) {
    if (!notches) return;
    zwlr_virtual_pointer_v1_axis_source(ptr, WL_POINTER_AXIS_SOURCE_WHEEL);
    zwlr_virtual_pointer_v1_axis_discrete(ptr, now_ms(), axis, wl_fixed_from_int(15 * notches), notches);
    zwlr_virtual_pointer_v1_frame(ptr);
    wl_display_flush(display);
}

static int handle(char *line) {
    char *cmd = strtok(line, " ");
    char *rest = strtok(NULL, "");
    if (!cmd) return 0;
    if (!strcmp(cmd, "move") || !strcmp(cmd, "glide")) {
        unsigned x, y, w, h;
        int ms = -1;
        if (!rest || sscanf(rest, "%u %u %u %u %d", &x, &y, &w, &h, &ms) < 4 || !w || !h) return -1;
        if (cmd[0] == 'g' && cur_x >= 0) {
            double dx = x - cur_x, dy = y - cur_y, dist = sqrt(dx * dx + dy * dy);
            if (ms < 0) ms = dist < 4 ? 0 : (int)fmin(320, 110 + dist * 0.18);
            int steps = ms / 8;
            double sx = cur_x, sy = cur_y;
            for (int i = 1; i < steps; i++) {
                double t = (double)i / steps;
                t = t < 0.5 ? 4 * t * t * t : 1 - pow(-2 * t + 2, 3) / 2; // ease in-out
                zwlr_virtual_pointer_v1_motion_absolute(ptr, now_ms(),
                    (uint32_t)(sx + dx * t), (uint32_t)(sy + dy * t), w, h);
                zwlr_virtual_pointer_v1_frame(ptr);
                wl_display_flush(display);
                usleep(8000);
            }
        }
        zwlr_virtual_pointer_v1_motion_absolute(ptr, now_ms(), x, y, w, h);
        zwlr_virtual_pointer_v1_frame(ptr);
        cur_x = x;
        cur_y = y;
    } else if (!strcmp(cmd, "down") || !strcmp(cmd, "up")) {
        int b = button_code(rest);
        if (b < 0) return -1;
        button(b, cmd[0] == 'd');
    } else if (!strcmp(cmd, "click")) {
        char *bn = rest ? strtok(rest, " ") : NULL;
        char *cn = bn ? strtok(NULL, " ") : NULL;
        int b = button_code(bn), n = cn ? atoi(cn) : 1;
        if (b < 0 || n < 1 || n > 3) return -1;
        for (int i = 0; i < n; i++) {
            button(b, 1);
            usleep(15000);
            button(b, 0);
            usleep(n > 1 ? 40000 : 5000);
        }
    } else if (!strcmp(cmd, "wait")) {
        int ms = rest ? atoi(rest) : 0;
        if (ms > 0 && ms < 5000) usleep(ms * 1000);
    } else if (!strcmp(cmd, "scroll")) {
        int dx = 0, dy = 0;
        if (!rest || sscanf(rest, "%d %d", &dx, &dy) != 2) return -1;
        scroll(WL_POINTER_AXIS_VERTICAL_SCROLL, dy);
        scroll(WL_POINTER_AXIS_HORIZONTAL_SCROLL, dx);
    } else if (!strcmp(cmd, "type")) {
        if (!rest) return 0;
        // Unescape \n, \t and \\ so text can contain them on one line.
        char *o = rest;
        for (char *i = rest; *i; i++) {
            if (*i == '\\' && i[1] == 'n') { *o++ = '\n'; i++; }
            else if (*i == '\\' && i[1] == 't') { *o++ = '\t'; i++; }
            else if (*i == '\\' && i[1] == '\\') { *o++ = '\\'; i++; }
            else *o++ = *i;
        }
        *o = 0;
        if (type_text(rest) < 0) return -1;
    } else if (!strcmp(cmd, "key")) {
        if (!rest) return -1;
        char *c;
        for (c = strtok(rest, " "); c; c = strtok(NULL, " "))
            if (key_combo(c) < 0) return -1;
    } else {
        return -1;
    }
    return wl_display_roundtrip(display) < 0 ? -1 : 0;
}

int main(int argc, char **argv) {
    const char *want = argc > 1 ? argv[1] : "seat0";
    display = wl_display_connect(NULL);
    if (!display) { fprintf(stderr, "desk-input: cannot connect to WAYLAND_DISPLAY\n"); return 1; }
    struct wl_registry *reg = wl_display_get_registry(display);
    wl_registry_add_listener(reg, &reg_listener, NULL);
    wl_display_roundtrip(display);
    wl_display_roundtrip(display);
    if (!ptr_mgr || !kbd_mgr) { fprintf(stderr, "desk-input: compositor lacks virtual input protocols\n"); return 1; }

    struct wl_seat *seat = NULL;
    for (int i = 0; i < n_seats; i++)
        if (seat_names[i] && !strcmp(seat_names[i], want)) seat = seats[i];
    if (!seat) { fprintf(stderr, "desk-input: no seat named %s\n", want); return 1; }

    ptr = zwlr_virtual_pointer_manager_v1_create_virtual_pointer(ptr_mgr, seat);
    kbd = zwp_virtual_keyboard_manager_v1_create_virtual_keyboard(kbd_mgr, seat);
    // Preload printable ASCII and the usual named keys, so typing normally
    // never changes the keymap (a keymap change can drop the next few keys).
    for (uint32_t c = 0x20; c < 0x7f; c++) sym_index(xkb_utf32_to_keysym(c));
    static const xkb_keysym_t named[] = {
        XKB_KEY_Return, XKB_KEY_Tab, XKB_KEY_BackSpace, XKB_KEY_Delete, XKB_KEY_Escape,
        XKB_KEY_Left, XKB_KEY_Right, XKB_KEY_Up, XKB_KEY_Down, XKB_KEY_Home, XKB_KEY_End,
        XKB_KEY_Prior, XKB_KEY_Next, XKB_KEY_Insert, XKB_KEY_F1, XKB_KEY_F2, XKB_KEY_F3,
        XKB_KEY_F4, XKB_KEY_F5, XKB_KEY_F6, XKB_KEY_F7, XKB_KEY_F8, XKB_KEY_F9, XKB_KEY_F10,
        XKB_KEY_F11, XKB_KEY_F12, XKB_KEY_Menu,
    };
    for (size_t i = 0; i < sizeof named / sizeof *named; i++) sym_index(named[i]);
    upload_keymap();
    wl_display_roundtrip(display);

    if (argc > 2) {
        // Socket mode: serve one client at a time on a unix socket, so many
        // short-lived callers share these devices. Exit when the compositor goes.
        int srv = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
        struct sockaddr_un addr = { .sun_family = AF_UNIX };
        snprintf(addr.sun_path, sizeof addr.sun_path, "%s", argv[2]);
        unlink(argv[2]);
        if (bind(srv, (struct sockaddr *)&addr, sizeof addr) < 0 || listen(srv, 8) < 0) {
            perror("desk-input: socket");
            return 1;
        }
        int wfd = wl_display_get_fd(display);
        for (;;) {
            struct pollfd pf[2] = { { srv, POLLIN, 0 }, { wfd, POLLIN, 0 } };
            if (poll(pf, 2, -1) < 0) continue;
            if (pf[1].revents) {
                if (pf[1].revents & (POLLHUP | POLLERR) || wl_display_dispatch(display) < 0) break;
            }
            if (!(pf[0].revents & POLLIN)) continue;
            int c = accept4(srv, NULL, NULL, SOCK_CLOEXEC);
            if (c < 0) continue;
            FILE *in = fdopen(c, "r");
            FILE *out = fdopen(dup(c), "w");
            setvbuf(out, NULL, _IOLBF, 0);
            char *line = NULL;
            size_t cap = 0;
            ssize_t n;
            while ((n = getline(&line, &cap, in)) > 0) {
                if (line[n - 1] == '\n') line[n - 1] = 0;
                errno = 0;
                fprintf(out, handle(line) < 0 ? "err\n" : "ok\n");
            }
            free(line);
            fclose(in);
            fclose(out);
        }
        unlink(argv[2]);
        return 0;
    }

    setvbuf(stdout, NULL, _IOLBF, 0);
    printf("ready\n");
    char *line = NULL;
    size_t cap = 0;
    ssize_t n;
    while ((n = getline(&line, &cap, stdin)) > 0) {
        if (line[n - 1] == '\n') line[n - 1] = 0;
        errno = 0;
        printf(handle(line) < 0 ? "err\n" : "ok\n");
    }
    return 0;
}
