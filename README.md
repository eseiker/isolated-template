# Your own system per user, on a small bootc base

The base image keeps the kernel, systemd, podman and a login screen. Each user has their whole system, desktop included, in their own home: a stock bootc image, such as Fedora Silverblue, installed there at the first login. It runs as a rootless container, by their own `systemd --user`, directly on the screen, and the real `bootc` in it updates it. Nobody builds an image for that.

It is for a stock `fedora-bootc:45`. All that is added runs in containers, or is a file in `/etc`: the login screen (greetd, gtkgreet, cage), the unit that starts a user's system, the sound beside each desktop, cockpit, and on request GNOME's lock screen. Homes are those of systemd-homed. Nothing is added to `/usr`: no RPM, no layer. NixOS, namiOS and ordinary distributions, such as Debian or Arch Linux, work too, instead of a bootc image.

A NixOS can be the host too: [docs/NixOS-host.md](docs/NixOS-host.md).

Only for users of systemd-homed. Those of `useradd` do not work here.

## Install the base

On the host:

    sudo podman run --rm --security-opt label=disable -v /etc:/host/etc ghcr.io/eseiker/isolated-template:host
    sudo /etc/desktop/desktop setup

Then restart.

The first line puts the files of [`etc`](etc) into `/etc`, and one program, `/etc/desktop/desktop`. That does the rest, and says what it can do when you start it without a command. `setup` fetches the containers of the host:

- the login screen, `localhost/greetd`: Fedora 45 with greetd, gtkgreet, cage, zenity and xdg-dbus-proxy, 1.1 GB. It is a part of the host in a container, not something kept apart: privileged, and it sees all processes and devices of the host, as greetd from an RPM would. The homes are not in it.
- the sound, `/var/lib/desktop/sound`, 540 MB: [docs/sound.md](docs/sound.md).
- cockpit, `localhost/cockpit`, 146 MB: http://127.0.0.1:9090, for this machine only.

For who needs it: GNOME's [lock screen](docs/lock-screen.md), one store for all users of [NixOS](docs/NixOS.md) or [namiOS](docs/namiOS.md), displays on USB-C on [Macs](docs/macs.md), and [one Mesa for all](docs/mesa.md) on Macs with Aurora's kernel.

## Make it yours

This is a template: make your own repository from it, and change it there. GitHub Actions then builds your containers, for x86_64 and aarch64, as `ghcr.io/YOU/YOUR-REPOSITORY`. Make that package public once, in its settings on GitHub, and use its name in the first command above. Hosts get their updates from there.

| | |
|---|---|
| [`etc/desktop/systems`](etc/desktop/systems) | what the first login offers |
| [`etc/desktop/bus`](etc/desktop/bus) | what the desktops reach on the system bus of the host |
| [`etc/containers/systemd`](etc/containers/systemd) | how the containers start |
| [`containers`](containers) | what they are made from |
| [`src`](src) | the program |

An update writes over the files in `/etc` that come from here. For a change on one host only, use drop-ins, such as `/etc/containers/systemd/greetd.container.d/mine.conf`.

## Add a user

    sudo /etc/desktop/desktop user NAME

That is an encrypted home, which shares the free space of the disk with the others. It needs systemd 262.3: [docs/homes.md](docs/homes.md). To let them become root of the host: `sudo homectl update NAME --member-of=wheel`.

Then they log in on the login screen. The first login asks which system they want, and installs it into the home. In the test, with a fast network, that took about a minute; Silverblue took 5.8 GB and Fedora Sway Atomic 5.2 GB. Leave room for two versions, and for Flatpaks.

## Another system

On the login screen, choose `desktop choose` instead of `desktop login`, then log in as usual. The question comes back, with the systems that you have:

- Choose one that you do not have, and it is installed beside the one in use, and starts. Your files are the same in all of them. `/etc`, `/var` and the programs belong to each.
- Choose one that you have, and it starts, as you left it, without a download. Later logins start it too.
- "Delete" removes one, for good, with its `/etc` and `/var`.

There is one of each kind: a bootc image, an ordinary distribution, NixOS, namiOS. From one bootc image to another, use `sudo bootc switch` in the desktop, or delete the one you have first. Each takes 5 to 8 GB. This works too when your system no longer starts.

## Another image

The question also takes the name of any other image. A bootc image must have a desktop. To that of an ordinary distribution add the packages of one, as in `docker.io/library/debian:trixie task-gnome-desktop`: [docs/distributions.md](docs/distributions.md). It starts the first session in the image's `/usr/share/wayland-sessions`, GNOME's classic one left out. For another one, write your own `session.service`, after the example of `/etc/desktop/session.service` on the host, into `~/.config/systemd/user` in your desktop.

A new kind of image needs an administrator once, on the host:

    sudo /etc/desktop/desktop labels IMAGE

An image can have files with SELinux labels that the host's policy does not know, and only real root may write those. This adds their names to the policy, for files only. The images that the first login offers have theirs already; CentOS's bootc image has 19 more. If it is missing, the install or the update stops with "Invalid argument".

## Update the host

    sudo bootc upgrade

The containers of the host come along: when bootc has a new version ready, `desktop-update.service` fetches the newest ones too, in the background. You restart when it suits you; then all of them are new. Until then everything goes on as it was. The same happens with bootc's own timer, and once a week without a new version of the host. If the machine restarts in between, the host is new and the containers follow one restart later.

    systemctl status desktop-update       # is it done?
    sudo /etc/desktop/desktop update      # now, without a new version of the host
    sudo /etc/desktop/desktop back        # the containers from before; then restart

`bootc rollback` takes only the host back, `desktop back` only the containers and the files in `/etc` that came with them.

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
