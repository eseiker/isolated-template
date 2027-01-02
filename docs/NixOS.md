# NixOS as your system

Instead of a bootc image: a real NixOS, with its own systemd as PID 1, which `nixos-rebuild` manages. Type `nixos` and its desktop where you install a system: `nixos gnome`, `kde`, `cosmic`, `sway` or `minimal`, which is only a terminal. `nixos-unstable` and other channels work too. It then downloads all of it, about 3 minutes and 4.7 GB in each home. If several users want it, let the host share a store first: [shared-store.md](shared-store.md).

Besides `gnome`, `kde`, `cosmic` and `minimal`, the second word is any `programs.NAME.enable` of NixOS that brings a Wayland session. To change its channel later, use `sudo nix-channel --add` in it.

## Where NixOS is

| On the host | | In your NixOS |
|---|---|---|
| `/home/NAME.host/system/nixos/root` | your system | `/` |
| `/home/NAME.host/system/nixos/journal` | its log | `/var/log/journal` |
| `/home/NAME` | your real home | `/home/NAME`, `$HOME` |
| `/etc/containers/systemd/users/nixos.container`, `/etc/desktop/nixos` | start it; root's | not there |

NixOS sees what is in these directories, never `/home/NAME.host/system/nixos` itself. So a link made in there, also by its root, cannot lead the host anywhere else at the next login. It can keep your own NixOS from starting.

## Update and roll back NixOS

`/etc/nixos/configuration.nix` is yours, and has your desktop. `/etc/nixos/desktop.nix` makes it fit this machine: keep its import. In a terminal of your desktop:

    sudo nixos-rebuild switch
    sudo nixos-rebuild boot
    sudo nixos-rebuild switch --rollback
    sudo nix-channel --update
    sudo nix-collect-garbage -d

`switch` changes the running system, and your desktop goes on; `boot` applies at the next login. The channel is yours to update: nobody else does it, also not with a shared store.

## What is different from the bootc systems

- `sudo` is root of your NixOS, without a password, as there. For units of its own systemd say `sudo systemctl`: without `sudo` it asks the host's, through the filter.
- Its firewall is off: the network is the host's, and so is the firewall.
- You trust `docker.io/nixos/nix`, which installs it, and `cache.nixos.org`, where the programs come from. With a shared store, the host's root chooses what you start with, as for everything else on the host. It is made in a user namespace that is nobody on the host.
- The lock screen is swaylock, with the host's homed. NixOS starts no `swayidle` by itself, so nothing locks until you set that up.

## Tested

With one user of NixOS 26.11, in the VM described in [tested.md](tested.md): the install at the first login; sway on the screen, typing in a terminal; its own systemd without failed units; the filtered bus for the desktop and its own for `sudo`; swaylock with a wrong and the right password; `nixos-rebuild` with `switch`, `boot` and `--rollback`, the desktop going on; a build in Nix's sandbox; the home closed after logout; links that root in there made to the host's side of the home lead nowhere.

NixOS unstable (27.05pre, of 2026-12-30): the install on a shared store, sway, typing in a terminal, no failed units, logout.

Of GNOME, KDE Plasma and COSMIC: that they come after the install. Not tested: aarch64, two users of NixOS at once, cockpit in it.
