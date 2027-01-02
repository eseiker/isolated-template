# Tested

In an x86_64 VM, SELinux enforcing, with a user of Fedora Sway Atomic 45 and one of Silverblue 45, both stock images:

- both: the install at the first login; `/etc` and `/var` kept; `bootc status` and `upgrade`; `sudo`; typing in a terminal; the sandbox of Flatpak and the document portal; locking, with a wrong and the right password; `ssh localhost`, with `sudo` and `run0` there; the home closed after logout, with nothing of theirs outside; neither reads the other's; the login screen by itself after a restart;
- the filter, both: logind, homed, polkit and UDisks2 answer, `nmcli` shows the network; rpm-ostree, fwupd, sysupdate and oomd do not, nor with `sudo`; the host's name can be read and not set;
- sway: an update, the rollback, a switch to another tag and to one that does not exist; an application from Flathub (mpv); a text console and back; power off;
- GNOME: `podman run` in the desktop, with a network; GNOME Software leaves the rpm-ostree of the host alone; the lock screen, idle and busy, with a stock GDM and with the fix.
- both, in wheel: `run0` in the desktop is root of the host after one password; a second one right after asks again, and so does another program; polkit kept no password for units; units of the host cannot be stopped, restarted, killed, masked or listed, also not with `sudo`. A password dialog through the filter. The real bus of the host is nowhere in the desktop: every socket in it was compared, and its mounts;
- with the GDM of `desktop gnome-lock`: six locks in a row on a busy machine all asked for the password.

The users' containers in their SELinux types, enforcing: the list above again with both images, in the same way, and with the sound; NixOS, namiOS and Debian 13 as a user's system; NixOS as the host. What was still refused, and harmless: systemd loading eBPF programs, by which it would limit devices and networks of units. Not in these types: gamepads, bluetooth sound, cameras, a real GPU.

All of these with LUKS homes of a fixed size, ext4 inside. With a home that shares the disk, and systemd 262.3: Fedora Sway Atomic, the same as for the subvolume home below; and three homes on a disk of 12 GiB, without a desktop, on ext4 and on btrfs: opened together, one filled to 7 GiB, emptied for the others, the disk filled by the host, then all files compared. NixOS and namiOS ran in such homes too, each with one user.

With a subvolume home, Fedora Sway Atomic only, and with the shell scripts that this program replaced: the install, typing, `sudo`, a text console, locking, cockpit, Flatpak with mpv, the update, rollback and switches, power off, the home closed after logout. That only root gets to a home was checked open and closed: not the user ID `nobody`, not the user past homed, not another user, nor root of anybody's desktop.

The host: a real `bootc upgrade` with a user logged in. The new containers came while the desktop went on, and were in use after the restart; the same after a restart in the middle of it; `desktop back`.

Cockpit, by its protocol, not in a browser: two users at once and a wrong password.

Sound, on the sound card of the VM, whose output was recorded and the tones in it measured: PipeWire's own programs, PulseAudio's and mpv from Flathub, on Fedora Sway Atomic; the card taken away and back; PipeWire killed; the volume kept over a logout. On Silverblue, NixOS and namiOS one tone each.

fairydust: only with the kernel of Fedora Asahi's `base-atomic:45` in an emulated machine, no Mac, and with the container's files as the whole system. Its module goes in and the kernel's `tps6598x` runs on it; without one that fits, or with a broken one, the kernel's own is back.

One Mesa for all desktops: in the VM, with AlmaLinux's Mesa and no GPU, so that the processor draws. The login screen, GNOME of Silverblue and of Debian 13, and sway of NixOS had it loaded, and not their own; on Debian also GLX, EGL and a Vulkan window on Wayland; on Silverblue and Debian a GNOME application from Flathub. Without it, each had its own again. Debian could still reinstall its Mesa. Aurora's Mesa itself was loaded on aarch64 only in containers of Fedora 45, Debian 13, Ubuntu 26.04, openSUSE Tumbleweed and NixOS 26.11, without its GPU driver in use.

On a Mac with an M2 Pro and Aurora's kernel, a container of Debian 13 with Aurora's Mesa from the host drew with the GPU, by OpenGL and Vulkan, and with its own only with the processor. A whole desktop there is still to come.

Another system on the login screen, one user: from Fedora Sway Atomic to NixOS, back without a download and with `/etc` as it was, to NixOS again while Fedora could not start, both deleted, a new Fedora. Then 20 logouts of NixOS and 9 of Fedora, each closed the home. Not with namiOS, nor from one bootc image to another.

[NixOS as the host](NixOS-host.md), nixpkgs of 2026-12-26 with systemd 262.2 and nixos-selinux 0.3.0, permissive at the first boot and enforcing after it: a switch of the configuration, which kept the IDs of the users; one user with Silverblue and one with Fedora Sway Atomic, both in LUKS homes of a fixed size; typing, `sudo`, `bootc upgrade`, `switch` and `rollback`, swaylock with a wrong and the right password, one tone of sound, logout. Nothing that matters was refused. Both systems were installed from the live system. Not done there: homes that share the disk, `run0`, NixOS and the other systems for users, Flatpak, a stable release of NixOS, aarch64.

The live system and its installer, by keyboard: bootc images, ordinary images, packages typed after an image, ISOs from an address and from a USB drive; Hangul in the live system, and Firefox on the web. It saw `Downloads` and no other file, and the host did nothing for it but its four requests. Several systems of one user: started by name, renamed, deleted, all of them too, with the files of the home kept; back without a choice; a wrong password; the login screen's power off. Of bootc images with a desktop, in this way: Silverblue, Kinoite, Fedora COSMIC and Sway Atomic, AlmaLinux Atomic with GNOME and KDE, Aurora, Bluefin and Bazzite with GNOME and KDE. Their desktop came at this login and the next; no more was looked at.

NixOS, namiOS and the ordinary distributions: see [NixOS.md](NixOS.md), [namiOS.md](namiOS.md), [distributions.md](distributions.md) and [shared-store.md](shared-store.md).

Not tested: a desktop on a real GPU, on aarch64, a Mac or a PS5. Sound on a real card, Hangul, suspend, bluetooth, removable disks, more than one screen. A password change. Two desktops at once in homes that share the disk; a power cut there. `desktop setup` on `base-atomic:45`, fairydust's container started by podman there, and a display through it. The updates on a host with composefs, and a new Fedora version. A desktop on EL.

One thing of GNOME Shell 51, which it also does without all this: a window that opens by itself while the overview is open, as after login, looks active when the overview closes, but gets no keys. Start the program from the overview, or after closing it.
