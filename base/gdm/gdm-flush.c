// GDM answers a cancelled call of the lock screen and closes the connection at once: on a busy machine the answer gets lost, and GNOME 51 then
// shows no field for the password. With this in GDM (LD_PRELOAD in gdm.container) each answer is sent before GDM goes on
#define _GNU_SOURCE
#include <dlfcn.h>
void *g_dbus_method_invocation_get_connection(void *);
int g_dbus_connection_flush_sync(void *, void *, void *);
void *g_object_ref(void *);
void g_object_unref(void *);
void g_dbus_method_invocation_return_value(void *call, void *value) {
    void *c = g_object_ref(g_dbus_method_invocation_get_connection(call));
    ((void (*)(void *, void *)) dlsym(RTLD_NEXT, "g_dbus_method_invocation_return_value"))(call, value);
    g_dbus_connection_flush_sync(c, 0, 0);
    g_object_unref(c);
}
