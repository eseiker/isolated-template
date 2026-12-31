#!/bin/bash
# As root, only if somebody wants NixOS as their system. They write "nixos" into ~/.config/desktop/image
#   nixos.sh          each has all of it in their home
#   nixos.sh seed     the same, but a first login copies it from the host instead of downloading it. On btrfs, with homes that are subvolumes,
#                     the copies share their blocks. For a newer one: /etc/desktop/nixos/seed
#   nixos.sh overlay  they share a store of the host, and have only what differs in their home. Experimental in Nix. Before anybody has a NixOS.
#                     To update or prune what they share: /etc/desktop/nixos/lower
set -ex
cd "$(dirname "$0")"
units=/etc/containers/systemd/users
install -Dm644 nixos.container $units/nixos.container
install -Dm644 -t /etc/desktop/nixos nixos/{install,build,configuration.nix,desktop.nix}
case $1 in
seed)
    install -m755 -t /etc/desktop/nixos nixos/seed
    fill=seed
    ;;
overlay)
    install -Dm644 -t $units/nixos.container.d nixos/overlay.conf
    install -m644 -t /etc/desktop/nixos nixos/{common,move,collect,fill,overlay.nix,daemon.conf}
    install -m644 nixos/install-overlay /etc/desktop/nixos/install
    install -m755 -t /etc/desktop/nixos nixos/lower
    fill=lower
    ;;
esac
restorecon -R /etc/containers /etc/desktop
if [ "$fill" ]; then
    # A label that containers may start programs from
    mkdir -p /var/lib/nixos
    chcon -t container_file_t /var/lib/nixos
    /etc/desktop/nixos/$fill
fi
