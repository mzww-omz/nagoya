#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdio.h>
#include <X11/Xlib.h>
#include <X11/extensions/XInput2.h>

/* Wrapper libXi.so.6 for the client lab.
 *
 * Placed earlier in LD_LIBRARY_PATH than the real libXi so that SDL's
 * dlopen("libXi.so.6") resolves here. All symbols are forwarded to the real
 * library, except that XISelectEvents/XIGrabTouchBegin have the XI_Motion (6)
 * and XI_TouchBegin/Update/End (18/19/20) bits stripped from every event mask.
 *
 * Reason: SDL 2.31 selects XI_Motion on its window when XI2 multitouch is
 * available. That deactivates core MotionNotify delivery, and SDL's XI_Motion
 * handler drops events flagged XIPointerEmulated -- which includes all
 * XTEST-injected input. Stripping those bits keeps core MotionNotify active
 * so synthetic lab input reaches the game. Core button/enter/leave delivery
 * is unaffected.
 */

static void *real_handle = NULL;

static void init_real(void)
{
    if (!real_handle) {
        real_handle = dlopen("/usr/lib/x86_64-linux-gnu/libXi.so.6", RTLD_NOW | RTLD_LOCAL);
        if (!real_handle) {
            fprintf(stderr, "[xi-shim] failed to dlopen real libXi: %s\n", dlerror());
        }
    }
}

static void *rsym(const char *name)
{
    init_real();
    void *p = real_handle ? dlsym(real_handle, name) : NULL;
    if (!p)
        fprintf(stderr, "[xi-shim] missing symbol %s\n", name);
    return p;
}

static void strip_bits(XIEventMask *masks, int num_masks)
{
    for (int i = 0; i < num_masks; i++) {
        if (!masks[i].mask || masks[i].mask_len < 3)
            continue;
        fprintf(stderr, "[xi-shim] strip device=%d win-mask %02x%02x%02x%02x -> ",
                masks[i].deviceid, masks[i].mask[3], masks[i].mask[2], masks[i].mask[1], masks[i].mask[0]);
        masks[i].mask[0] &= ~0x40; /* bit 6:  XI_Motion */
        masks[i].mask[2] &= ~0x1C; /* bits 18,19,20: XI_TouchBegin/Update/End */
        fprintf(stderr, "%02x%02x%02x%02x\n",
                masks[i].mask[3], masks[i].mask[2], masks[i].mask[1], masks[i].mask[0]);
    }
}

XIDeviceInfo *XIQueryDevice(Display *a, int b, int *c)
{
    static XIDeviceInfo *(*fn)(Display *, int, int *) = NULL;
    if (!fn) fn = rsym("XIQueryDevice");
    return fn(a, b, c);
}

void XIFreeDeviceInfo(XIDeviceInfo *a)
{
    static void (*fn)(XIDeviceInfo *) = NULL;
    if (!fn) fn = rsym("XIFreeDeviceInfo");
    fn(a);
}

int XISelectEvents(Display *a, Window b, XIEventMask *c, int d)
{
    static int (*fn)(Display *, Window, XIEventMask *, int) = NULL;
    if (!fn) fn = rsym("XISelectEvents");
    strip_bits(c, d);
    return fn(a, b, c, d);
}

int XIGrabTouchBegin(Display *a, int b, Window c, int d, XIEventMask *e, int f, XIGrabModifiers *g)
{
    static int (*fn)(Display *, int, Window, int, XIEventMask *, int, XIGrabModifiers *) = NULL;
    if (!fn) fn = rsym("XIGrabTouchBegin");
    strip_bits(e, f);
    return fn(a, b, c, d, e, f, g);
}

Status XIUngrabTouchBegin(Display *a, int b, Window c, int d, XIGrabModifiers *e)
{
    static Status (*fn)(Display *, int, Window, int, XIGrabModifiers *) = NULL;
    if (!fn) fn = rsym("XIUngrabTouchBegin");
    return fn(a, b, c, d, e);
}

Status XIQueryVersion(Display *a, int *b, int *c)
{
    static Status (*fn)(Display *, int *, int *) = NULL;
    if (!fn) fn = rsym("XIQueryVersion");
    return fn(a, b, c);
}

XIEventMask *XIGetSelectedEvents(Display *a, Window b, int *c)
{
    static XIEventMask *(*fn)(Display *, Window, int *) = NULL;
    if (!fn) fn = rsym("XIGetSelectedEvents");
    return fn(a, b, c);
}

Bool XIGetClientPointer(Display *a, Window b, int *c)
{
    static Bool (*fn)(Display *, Window, int *) = NULL;
    if (!fn) fn = rsym("XIGetClientPointer");
    return fn(a, b, c);
}

Bool XIWarpPointer(Display *a, int b, Window c, Window d, double e, double f, unsigned int g, unsigned int h, double i, double j)
{
    static Bool (*fn)(Display *, int, Window, Window, double, double, unsigned int, unsigned int, double, double) = NULL;
    if (!fn) fn = rsym("XIWarpPointer");
    return fn(a, b, c, d, e, f, g, h, i, j);
}