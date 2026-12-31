# Your own system per user, on a small bootc base

The base image keeps the kernel, systemd, podman and a login screen. Each user has their whole system, desktop included, in their own home: a stock bootc image, such as Fedora Silverblue, installed there at the first login. It runs as a rootless container, by their own `systemd --user`, directly on the screen, and the real `bootc` in it updates it. Nobody builds an image for that.

It is for a stock `fedora-bootc:45`. The login screen (greetd, gtkgreet, cage) as a container of root; the one container unit for everybody; homes by systemd-homed; the sound as a container beside each desktop; cockpit; optionally GNOME's lock screen, and NixOS or namiOS for those who want it. Nothing is added to `/usr`: no RPM, no layer.

Only for users of systemd-homed. Those of `useradd` do not work here.

## Install the base

    sudo ./base/setup.sh

It says `+` before each step and stops at the first one that fails. Then restart.

The first step builds three containers of the host:

- the login screen, `localhost/greetd`: Fedora 45 with greetd, gtkgreet, cage and xdg-dbus-proxy, 1.1 GB. It is a part of the host in a container, not something kept apart: privileged, and it sees all processes and devices of the host, as greetd from an RPM would. The homes are not in it.
- the sound, `/var/lib/desktop/sound`, 540 MB: [docs/sound.md](docs/sound.md).
- cockpit, `localhost/cockpit`, 146 MB: http://127.0.0.1:9090, for this machine only.

What else there is, each for those who need it:

| | |
|---|---|
| `sudo ./base/gnome-lock.sh` | the lock screen of GNOME: [docs/lock-screen.md](docs/lock-screen.md) |
| `sudo ./base/nixos.sh` | NixOS as a user's system: [docs/NixOS.md](docs/NixOS.md) |
| `sudo ./base/namios.sh` | namiOS as a user's system: [docs/namiOS.md](docs/namiOS.md) |
| `sudo ./base/fairydust.sh` | displays on USB-C, on Macs: [docs/macs.md](docs/macs.md) |

## Make it yours

This is a template: make your own repository from it, and change it there.

| | |
|---|---|
| `base/desktop/image` | the system of who has not chosen one |
| `base/greetd`, `sound`, `cockpit`, `gdm`, `fairydust` | what the containers of the host are made from |
| `base/desktop/bus` | what the desktops reach on the system bus of the host |
| `base/desktop.container` | how a user's system starts |

Then run `setup.sh` again on the host. It writes over what it installed before; homes and users stay.

## Add a user

    sudo ./base/homed-user.sh NAME

That is an encrypted home, which shares the free space of the disk with the others. It needs systemd 262.3. This and the other kind: [docs/homes.md](docs/homes.md).

To let them become root of the host: `sudo homectl update NAME --member-of=wheel`.

Then they log in on the login screen. That is all for Fedora Silverblue, the default in `/etc/desktop/image`.

The first login downloads the system and installs it into the home. In the test, with a fast network, that took about a minute; Silverblue took 5.8 GB and Fedora Sway Atomic 5.2 GB. Leave room for two versions, and for Flatpaks.

## Another image

Before the first login, on a text console (Ctrl+Alt+F3):

    mkdir -p ~/.config/desktop
    echo quay.io/fedora-ostree-desktops/sway-atomic:45 > ~/.config/desktop/image

The words `nixos` and `namios` instead of an image: see [NixOS.md](docs/NixOS.md) and [namiOS.md](docs/namiOS.md).

Later: `bootc switch`. It must be a bootc image with a desktop; an ordinary container image does not work. It starts the first session in the image's `/usr/share/wayland-sessions`, GNOME's classic one left out. For another one, write your own `session.service`, after the example of `/etc/desktop/session.service` on the host, into `~/.config/systemd/user` in your desktop.

A new kind of image needs an administrator once, on the host:

    sudo bash /etc/desktop/labels IMAGE

An image can have files with SELinux labels that the host's policy does not know, and only real root may write those. This adds their names to the policy, for files only. `setup.sh` did it for the default image, which brings the same for Sway Atomic; CentOS's bootc image has 19 more. If it is missing, the install or the update stops with "Invalid argument".

## Update the host

    sudo bootc upgrade

The containers of the host come along: when bootc has a new version ready, `desktop-update.service` builds them anew too, in the background. You restart when it suits you; then all of them are new. Until then everything goes on as it was. The same happens with bootc's own timer, and once a week without a new version of the host. If the machine restarts in between, the host is new and the containers follow one restart later.

    systemctl status desktop-update       # is it done?
    sudo /etc/desktop/update              # now, without a new version of the host
    sudo /etc/desktop/update back         # the containers from before; then restart

`bootc rollback` takes only the host back, `update back` only the containers.

What the containers are made from is in `/etc/desktop/images`. `setup.sh` writes it.

## Update and roll back your system

In a terminal of your desktop:

    sudo bootc status
    sudo bootc upgrade
    sudo bootc switch IMAGE
    sudo bootc rollback

Each change applies at your next login. `/usr` comes from the image and is read-only. `/etc` and `/var` are yours and stay; changes of a new image to `/etc` arrive too, except in files that you changed.

An update is finished while you log out. If the session crashes, or the machine loses power, it is lost, and you run `sudo bootc upgrade` again.

Programs in your desktop talk to the system bus of the host, through a filter. They reach what a desktop needs: the login and the screen (logind), your home, password dialogs, networks, disks, bluetooth and the battery. They can read the host's name, language and time, not set them. Of the host's systemd there is what `run0` needs; `systemctl` cannot change its units or list them. The rest is not there, also with `sudo`: rpm-ostree, fwupd. So GNOME Software cannot manage the host, and `rpm-ostree` does not work: use `bootc`. The list is `/etc/desktop/bus` on the host, root's; a change applies at the next login.

Flatpak works as usual: `flatpak install --user ...`.

`podman` works in your desktop too, with its own images, apart from the host's. Only images with files of the user ID 65534, such as busybox, do not: that ID does not exist in your system.

## Root of the host

| In a terminal of your desktop | |
|---|---|
| `sudo COMMAND` | root of your system, without a password. On the host it is nobody |
| `run0 COMMAND` | root of the host, with your password in a dialog, each time |
| `ssh localhost` | your own shell on the host, with your password |
| `ssh -t localhost sudo COMMAND` | root of the host, with your password twice |
| cockpit, in a browser | root of the host by "Administrative access" |

Only for members of `wheel`. How it works, and what programs in your desktop can reach: [docs/host-root.md](docs/host-root.md).

What was tested, and what not: [docs/tested.md](docs/tested.md).

## License

[0BSD](LICENSE): do what you like with it, without naming anybody.
