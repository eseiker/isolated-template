# NixOS as your system

Instead of a bootc image: a real NixOS, with its own systemd as PID 1, which `nixos-rebuild` manages. An administrator installs the base for it once, in one of three ways:

| | `nixos.sh` | `nixos.sh seed` | `nixos.sh overlay` |
|---|---|---|---|
| First login | downloads all, about 3 minutes | copies the host's: about 30 seconds on btrfs; 75 with a LUKS home | uses the host's, about 20 seconds |
| Each home has | all of it, about 4.7 GB | all of it: 3.9 GB, on btrfs only 42 MB of that its own at first | what differs from the host's store: about 190 MB at first |
| Shared until | | you update: new programs are your own | the store is pruned and you have moved |
| The host has | nothing | one NixOS, `/var/lib/nixos/seed`: 4.4 GB on btrfs, made in 2 minutes | the shared store, `/var/lib/nixos`: 5.1 GB, twice while an old one is still needed, less what both have |
| Upkeep | none | none; a newer one if you like | an administrator updates and prunes the store |
| Nix | as usual | as usual | an experimental feature, `local-overlay-store` |

On btrfs with subvolume homes, use the seed; the overlay is for homes that cannot share blocks. With LUKS homes the seed works too, but each copy is a full one, 4.8 GB, and only saves the download.

What a home has of its own grows with updates: from 68 MB to 318 MB after one of the channel, 273 MB after collecting garbage.

For example: `sudo ./base/nixos.sh seed`. For a newer seed, `sudo /etc/desktop/nixos/seed`, while nobody has a first login. It can also be deleted: homes that came from it do not need it.

Choose the overlay before anybody has a NixOS: the other two do not become one, nor the other way round.

Then each user who wants it, before the first login, on a text console (Ctrl+Alt+F3):

    mkdir -p ~/.config/desktop
    echo nixos > ~/.config/desktop/image

The others keep their bootc images.

## Where NixOS is

| On the host | | In your NixOS |
|---|---|---|
| `/home/NAME.host/nixos/root` | your system | `/` |
| `/home/NAME.host/nixos/journal` | its log | `/var/log/journal` |
| `/home/NAME.host/nixos/store`, `db` | overlay: your own part of the store, and Nix's list | `/nix/upper`, `/nix/var/nix/db` |
| `/home/NAME.host/nixos/shared` | overlay: link to the shared store that you use | `/nix/lower` |
| `/home/NAME` | your real home | `/home/NAME`, `$HOME` |
| `/etc/containers/systemd/users/nixos.container`, `/etc/desktop/nixos` | start it; root's | not there |

NixOS sees what is in these directories, never `/home/NAME.host/nixos` itself. So a link made in there, also by its root, cannot lead the host anywhere else at the next login. It can keep your own NixOS from starting.

## Update and roll back NixOS

`/etc/nixos/configuration.nix` is yours, and starts with sway. `/etc/nixos/desktop.nix` makes it fit this machine: keep its import. In a terminal of your desktop:

    sudo nixos-rebuild switch
    sudo nixos-rebuild boot
    sudo nixos-rebuild switch --rollback
    sudo nix-channel --update
    sudo nix-collect-garbage -d

`switch` changes the running system, and your desktop goes on; `boot` applies at the next login. The channel is yours to update: nobody else does it, also not in the overlay layout.

## What is different from the bootc systems

- `sudo` is root of your NixOS, without a password, as there. For units of its own systemd say `sudo systemctl`: without `sudo` it asks the host's, through the filter.
- Its firewall is off: the network is the host's, and so is the firewall.
- You trust `docker.io/nixos/nix`, which installs it, and `cache.nixos.org`, where the programs come from. With the seed or the overlay, the host's root chooses what you start with, as for everything else on the host. It makes the seed in a user namespace that is nobody on the host.
- The lock screen is swaylock, with the host's homed. NixOS starts no `swayidle` by itself, so nothing locks until you set that up.

## Tested

With one user of NixOS 26.11, in the VM described in the [tested.md](tested.md):

- all three ways: the install at the first login; sway on the screen, typing in a terminal; its own systemd without failed units; the filtered bus for the desktop and its own for `sudo`; swaylock with a wrong and the right password; `nixos-rebuild` with `switch`, `boot` and `--rollback`, the desktop going on; a build in Nix's sandbox; the home closed after logout. In the overlay layout one empty file per user stays outside, in `/var/lib/nixos/users`;
- `nixos.sh`, and the seed: a user of Fedora Sway Atomic beside it, who notices nothing;
- the seed, with a subvolume home and with a LUKS home: an update of the channel, the garbage collector, then the seed deleted, and `nix-store --verify --check-contents`;
- `overlay`: an update of the shared store under a logged-in user; two prunes, the move at the next login, a rollback to a generation from before it, the garbage collector, and `nix-store --verify --check-contents` after each; the old store gone once nobody needed it.

Not tested: GNOME or another desktop than sway, aarch64, two users of NixOS at once, cockpit in it, `overlay` with subvolume homes.

## The shared store

Only for `overlay`, as root of the host:

| | |
|---|---|
| `/etc/desktop/nixos/lower` | update it. It only grows |
| `/etc/desktop/nixos/lower prune` | update it, and keep only what it needs itself |
| `/etc/desktop/nixos/lower force` | update it, and do not wait for users who have not moved |

It took one to two minutes in the test. Users may stay logged in: each time makes a new store beside the old one, and they get it at their next login. What is in the shared store then goes from their own part.

After a prune, a user's next login first brings home what their system still needs of the old store; that login took 27 seconds instead of 6. Until all have done it, the old store stays, and `lower` says `Not moved yet: NAME`. So somebody who never logs in holds an old store.

`force` ends that. Their login screen then says that the host no longer has what their NixOS needs. A new one, with the old settings kept, on a text console:

    mv ~/nixos ~/nixos.old

The next login installs it. The settings are in `~/nixos.old/root/etc/nixos`. To delete the rest later: `podman unshare rm -rf ~/nixos.old`.

After a prune, a user's own part grows until they rebuild and collect garbage: 84 MB, then 681 MB, then 91 MB in the test.

