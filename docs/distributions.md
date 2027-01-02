# An ordinary distribution as your system

Debian, Ubuntu, Arch Linux, Fedora with `dnf`, and others: the image of a distribution on a container registry, with a desktop from its own packages. Nothing in it is read-only, and its own package manager installs, updates and removes, with `sudo`, as on a computer of its own. Its own systemd is PID 1.

Type the name of its image into the installer, such as `debian:trixie` or `opensuse/leap:16.0`. Without a registry it looks on docker.io and quay.io. Such an image has no desktop, so your system starts with a terminal. Install the one you like with the package manager; the next login starts it. For instance:

| | |
|---|---|
| Debian | `sudo apt install task-gnome-desktop`, or `task-kde-desktop` |
| Ubuntu | `sudo apt install ubuntu-desktop-minimal` |
| Fedora | `sudo dnf install @gnome-desktop`, or `@kde-desktop` |
| Arch Linux | `sudo pacman -S gnome noto-fonts`, or `plasma-meta konsole dolphin noto-fonts` |
| openSUSE | `sudo zypper install patterns-gnome-gnome`, or `patterns-kde-kde_plasma` |
| Alpine | `sudo apk add sway foot font-noto` |

Or give the installer these packages, and they are there from the start. For AlmaLinux, whose own packages have no terminal for this, that is the only way: `@gnome-desktop`.

There is no image of Arch Linux for aarch64. What works there is Arch Linux ARM, another project, from the archive that [Linux Containers](https://images.linuxcontainers.org/) makes of it: `images.linuxcontainers.org/archlinux/current`. Other distributions from there work in the same way, as `images.linuxcontainers.org/DISTRIBUTION/RELEASE`.

It needs:

- `apt-get`, `dnf`, `pacman`, `zypper` or `apk`: [`/etc/desktop/linux/install`](../etc/desktop/linux/install) knows these, and adds what every system needs, such as `sudo`;
- a desktop for Wayland, which brings a file in `/usr/share/wayland-sessions`. The first one there starts.

## Live ISOs

A distribution without an image mostly has an ISO to try it from. The whole system is in there, with its desktop and its repositories. Three ways:

- its address, `https://DISTRIBUTION/LIVE.iso`. With `#` and its SHA-256 or SHA-512 after it, that is checked;
- download it in the live system, and take it with "From a file";
- a USB drive that has the ISO as a file, or that was made from it: also "From a file".

It must be a live one, for Wayland. One that only installs, such as Debian's netinst, has no system in it. Manjaro has its in several parts, which is not supported. The program that installs the distribution is in there too, and of no use here. So are its kernels.

## Where it is

| On the host | | In your system |
|---|---|---|
| `/home/NAME.host/system/linux/root` | your system | `/` |
| `/home/NAME.host/system/linux/usr` | its programs | `/usr` |
| `/home/NAME.host/system/linux/journal` | its log | `/var/log/journal` |
| `/home/NAME` | your real home | `/home/NAME`, `$HOME` |
| `/etc/containers/systemd/users/linux.container`, `/etc/desktop/linux` | start it; root's | not there |

There is no older version to go back to: an update changes the system itself, while it runs. If one breaks it, take another system on the login screen, or delete this one there and install it anew. Your files stay.

All of it is in your home. Users do not share any of it: each would have their own version of most packages after a few updates.

## What is different from a computer of its own

- The kernel, firmware, disks, network, firewall, clock, login screen and power management are the host's. A kernel installed in here never boots, and a program that needs a kernel module, such as VirtualBox, finds it only if the host has it. The services for them are off in here ([`src/init.rs`](../src/init.rs) has the list).
- `sudo` is root of your system, without a password.
- The desktop has the D-Bus of the host, `sudo` that of your system. So use `sudo` with `systemctl` and `loginctl` also to look at your system: without it, they ask the host. Ubuntu's `sudo` cannot be told so and has the host's too; `sudo systemctl` works there all the same.
- The host's homed checks the password of the lock screen, by `pam_systemd_home`. Without that in the distribution the lock screen does not open again. KDE's leaves a wrong password in the field: delete it before you type the next.
- Fedora's notices of crashed programs (ABRT) do not appear: the applet for them fails at each login, because it looks for polkit on the D-Bus of the host.

## Without systemd

That works as well, with less. OpenRC starts the services of the runlevel `default`, if the distribution has it, and your desktop starts beside them, with a D-Bus of its own. Its `libseat` must be able to talk to a logind, as those of Alpine and Void are; then it gets the screen and the keyboard from the host's.

There is no `pam_systemd_home` for Alpine, so its lock screen knows only a password of its own. Set one before you install one: `sudo passwd $USER`.

## Tested

With one user each, in the VM described in [tested.md](tested.md), with a fast network:

| | Desktop | Until it was there, the first time | In the home |
|---|---|---|---|
| Debian 13 | GNOME | 5 minutes | 4.1 GB |
| Ubuntu 26.04 | GNOME | 4 minutes | 2.9 GB |
| Fedora 45 | KDE Plasma | 2 to 3 minutes | 4.5 GB |
| Arch Linux | sway | 21 seconds | 1.2 GB |
| Alpine, without systemd | sway | 3 seconds | 335 MB |

For each: `sudo`; a program and a service from its package manager, which are there at the next login too; an update of all packages; sound; typing in a terminal; the home closed after logout; deleting it. Root in there found no passwords and no other home of the host. On all but Alpine, its own systemd had no failed unit, except for ABRT's applet on Fedora, and the lock screen took the right password and not a wrong one.

Only the installation by the installer, and that its desktop comes at this login and the next: GNOME and KDE Plasma of Debian 13, Ubuntu 26.04, Fedora 45, Arch Linux, CachyOS, Kali and openSUSE Tumbleweed; GNOME of AlmaLinux 10; Xfce of Kali; Cinnamon of Linux Mint 27. And of these live ISOs: Ubuntu 26.04, Debian 13 with GNOME, Pop!_OS 24.04, Linux Mint 27 and openSUSE Tumbleweed with KDE.

Not tested: aarch64, or a real screen and GPU.
