#!/bin/bash
# As root, only if somebody wants namiOS as their system. They write "namios" into ~/.config/desktop/image
#   namios.sh       each first login downloads it
#   namios.sh seed  a first login copies it from the host. On btrfs, with homes that are subvolumes, the copies share their blocks.
#                   For a newer one: /etc/desktop/namios/seed
set -ex
cd "$(dirname "$0")"
install -Dm644 namios.container /etc/containers/systemd/users/namios.container
install -Dm644 -t /etc/desktop/namios namios/{install,build,system.nami,cmdline}
install -Dm644 -t /etc/desktop/namios/desktop namios/desktop/package.nami
[ "$1" != seed ] || install -m755 -t /etc/desktop/namios namios/seed
restorecon -R /etc/containers /etc/desktop
if [ "$1" = seed ]; then
    # A label that containers may read
    mkdir -p /var/lib/namios
    chcon -t container_file_t /var/lib/namios
    /etc/desktop/namios/seed
fi
