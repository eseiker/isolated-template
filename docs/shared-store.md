# One store for all users of NixOS, or of namiOS

The programs of [NixOS](NixOS.md) and [namiOS](namiOS.md) are in `/nix/store`, 4 to 7 GB. The host can keep one for all users of NixOS and one for all of namiOS. Then each encrypted home has only what differs: what its user installed, their settings and their updates.

As root of the host:

| | |
|---|---|
| `desktop share nixos` | make it, or update it. It only grows |
| `desktop share nixos prune` | update it, and keep only what it needs itself |
| `desktop share nixos force` | update it, and do not wait for users who have not moved |

The same with `namios`, whose updates need 7 GB of free space while they are made. Homes that share the disk give back what they can first ([homes.md](homes.md)). `desktop` is `/etc/desktop/desktop`. The store is in `/var/lib/nixos`, not encrypted: it has the programs that everybody starts with, nothing of a user.

It is for who installs their system after that. A system that is all in its home stays as it is.

## Updates

Users update their own system as usual; what is new is then in their home. When the host updates the shared store, that goes from the homes again. Users may stay logged in meanwhile: each time makes a new store beside the old one, with the files that did not change shared between the two, and users get it at their next login.

After a prune, a user's next login first brings home what their system still needs of the old store. Until all have done it, the old store stays, and `share` says `Not moved yet: NAME`. So somebody who never logs in holds an old store.

`force` ends that. Their login then says that the host no longer has what their system needs. A new one, with the old settings kept, on a text console (Ctrl+Alt+F3):

    mv ~/nixos ~/nixos.old

The next login asks again which system to install. The settings are in `~/nixos.old/root/etc/nixos`, or `~/namios.old/root/etc/nami`. To delete the rest later: `podman unshare rm -rf ~/nixos.old`.

## How it works

`/nix/store` of a system is an overlay: the shared store below, and `/home/NAME.host/nixos/store` above it. At a login the host mounts the shared store for that user with an ID map, read-only, at `/run/desktop/UID`: to their system it looks as if its own root had made it. So Nix and nami treat it as any other store. Collecting garbage hides a program of the shared store from that user only, and frees nothing.

NixOS and namiOS have a store each, as they have almost nothing in common: they follow different releases of nixpkgs, and the name of a program in the store depends on everything that it was built from.

## Tested

With one user, in the VM described in [tested.md](tested.md), on an encrypted home that shares the disk:

| | NixOS | namiOS |
|---|---|---|
| The shared store | 4.8 GB, 2 to 3 minutes | 7.0 GB, about 2 minutes |
| The first login, until the desktop is there | 9 seconds | 24 seconds |
| The home after it | 23 MB | 190 MB |

- For both: updates by the user on top of it, their garbage collector, a prune with the user logged in, the move at the next login, the old store deleted after it.
- For NixOS: an update of the host with the user logged in; `force`, the message at the login, and a new system with the old settings.
- For namiOS that update failed, as the disk was full: the open home had taken most of it. `share` makes homes give space back since then; that has not run again.

Not tested: two users of one store at once, a home as a btrfs subvolume, aarch64.
