# An ordinary distribution as your system

Debian, Ubuntu, Arch Linux, Fedora with `dnf`, and others: the image of a distribution on a container registry, with a desktop from its own packages. Nothing in it is read-only, and its own package manager installs, updates and removes, with `sudo`, as on a computer of its own. Its own systemd is PID 1.

The first login offers some. Each is a line in [`/etc/desktop/systems`](../etc/desktop/systems): a name, a tab, the image, and the packages to add to it.

    Debian (GNOME)	docker.io/library/debian:trixie task-gnome-desktop

The question at the first login takes such an image with packages too. It needs:

- `apt-get`, `dnf`, `pacman` or `apk`: [`/etc/desktop/linux/install`](../etc/desktop/linux/install) knows these, and adds what every system needs, such as `sudo`;
- a desktop for Wayland, which brings a file in `/usr/share/wayland-sessions`. The first one there starts.

## Where it is

| On the host | | In your system |
|---|---|---|
| `/home/NAME.host/linux/root` | your system | `/` |
| `/home/NAME.host/linux/usr` | its programs | `/usr` |
| `/home/NAME.host/linux/journal` | its log | `/var/log/journal` |
| `/home/NAME` | your real home | `/home/NAME`, `$HOME` |
| `/etc/containers/systemd/users/linux.container`, `/etc/desktop/linux` | start it; root's | not there |

There is no older version to go back to: an update changes the system itself, while it runs. If one breaks it, log in with `desktop choose` and take another system, or delete this one and install it anew. Your files stay.

All of it is in your home. Users do not share any of it: each would have their own version of most packages after a few updates.

## What is different from a computer of its own

- The kernel, firmware, disks, network, firewall, clock, login screen and power management are the host's. The services for them are off in here ([`src/init.rs`](../src/init.rs) has the list).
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

Not tested: aarch64, or a real screen and GPU.
