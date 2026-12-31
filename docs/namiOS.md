# namiOS as your system

Another choice besides a bootc image and NixOS: [namiOS](https://namios.dev), with its own systemd as PID 1, which `nami` manages; its desktop is niri. An administrator installs the base for it once:

    sudo ./base/namios.sh

Then each user who wants it, before the first login, on a text console (Ctrl+Alt+F3):

    mkdir -p ~/.config/desktop
    echo namios > ~/.config/desktop/image

The first login downloads it: about 2 minutes in the test, with a fast network, and 7 GB in each home.

namiOS is alpha software with new versions almost every day. What works here today can fail after an update.

## One download for all

    sudo ./base/namios.sh seed

Like the seed of NixOS: the host keeps what a first login downloads, in `/var/lib/namios/seed`, and first logins copy it. On btrfs with subvolume homes the copies share their blocks until users update; elsewhere each copy is a full one and only saves the download. In the test, on btrfs: 2 minutes and 7 GB for the host's copy; a first login then took 24 to 39 seconds, and 237 MB of the home were its own, 423 MB after three changes and an update.

For a newer one, `sudo /etc/desktop/namios/seed`, while nobody has a first login. It can also be deleted.

## Where namiOS is

| On the host | | In your namiOS |
|---|---|---|
| `/home/NAME.host/namios/root` | your system; its settings are in `/etc/nami` | `/` |
| `/home/NAME.host/namios/store` | the programs | `/nix/store` |
| `/home/NAME.host/namios/os` | its versions, `system-1` and so on | `/nami/os` |
| `/home/NAME.host/namios/journal` | its log | `/var/log/journal` |
| `/home/NAME` | your real home | `/home/NAME`, `$HOME` |
| `/etc/containers/systemd/users/namios.container`, `/etc/desktop/namios` | start it; root's | not there |

As with [NixOS](NixOS.md), it never sees `/home/NAME.host/namios` itself, so no link made in there leads the host anywhere else.

## Update and undo

`/etc/nami/system.nami` is yours. Keep `desktop` in it, and the list under `exclude`: they make it fit this machine. In a terminal of your desktop:

    sudo nami apply        # after a change to system.nami
    sudo nami os-update    # what its timer does daily
    sudo nami undo
    sudo nami history
    sudo nami gc

`apply`, `os-update` and `undo` change the running system, and your desktop goes on. Each change makes a new version, `undo` too. The next login starts the newest one.

## When the newest version does not start

There is no boot menu, so `nami start-once` does nothing here. If your system ended with an error, the login screen names your versions for 20 seconds; if it hangs, it cannot. Then, on a text console:

    ls -v ~/namios/os
    echo system-4 > ~/.config/desktop/namios-system

That version starts from then on, also after updates. When a newer one is good again:

    rm ~/.config/desktop/namios-system

You get the programs and services of that version; `/etc/nami`, `/var` and your home stay as they are. nami deletes old versions after some time; if the one that you named is gone, the newest starts.

If none starts, a new one, with the old settings kept: `mv ~/namios ~/namios.old`, and log in. The settings are in `~/namios.old/root/etc/nami`. To delete the rest later: `podman unshare rm -rf ~/namios.old`.

## What is different from a namiOS of its own

- The kernel, firmware, boot loader, disks, network, firewall, clock, login screen and power management are the host's. So `system.nami` excludes namiOS's parts for them.
- The host's homed checks the password of the lock screen. namiOS's own homed is off. One wrong password counts as five tries there, takes 10 to 15 seconds, and the screen then says "Too many unsuccessful login attempts": just type it again.
- `sudo` is root of your namiOS, without a password. For units of its own systemd say `sudo systemctl`.
- namiOS normally makes `/nix/store` read-only for all but nami. That fails in a home, which is mounted `nosuid`, so it is off. Your programs still cannot write there, but something that you run with `sudo` can, by mistake too.
- Its setup for a new computer does not run. The welcome does, at the first login.
- Settings has pages that stay empty or cannot change anything (read from its source, not tried):
  - Wi-Fi & Network needs NetworkManager on the host, Bluetooth needs BlueZ, Battery needs UPower. In the test the host had no BlueZ and no UPower.
  - Date & Time and the computer's name can be read, not set.
  - Printers, fingerprints and firmware updates do not reach the host.
  - Sharing cannot open a port in the host's firewall.

## Whom you trust

`namios.dev`: its install script runs at your first login, as root of your own user namespace, so with what your user on the host can reach through that container and no more. Its catalog then says what gets installed and updated. The programs come from there and from `cache.nixos.org`. The script runs in `docker.io/library/buildpack-deps:curl`.

With `seed` the administrator runs that script once for all, in a user namespace that is nobody on the host, and everybody's programs come from that copy.

## Tested

With one user of namiOS 0.51, in the VM described in the [tested.md](tested.md), with a LUKS home, and from the seed with a subvolume home:

- the install at the first login; niri with its bar and wallpaper on the screen, typing in Ghostty; the services of the desktop, such as the portal; its own systemd and the session without failed units; the filtered bus for the desktop and its own for `sudo`;
- the lock screen with a wrong and the right password, checked by the host's homed;
- `nami apply`, `undo` and `os-update`; the next login in the newest version, one in a version named in `namios-system`; the desktop goes on during these changes; the home closed after logout;
- links that root in there made to the host's side of the home lead nowhere;
- no secrets key in the seed.

Not tested: a version that does not start, and what the login screen says then; the welcome; the pages of Settings; a real GPU; aarch64; two users of namiOS at once.
