# Root of the host, and what your desktop can reach

| In a terminal of your desktop | |
|---|---|
| `sudo COMMAND` | root of your system, without a password. On the host it is nobody |
| `run0 COMMAND` | root of the host, with your password in a dialog, each time |
| `ssh localhost` | your own shell on the host, with your password |
| `ssh -t localhost sudo COMMAND` | root of the host, with your password twice |
| cockpit, in a browser | root of the host by "Administrative access": see below |

`run0` needs nothing in your system but itself (systemd 256 or later) and the password dialogs of your desktop. `systemd-run` works the same way. What they start runs on the host, with the host's files and programs, not with yours.

The dialog names a unit, such as `run-p123-i456.service`, not the command, and any program in your desktop can ask for one. So type the password only when you have just called `run0` yourself. One password is good for one unit: `/etc/polkit-1/rules.d/zz-ask-each-time.rules` sees to that. Without it polkit would remember the password for 5 minutes, and to polkit your whole desktop is one program: any other could start something as root in that time.

The rule is for the whole host. Who logs in at the machine itself, on a text console, and uses `systemctl start` or `systemctl enable` without `sudo`, gave the password once in 5 minutes, and gives it now for every unit, and up to three times for one `enable`. It asks nobody who was not asked before: root is not, nor whom another rule in `/etc/polkit-1/rules.d` lets through. Such a rule for these actions would give root to everything in your desktop.

Root of the host is for members of `wheel`: `sudo homectl update NAME --member-of=wheel`.

ssh works with every image that has its client (`openssh-client` on Debian, `openssh-clients` on Fedora and EL). The base has sshd on, for the network too. If you only need it for the desktops, on the host:

    printf 'ListenAddress 127.0.0.1\nListenAddress ::1\n' | sudo tee /etc/ssh/sshd_config.d/local.conf
    sudo systemctl restart sshd

Whatever runs in your desktop can read the password while you type it. That goes for every way in this table.

### cockpit

http://127.0.0.1:9090 in a browser of your desktop. Log in as on the login screen. It is one container for everybody, `/etc/containers/systemd/cockpit.container`, and only this machine reaches it. It logs in to the host through sshd, as you, and each user has their own page there, also at the same time.

Once you turn on administrative access the page stays root of the host until you log out of it.

## What your desktop can still reach

This separates systems, and keeps what starts your system out of reach. It is still not a hard sandbox:

- the system bus of the host, as you, for what `/etc/desktop/bus` names: power off, end your session, change the network, ask homed. For some of that, such as disks and networks, polkit remembers the password of an administrator for 5 minutes, and then for all programs of your desktop; not for `run0`;
- the host's network, its sshd and its local ports included;
- the screen, and the input devices that logind opens for your session;
- the state of each unit of the host, by its name, as any user there can read it, and with the password of an administrator a new one: `run0`;
- a few sockets of the host's systemd that any user may use: names of users, DNS, writing to the journal.

With your password, a program in there is you on the host, by `ssh localhost`; and root, if you are in `wheel`, by any way in the table above.

SELinux holds it in a type of its own, `desktop_t`, and the sound in `desktop_sound_t`; the rules are in [`desktop-container.cil`](../etc/desktop/desktop-container.cil). On top of the IDs and mounts of a container, and also for its root, they keep out:

- devices other than the GPU, input, fuse, tun, kvm and terminals. Only the sound's container gets sound cards and cameras, and it gets no input;
- programs of the host behind a socket, other than those it needs: logind's and homed's users, DNS, the journal, the check of a password;
- loading eBPF programs, io_uring and perf.

They do not tell your files from another user's: the files of an image have all the names that a host's have, and `bootc` has to write them. Other users' files stay closed by their IDs, and a LUKS home is also encrypted while its user is logged out. An install runs without these rules, in a container of its own.

What it takes for `bootc` and Flatpak, plainly:

- `sudo` in your desktop has all capabilities, but only over your own container: it can mount there, and still cannot change the host's kernel settings, make devices or read other homes. It does mean more of the kernel within reach than an ordinary container has.
- `/dev/fuse` and `/dev/net/tun` are in there. Any user of the host can open them as well.
- What says "this is a container" is hidden, because `bootc` refuses to work in one. Other programs can be misled by that too.
- The kernel and the initramfs of your image are in your home, and never start.
