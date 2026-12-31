#!/bin/bash
# Only if somebody uses GNOME: its lock screen needs GDM, which runs in a container of root
set -ex
cd "$(dirname "$0")"
cp -r gdm /etc/desktop/images
/etc/desktop/update gdm
podman run --rm localhost/gdm cat /etc/dbus-1/system.d/gdm.conf > /etc/dbus-1/system.d/gdm.conf
install -Dm644 gdm.container /etc/containers/systemd/gdm.container
install -d /etc/containers/systemd/users/desktop.container.d
printf '[Container]\nVolume=/run/gdm/dbus:/run/gdm/dbus\n' > /etc/containers/systemd/users/desktop.container.d/gdm.conf
restorecon -R /etc/dbus-1 /etc/containers /etc/desktop
systemctl reload dbus-broker
systemctl daemon-reload
systemctl restart gdm
