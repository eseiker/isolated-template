# One store for all users of a system

A system takes 4 to 12 GB in each encrypted home. The host can keep a store for all users of [NixOS](NixOS.md), one for all of [namiOS](namiOS.md), and one for each bootc image. Then a home has only what differs: what its user installed, their settings and their updates. What these stores have in common is on the disk once.

That is most of it for images that come from each other, such as those of Universal Blue: Silverblue, silverblue-main, Bluefin, Bluefin DX and Bazzite GNOME are 41.5 GB one by one, and 20.4 GB in such stores. An [ordinary distribution](distributions.md) cannot be shared.

As root of the host:

| | |
|---|---|
| `desktop share nixos` | make it, or update it. It only grows |
| `desktop share nixos prune` | update it, and keep only what it needs itself |
| `desktop share nixos force` | update it, and do not wait for users who have not moved |

The same with `nixos-unstable`, or another channel of NixOS, with `namios`, whose updates need 7 GB of free space while they are made, and with the name of a bootc image, such as `ghcr.io/ublue-os/bluefin:stable`. Homes that share the disk give back what they can first ([homes.md](homes.md)). `desktop` is `/etc/desktop/desktop`. A store is in `/var/lib`, under that name, not encrypted: it has the programs that everybody starts with, nothing of a user.

The stores of NixOS have sway. Another desktop is downloaded into the home.

It is for who installs their system after that. A system that is all in its home stays as it is.

## Updates

Users update their own system as usual; what is new is then in their home. When the host updates the shared store, that goes from the homes again. Users may stay logged in meanwhile: each time makes a new store beside the old one, with the files that did not change shared between the two, and users get it at their next login.

After a prune, a user's next login first brings home what their system still needs of the old store. Until all have done it, the old store stays, and `share` says `Not moved yet: NAME`. So somebody who never logs in holds an old store.

`force` ends that. Their login then says that the host no longer has what their system needs. A new one, with the old settings kept, on a text console (Ctrl+Alt+F3):

    mv ~/system/nixos ~/nixos.old      # or namios, or sysroot

Then log in, and the question comes: install it again. The settings are in `~/nixos.old/root/etc/nixos`, `~/namios.old/root/etc/nami`, or `~/sysroot.old/own/ostree/deploy/default/deploy/*/etc`. To delete the rest later: `podman unshare rm -rf ~/nixos.old`.

## How it works

`/nix/store` of NixOS and namiOS is an overlay: the shared store below, and `/home/NAME.host/system/nixos/store` above it. At a login the host mounts the shared store for that user with an ID map, read-only, at `/run/desktop/UID`: to their system it looks as if its own root had made it. So Nix and nami treat it as any other store. Collecting garbage hides a program of the shared store from that user only, and frees nothing.

Each channel of NixOS has a store, and namiOS too: each keeps its own list of what is in it, and is updated and pruned by itself. When `share` has made one, it turns the files that are also in the others into hard links (`hardlink`). So they take room once, on the disk and in memory, and stay until the last store that has them goes.

How much that is depends on the channel. nami's packages come from `nixos-unstable`, so NixOS unstable and namiOS have 2.4 GB in common if both are of the same day; update them together. With `nixos`, which is 26.11, it is little: the name of a program in the store depends on everything that it was built from, and only files that happen to be equal are joined.

For a bootc image the store is an ostree repository, `/sysroot/ostree/repo`, and the whole `/sysroot` in the desktop is an overlay on top of it. A new version is made of links to the files of the repository, and for those this overlay copies only the owner and the labels into the home, not what is in the files (`metacopy`). `bootc upgrade`, `switch` and `rollback` in the desktop work as without it: they download what the repository lacks, into the home. So after a `bootc switch` to another image, the files that only that one has are in the home, also if the host shares it.

ostree gives each file its checksum as its name, so those that two images have in common are links to one file, whatever layers the images are made of.

## Tested

With one user, in the VM described in [tested.md](tested.md), on an encrypted home that shares the disk:

| | NixOS | namiOS | bootc (Fedora Sway Atomic) |
|---|---|---|---|
| The shared store | 4.8 GB, 2 to 3 minutes | 7.0 GB, about 2 minutes | 5.1 GB, 1 minute |
| The first login, until the desktop is there | 9 seconds | 24 seconds | 27 seconds |
| The home after it | 23 MB | 190 MB | 233 MB |

- For NixOS and namiOS: updates by the user on top of it, their garbage collector, a prune with the user logged in, the move at the next login, the old store deleted after it; an update of the host with the user logged in.
- For NixOS: `force`, the message at the login, and a new system with the old settings.
- For bootc: `bootc upgrade`, `rollback` and `switch` in the desktop, with the changes in `/etc` and `/var` kept; an update of the host and a prune with the user logged in, each with the move at the next login, and `ostree fsck` of the whole repository after it; the system deleted. With Silverblue shared as well, 5.7 GB by itself, both stores took 6.2 GB.

And with two users, one of NixOS unstable and one of namiOS, on stores of the same day: 4.6 GB and 6.7 GB, 8.9 GB on the disk together instead of 11.3. Making them took 79 and 109 seconds. The host updated the one and pruned the other while the user of namiOS was logged in, and both moved to the new ones at their next login. `nix-store --verify --check-contents` found nothing changed at any point, also after the store of namiOS was deleted.

Not tested: two users of one store at once, a home as a btrfs subvolume, aarch64; for bootc, `force`, and the login to an image of Universal Blue on a store.
