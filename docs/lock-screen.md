# Lock screen

The host's systemd-homed checks the password, asked by `pam_systemd_home` in your system. Nothing in there reads a password file.

- swaylock: nothing to do. Your system turns on `with-systemd-homed` of its `authselect` at the start.
- GNOME: only with a GDM daemon on the system bus, even where GDM is not the login screen. On the host, once:

      sudo ./base/gnome-lock.sh

  It builds GDM alone from the packages of NixOS, 484 MB, and runs it as a container of root, without its login screen. In `/etc` that is `containers/systemd/gdm.container`, `containers/systemd/users/desktop.container.d/gdm.conf`, `dbus-1/system.d/gdm.conf` and `desktop/images/gdm`. It has no passwd or shadow file of the host, but it sees all processes and runs without SELinux separation. After it, every desktop needs `/run/gdm/dbus`, sway too: if that container has never started since boot, none does.

One wrong password in swaylock counts as two and takes about 9 seconds. homed refuses after 30 tries in a minute, and is open again a minute later.

Your home stays open while the screen is locked. It closes after you log out; what that means depends on its kind, see [homes.md](homes.md).

## GNOME's lock screen without a field for the password

GNOME 51 cancels its first call to GDM each time you want to unlock. GDM answers, and closes the connection at once; if the answer gets lost, no field appears and keys do nothing. That is a bug of GNOME and GDM, for sessions that GDM did not start, as here. On a busy machine it is common: 22 of 30 times with every CPU in use, never in 30 on an idle one.

So this GDM has a fix: `base/gdm/gdm-flush.c`, 14 lines. GDM then sends each answer before it goes on. It changes nothing about the password. With it, 30 of 30 times had a field on the same busy machine.

If a lock screen has no field all the same: Esc and Enter, more than once. Or log in on a text console and run `loginctl unlock-session ID`, with the ID from `loginctl`.
