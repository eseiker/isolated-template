//! In the container of a bootc system: what the initramfs, the first units and the shutdown of a boot do.
use crate::start::Entry;
use crate::util::{command, output, read, run, runtime, write};
use anyhow::{Context, Result, bail};
use rustix::mount::{MountFlags, MountPropagationFlags, UnmountFlags};
use rustix::mount::{mount, mount_bind, mount_change, unmount};
use rustix::process::{Pid, Signal, kill_process};
use rustix::thread::{UnshareFlags, unshare_unsafe};
use signal_hook::{consts::SIGTERM, iterator::Signals};
use std::io::Write;
use std::os::unix::fs::{MetadataExt, PermissionsExt, chown, symlink};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::time::Duration;
use std::{env, fs, process, thread};

const PROGRAM: &str = "/run/desktop-program";
const MESA: &str = "/run/mesa";
/// Units of an ordinary distribution for what the host does.
const HOSTS: [&str; 26] = [
    "systemd-homed.service",
    "systemd-homed-activate.service",
    "systemd-homed-firstboot.service",
    "systemd-networkd.service",
    "systemd-networkd-wait-online.service",
    "systemd-resolved.service",
    "systemd-resolved-monitor.socket",
    "systemd-resolved-varlink.socket",
    "systemd-timesyncd.service",
    "NetworkManager.service",
    "NetworkManager-wait-online.service",
    "wpa_supplicant.service",
    "networking.service",
    "netplan-configure.service",
    "firewalld.service",
    "ufw.service",
    "ModemManager.service",
    "bluetooth.service",
    "udisks2.service",
    "upower.service",
    "low-memory-monitor.service",
    "power-profiles-daemon.service",
    "avahi-daemon.service",
    "console-getty.service",
    "systemd-machine-id-commit.service",
    // ostree, which flatpak brings, makes it from the kernel arguments of a bootc host: an empty /var over that of the system
    "var.mount",
];

/// As root of the container, with the name and the IDs of the user.
pub fn init(user: &str, uid: u32, gid: u32) -> Result<()> {
    let mut signals = Signals::new([SIGTERM])?;
    let entry = Entry::newest("/boot".as_ref())?;
    like_a_boot(&entry)?;
    root_of_the_system(user, uid, gid)?;
    sound(uid, gid)?;

    let ids = [format!("--reuid={uid}"), format!("--regid={gid}")];
    let mut manager = command("setpriv", ids).args(["--init-groups", "--inh-caps=-all", PROGRAM, "manager"]).spawn()?;
    let pid = Pid::from_child(&manager);
    thread::spawn(move || {
        signals.forever().for_each(|_| {
            let _ = kill_process(pid, Signal::TERM);
        })
    });
    let status = manager.wait()?;
    // What bootc staged is the next one to start, with the user's changes to /etc
    if let Err(e) = run(command("ostree", ["admin", "finalize-staged"])) {
        eprintln!("The update could not be finished: {e}");
    }
    process::exit(status.code().unwrap_or(1));
}

/// In a new system of an ordinary distribution, as its root: the user, with the IDs of the host, and what of /etc is the host's.
pub fn adopt(user: &str, uid: u32, gid: u32) -> Result<()> {
    append("/etc/passwd", &format!("{user}:x:{uid}:{gid}::/home/{user}:/bin/bash"))?;
    append("/etc/group", &format!("{user}:x:{gid}:"))?;
    append("/etc/shadow", &format!("{user}:!*:::::::"))?;
    // Their systemd --user starts with the system
    fs::create_dir_all("/var/lib/systemd/linger")?;
    write(format!("/var/lib/systemd/linger/{user}"), "")?;
    let _ = fs::remove_file("/etc/hostname");
    write("/etc/hosts", "127.0.0.1 localhost\n::1 localhost\n")?;
    let _ = fs::remove_file("/etc/resolv.conf");
    Ok(symlink("/run/outside/systemd/resolve/stub-resolv.conf", "/etc/resolv.conf")?)
}

