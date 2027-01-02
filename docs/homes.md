# Homes

## Where things are

| On the host | | In your system |
|---|---|---|
| `/home/NAME.home`, or `/home/.homes/NAME.homedir` | the closed home: an encrypted file, or a btrfs subvolume | not there |
| `/home/NAME.host` | opens at login; `$HOME` on the host | not there |
| `/home/NAME.host/systems/NUMBER` | each of your systems, and its name | not there |
| `/home/NAME.host/system` | link to the one in use | not there |
| `/home/NAME.host/system/sysroot` | that system, if it is a bootc image: all its versions, with its `/etc` and `/var` | `/sysroot` |
| `/var/lib/desktop/names` | what your systems are called, for the login screen. Not encrypted | not there |
| `/home/NAME` | link to `/home/NAME.host/home`: your real home | `/home/NAME`, `$HOME` |
| `/etc/containers/systemd/users/desktop.container`, `/etc/desktop` | start your system; root's | not there, but for the program itself |

So a file of yours has the same path inside and outside, and what decides how your system starts is out of its reach.

## LUKS or a btrfs subvolume

Two kinds, chosen for each user when they are added:

    sudo /etc/desktop/desktop user NAME
    sudo /etc/desktop/desktop user NAME --storage=subvolume

| | LUKS | btrfs subvolume |
|---|---|---|
| Needs | nothing | `/home` on btrfs |
| On the disk | one encrypted file, `/home/NAME.home` | a subvolume, `/home/.homes/NAME.homedir`, not encrypted |
| Closed after logout | unmounted and locked: without the password, root cannot read it either | only unmounted: root can read it, other users cannot |
| Size | homed shares out what is free; or fixed, with `--disk-size=50G` | no limit |

### How LUKS homes share the disk

The file of a home shrinks to what is in it at logout, and grows at login. While several are open, homed gives each the same part of the free space, and the host a fifth of such a part. It does so at each login and logout, then every few minutes. This is homed's own work; it needs btrfs inside the home, which `desktop user` chooses.

- At logout `/etc/desktop/desktop` shrinks the file first and leaves 2 GiB free in it; without that homed leaves 16 MiB. In the test homed's own way hung at one logout of 25, and nobody got into that home until a restart; with the 2 GiB, 40 of 40 logouts closed it, most in 1 or 2 seconds, the slowest in 19. `systemd-homed.service.d/desktop.conf` puts it in between; all else goes straight to homed's own program.
- Nobody can write more at once than their part, though the disk has more. Then it says "No space left on device"; nothing breaks. `sudo homectl rebalance` shares out again at once.
- **It needs systemd 262.3** (`systemctl --version`). 262.2 shares only once, so the first to log in keeps most of the disk. On 2026-12-30, Fedora 45 had 262.3 in updates-testing. For homes in use before: `sudo homectl update NAME --rebalance-weight=100`.
- After a power cut a file stays large until the next logout.
- With less than about 2.5 GiB left on the disk, a closed home may not open: "Not enough disk space". Make room on the host, or have somebody log out.
- Do not use `--luks-discard=yes`. Homes then take space only as they write, but when the disk was full, both homes in the test broke and did not open again.

### btrfs

For btrfs, install the base with `--filesystem btrfs` after `bootc install to-disk`. `/home` is then on it.

The subvolumes are in `/home/.homes`, where only root gets in: homed gives them to the user ID `nobody`, whose processes could otherwise read every home at any time. For encrypted homes use LUKS: btrfs cannot encrypt a subvolume.

The rest is the same for both: the paths while you are logged in, the IDs of the files, `nosuid`, and how your system starts and updates.