/// PID 1 of such a system becomes its systemd, with no login screen. What a distribution without it has instead is not for containers.
pub fn boot(user: &str, uid: u32, gid: u32) -> Result<()> {
    if Path::new("/usr/lib/systemd/systemd").exists() {
        let off = HOSTS.iter().map(|unit| format!("systemd.mask={unit}"));
        return Err(command("/sbin/init", ["systemd.unit=multi-user.target".into()].into_iter().chain(off))
            .exec()
            .into());
    }
    let ids = [uid, gid].map(|id| id.to_string());
    Err(command("/run/init", ["--", PROGRAM, "plain", user, &ids[0], &ids[1]]).exec().into())
}

/// A system without systemd: its services by OpenRC, if it has that, and the desktop.
pub fn plain(user: &str, uid: u32, gid: u32) -> Result<()> {
    let runtime = Path::new("/run/user").join(uid.to_string());
    fs::create_dir_all(&runtime)?;
    fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700))?;
    chown(&runtime, Some(uid), Some(gid))?;
    root_of_the_system(user, uid, gid)?;
    sound(uid, gid)?;
    for directory in ["systemd/seats", "systemd/sessions", "systemd/users", "udev"] {
        let here = Path::new("/run").join(directory);
        fs::create_dir_all(&here)?;
        mount_bind(Path::new("/run/outside").join(directory), &here)?;
    }
    if Path::new("/sbin/openrc").exists()
        && let Err(e) = run(command("/sbin/openrc", ["default"]))
    {
        eprintln!("The services: {e}");
    }
    // As in user.conf
    own_bus()?;
    fs::create_dir_all("/run/own-dbus")?;
    fs::create_dir_all("/run/dbus")?;
    mount_bind("/run/dbus", "/run/own-dbus")?;
    // SAFETY: there is one thread
    unsafe { unshare_unsafe(UnshareFlags::NEWNS)? };
    mount_change("/", MountPropagationFlags::PRIVATE | MountPropagationFlags::REC)?;
    let bus = "/run/dbus/system_bus_socket";
    fs::OpenOptions::new().create(true).append(true).open(bus).ok();
    mount_bind("/run/outside/bus", bus)?;
    let login =
        read("/run/outside/login/env")? + &fs::read_to_string("/run/environment.d/mesa.conf").unwrap_or_default();
    let mut session = command("dbus-run-session", ["--", PROGRAM, "session"]);
    session.envs(login.lines().filter_map(|line| line.split_once('=')));
    session
        .env("LIBSEAT_BACKEND", "logind")
        .env("XDG_RUNTIME_DIR", runtime)
        .env("HOME", format!("/home/{user}"))
        .env("USER", user);
    run(session.env("SHELL", "/bin/bash").current_dir(format!("/home/{user}")).uid(uid).gid(gid))
}

/// At each start of such a system, as its root, before the user's systemd.
pub fn join(uid: &str) -> Result<()> {
    let users = read("/etc/passwd")?;
    let user = users.lines().map(|line| line.split(':').collect::<Vec<_>>()).find(|user| user.get(2) == Some(&uid));
    let user = user.context("you are not in /etc/passwd")?;
    let (uid, gid) = (uid.parse()?, user.get(3).context("no group")?.parse()?);
    root_of_the_system(user[0], uid, gid)?;
    own_bus()?;
    sound(uid, gid)
}

/// The desktop finds the host's system bus in the usual place, and sudo that of this system here.
fn own_bus() -> Result<()> {
    write("/run/own-dbus.env", "DBUS_SYSTEM_BUS_ADDRESS=unix:path=/run/own-dbus/system_bus_socket\n")
}

fn append(file: &str, line: &str) -> Result<()> {
    let mut file = fs::OpenOptions::new().append(true).create(true).open(file)?;
    Ok(writeln!(file, "{line}")?)
}

fn like_a_boot(entry: &Entry) -> Result<()> {
    // For ostree: that / is this deployment. As a GVariant, {'backing-root-device-inode': <(device, inode)>}
    let deployment = fs::metadata(entry.deployment("/sysroot".as_ref())?)?;
    let mut booted = b"backing-root-device-inode\0\0\0\0\0\0\0".to_vec();
    booted.extend(deployment.dev().to_le_bytes());
    booted.extend(deployment.ino().to_le_bytes());
    booted.extend(b"\0(tt)\x1a6");
    write("/run/ostree-booted", booted)?;

    // libsystemd looks for it
    fs::create_dir_all("/run/systemd/system")?;
    fs::create_dir_all("/run/systemd/machines")?;
    // The kernel lets sandboxes (flatpak, podman) mount their own /proc only if there is one with nothing mounted over it
    fs::create_dir_all("/run/proc")?;
    mount("proc", "/run/proc", "proc", MountFlags::NOSUID | MountFlags::NODEV | MountFlags::NOEXEC, None)?;
    // Its own kernel arguments, not those of the host: bootc reads them
    write("/run/cmdline", format!("{}\n", entry.options))?;
    mount_bind("/run/cmdline", "/proc/cmdline")?;
    // bootc refuses to work in a container
    let _ = unmount("/run/.containerenv", UnmountFlags::empty());
    let _ = fs::remove_file("/run/.containerenv");
    // It complains about much that a container cannot do
    let _ = output(command("systemd-tmpfiles", ["--create", "--boot", "--prefix=/var"]));
    Ok(())
}

fn root_of_the_system(user: &str, uid: u32, gid: u32) -> Result<()> {
    mesa().unwrap_or_else(|e| eprintln!("The Mesa of the host is not used: {e}"));
    // sudo without a password, as the user's is not in here. bootc starts a unit for what init does at the end, so its systemctl must do nothing
    write("/run/bootc.env", "SYSTEMD_OFFLINE=1\n")?;
    if Path::new("/etc/sudoers.d").is_dir() {
        // Ubuntu's sudo-rs does not know env_file: with it, sudo has the bus of the host too
        let rs = output(command("sudo", ["--version"])).is_ok_and(|version| version.contains("sudo-rs"));
        let files =
            "Defaults env_file=/run/own-dbus.env\nDefaults!/usr/bin/bootc,/usr/sbin/bootc env_file=/run/bootc.env\n";
        write(
            "/etc/sudoers.d/desktop",
            format!("{user} ALL=(ALL:ALL) NOPASSWD: ALL\n{}", if rs { "" } else { files }),
        )?;
        fs::set_permissions("/etc/sudoers.d/desktop", fs::Permissions::from_mode(0o440))?;
    }
    // The lock screen asks the homed of the host
    let pam = ["/etc/pam.d/system-auth", "/etc/pam.d/common-auth"].map(|file| read(file).unwrap_or_default());
    if !pam.concat().contains("systemd_home") {
        let feature = "with-systemd-homed";
        run(command("authselect", ["enable-feature", feature]))
            .or_else(|_| run(command("authselect", ["select", "local", feature, "--force"])))
            .unwrap_or_else(|e| eprintln!("The lock screen may not take your password: {e}"));
    }
    // For podman in there: the IDs that this container has, 0 to 65533, without the user's
    for (file, id) in [("/etc/subuid", uid), ("/etc/subgid", gid)] {
        if !read(file).is_ok_and(|text| text.lines().any(|line| line.starts_with(&format!("{user}:")))) {
            append(file, &format!("{user}:1:{}\n{user}:{}:{}", id - 1, id + 1, 65533 - id))?;
        }
    }
    Ok(())
}

/// The Mesa of the host, if there is one, for the user's programs: by variables, so nothing of the system changes.
fn mesa() -> Result<()> {
    // Flatpaks have a place for it, by the version of their runtime. Without one they must not find the place either
    let extensions = Path::new("/var/lib/flatpak/extension/org.freedesktop.Platform.GL.host").join(env::consts::ARCH);
    let _ = fs::remove_dir_all(&extensions);
    let Ok(variables) = fs::read_to_string(format!("{MESA}/env")) else { return Ok(()) };
    let files = fs::read_dir(format!("{MESA}/lib"))?.filter_map(|file| Some(file.ok()?.path()));
    // "not found": a library, or a version of glibc. "undefined symbol": an older library. musl has an ldd too, which fails
    let found = output(command("ldd", ["-r"]).args(files.filter(|file| file.is_file())))?;
    if let Some(line) = found.lines().find(|line| line.contains("not found") || line.contains("undefined symbol")) {
        bail!("{}", line.trim());
    }
    fs::create_dir_all(&extensions)?;
    for version in ["24.08", "25.08", "26.08"] {
        symlink(MESA, extensions.join(version))?;
    }
    fs::create_dir_all("/run/environment.d")?;
    write("/run/environment.d/mesa.conf", variables)
}

/// The sound comes from sound.container.
fn sound(uid: u32, gid: u32) -> Result<()> {
    // It starts a moment after this. What shares the screen looks for it only once, so wait
    for _ in 0..50 {
        if Path::new("/run/sound/pulse/native").exists() {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    let runtime = Path::new("/run/user").join(uid.to_string());
    let pulse = runtime.join("pulse");
    fs::create_dir_all(&pulse)?;
    fs::set_permissions(&pulse, fs::Permissions::from_mode(0o700))?;
    chown(&pulse, Some(uid), Some(gid))?;
    symlink("/run/sound/pipewire-0", runtime.join("pipewire-0"))?;
    symlink("/run/sound/pulse/native", pulse.join("native"))?;
    // In place of the image's own: units that do nothing, for what asks for them
    let units = Path::new("/run/systemd/user");
    fs::create_dir_all(units)?;
    for unit in ["pipewire", "pipewire-pulse", "wireplumber"] {
        symlink("/dev/null", units.join(format!("{unit}.socket")))?;
        let nothing = "[Service]\nType=oneshot\nRemainAfterExit=yes\nExecStart=true\n";
        write(units.join(format!("{unit}.service")), nothing)?;
    }
    Ok(())
}

/// As the user: becomes their systemd, which starts the desktop.
pub fn manager() -> Result<()> {
    let units = runtime()?.join("systemd/user");
    fs::create_dir_all(&units)?;
    fs::copy("/run/session.service", units.join("session.service"))?;
    // From its cgroup, GNOME Shell takes itself for a part of the host's unit, without a systemd, and starts an ibus-daemon.
    // With the unit's as a second one, keys get lost
    let masked = units.with_file_name("user.control");
    fs::create_dir_all(&masked)?;
    let _ = symlink("/dev/null", masked.join("org.freedesktop.IBus.session.GNOME.service"));
    // In a cgroup of its own, or programs do not find the login session: polkit's password dialog, for one
    let own = read("/proc/self/cgroup")?;
    let own = own.trim().rsplit(':').next().context("no cgroup")?;
    let group = format!("/sys/fs/cgroup{}/pid1", own.trim_end_matches("/init.scope"));
    fs::create_dir(&group)?;
    write(format!("{group}/cgroup.procs"), "1")?;
    let args = ["--user", "--log-target=journal", "--unit=session.service"];
    Err(command("/usr/lib/systemd/systemd", args).exec().into())
}

/// Becomes the session that the system brings for login screens, or without one a terminal: a desktop that is installed later is
/// taken at the next login. `places`: where such sessions are, if not in the usual place
pub fn session(places: &[&str]) -> Result<()> {
    let places = if places.is_empty() { &["/usr/share/wayland-sessions"] } else { places };
    let files = places.iter().filter_map(|place| fs::read_dir(place).ok()).flatten();
    let mut files: Vec<_> = files.filter_map(|f| Some(f.ok()?.path())).collect();
    files.retain(|f| f.extension().is_some_and(|e| e == "desktop") && !f.to_string_lossy().contains("classic"));
    // labwc is what others, such as Xfce, run on: only on its own if nothing else is there
    let Some(file) = files.iter().min_by_key(|file| (file.ends_with("labwc.desktop"), *file)) else {
        return Err(command("cage", ["-s", "--", "foot"]).exec()).context("no desktop for Wayland, nor cage and foot");
    };
    let text = read(file)?;
    let value = |key: &str| text.lines().find_map(|line| line.strip_prefix(key)?.strip_prefix('='));
    let names = value("DesktopNames").unwrap_or_default();
    // SAFETY: there is one thread
    unsafe { env::set_var("XDG_CURRENT_DESKTOP", names.trim_end_matches(';').replace(';', ":")) };
    let mut words = value("Exec").context("a session without Exec")?.split_whitespace();
    Err(command(words.next().context("an empty Exec")?, words).exec().into())
}
