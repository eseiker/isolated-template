//! On the host, as root: its containers and files, and its users.
use crate::start::NAMES;
use crate::util::{command, output, podman, read, run, write};
use anyhow::{Context, Result, bail};
use std::fs::{self, File};
use std::os::unix::fs::{PermissionsExt, chown, symlink};
use std::path::Path;

/// Where the containers come from, a repository of images. The build of the host's image writes it.
const FROM: &str = "/etc/desktop/from";
const STATE: &str = "/var/lib/desktop";
/// Images that are used as a directory of STATE, and not kept beside it. NAME.digest: which one it is, and NAME.new
const DIRECTORIES: [&str; 2] = ["base", "mesa"];
/// Names for the SELinux policy, and what tells it that this program is one.
const POLICY: &str = "/etc/desktop/desktop.cil";
const PROGRAM_LABEL: &str = "(filecon \"/etc/desktop/desktop\" file (system_u object_r bin_t ((s0) (s0))))\n";
/// homed starts this program (home.rs), in its own domain. "optional": not every policy has one for homed.
const HOMED: &str = "(optional desktop_homed (allow systemd_homed_t bin_t (file (read open getattr ioctl map execute execute_no_trans))))\n";

/// All that root does once on a stock Fedora bootc.
pub fn setup() -> Result<()> {
    update(&[])?;
    let steps = [
        "systemctl enable --now desktop-update.path desktop-update.timer",
        "systemctl set-default graphical.target",
        // Users with a home of systemd-homed, also as members of the system's groups: wheel
        "authselect enable-feature with-systemd-homed",
        "authselect enable-feature with-group-merging",
        // It checks the password for the dialogs of the desktops
        "systemctl enable --now systemd-homed polkit-agent-helper.socket",
    ];
    for step in steps {
        println!("+ {step}");
        let (program, args) = step.split_once(' ').unwrap();
        run(command(program, args.split(' ')))?;
    }
    println!("Now restart");
    Ok(())
}

/// Fetches the containers of this machine, all or the named ones. The new ones start with the next restart.
pub fn update(names: &[&str]) -> Result<()> {
    fs::create_dir_all(STATE)?;
    fs::set_permissions(STATE, fs::Permissions::from_mode(0o755))?;
    let lock = File::create(format!("{STATE}/lock"))?;
    lock.lock()?;
    let all = names.is_empty();
    let names = if all { everything()? } else { names.to_vec() };
    for name in names {
        println!("+ update {name}");
        if name == "fairydust" {
            fairydust()?;
            continue;
        }
        if DIRECTORIES.contains(&name) {
            directory(name)?;
        } else if pull(name)? && name == "host" {
            files()?;
            if all {
                // Only the new program knows which containers there are now
                drop(lock);
                return run(command("/etc/desktop/desktop", ["update"]));
            }
        }
    }
    run(podman(["image", "prune", "--force", "--filter=label=desktop"]))
}

fn everything() -> Result<Vec<&'static str>> {
    let mut names = vec!["host", "base", "cockpit"];
    if exists("gdm")? {
        names.push("gdm");
    }
    // Only Aurora's Mesa knows the GPU driver of Aurora's kernel. Before that runs, and for others: `update mesa`
    if !is_empty("mesa") || read("/proc/sys/kernel/osrelease")?.contains("aurora") {
        names.push("mesa");
    }
    // Only a Mac with psboot's device trees has a port for it
    let unit = read("/etc/containers/systemd/fairydust.container")?;
    let port = unit.lines().find_map(|l| l.strip_prefix("ConditionPathExistsGlob="));
    if glob::glob(port.context("no condition for fairydust")?)?.next().is_some() {
        names.push("fairydust");
    }
    Ok(names)
}

fn exists(image: &str) -> Result<bool> {
    Ok(podman(["image", "exists", &format!("localhost/{image}")]).status()?.success())
}

/// As localhost/NAME. The one before is localhost/NAME:before. Whether it is a new one
fn pull(name: &str) -> Result<bool> {
    let from = format!("{}:{name}", read(FROM)?.trim());
    let new = output(podman(["pull", "--quiet", &from]))?;
    if output(podman(["images", "--quiet", "--no-trunc", &format!("localhost/{name}:latest")]))?.ends_with(&new) {
        return Ok(false);
    }
    tag(name, &new)?;
    Ok(true)
}

/// Makes an image the one to start next. The one before is what runs now, if it does
fn tag(name: &str, new: &str) -> Result<()> {
    let latest = format!("localhost/{name}:latest");
    let runs = output(podman(["inspect", "--type=container", "--format={{.Image}}", name]));
    if let Some(before) = runs.ok().or(exists(name)?.then(|| latest.clone())) {
        run(podman(["tag", &before, &format!("localhost/{name}:before")]))?;
    }
    run(podman(["tag", new, &latest]))
}

/// Everything in etc/ of the repository, from the host's image
fn files() -> Result<()> {
    let to = ["--rm", "--network=none", "--security-opt=label=disable", "--volume=/etc:/host/etc"];
    run(podman(["run"]).args(to).arg("localhost/host"))?;
    let known = read("/etc/desktop/labels").unwrap_or_default();
    policy(known.lines()).inspect_err(|_| {
        // Without the rule in there homed could not start this program, and so not open any home
        let _ = fs::remove_file("/etc/systemd/system/systemd-homed.service.d/desktop.conf");
    })?;
    if Path::new("/sys/fs/selinux/context").exists() {
        run(command("semodule", ["-i", "/etc/desktop/desktop-container.cil"]))?;
    }
    let places = ["containers", "desktop", "polkit-1", "systemd", "tmpfiles.d"].map(|d| format!("/etc/{d}"));
    run(command("restorecon", ["-R"]).args(places))?;
    run(command("systemctl", ["daemon-reload"]))?;
    run(command("systemd-tmpfiles", ["--create", "/etc/tmpfiles.d/desktop.conf"]))
}

/// In the container of the host's image: /files/... to /host/etc
pub fn copy(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (from, to) = (entry.path(), to.join(entry.file_name()));
        if entry.file_type()?.is_dir() {
            copy(&from, &to)?;
        } else {
            // In one step, as this program may be running
            let new = to.with_added_extension("new");
            fs::copy(&from, &new).with_context(|| new.display().to_string())?;
            fs::rename(new, to)?;
        }
    }
    Ok(())
}

fn is_empty(name: &str) -> bool {
    fs::read_dir(Path::new(STATE).join(name)).map_or(true, |mut files| files.next().is_none())
}

/// An image as a directory that all users can read. `switch` puts it in place.
fn directory(name: &str) -> Result<()> {
    let from = format!("{}:{name}", read(FROM)?.trim());
    let digest = format!("{STATE}/{name}.digest");
    let new = output(command("skopeo", ["inspect", "--format={{.Digest}}", &format!("docker://{from}")]))?;
    if !is_empty(name) && read(&digest).is_ok_and(|had| had == new) {
        return Ok(());
    }
    run(podman(["pull", "--quiet", &from]))?;
    unpack(name, &from)?;
    run(podman(["rmi", &from]))?;
    write(digest, new)
}

fn unpack(name: &str, image: &str) -> Result<()> {
    let part = format!("{STATE}/{name}.part");
    let archive = format!("{STATE}/{name}.tar");
    let _ = fs::remove_dir_all(&part);
    fs::create_dir(&part)?;
    // An image of files only has no command, and podman asks for one
    let container = output(podman(["create", image, "none"]))?;
    let exported = run(podman(["export", "--output", &archive, &container]));
    run(podman(["rm", &container]))?;
    exported?;
    run(command("tar", ["-xf", &archive, "-C", &part]))?;
    fs::remove_file(archive)?;
    fs::set_permissions(&part, fs::Permissions::from_mode(0o755))?;
    let next = if Path::new(STATE).join(name).exists() { format!("{name}.new") } else { name.to_owned() };
    let next = Path::new(STATE).join(next);
    let _ = fs::remove_dir_all(&next);
    Ok(fs::rename(part, next)?)
}

/// Before the login screen starts: no desktop runs then that has the old ones.
pub fn switch() -> Result<()> {
    if is_empty("base") {
        // The program from before `base` has updated the host
        update(&["base"])?;
    }
    for name in DIRECTORIES {
        let [now, new, old] = ["", ".new", ".old"].map(|end| format!("{STATE}/{name}{end}"));
        if Path::new(&new).exists() {
            let _ = fs::remove_dir_all(&old);
            fs::rename(&now, &old)?;
            fs::rename(&new, &now)?;
        }
    }
    Ok(())
}

/// After an update that went wrong.
pub fn back() -> Result<()> {
    for name in ["host", "cockpit", "gdm"] {
        if exists(&format!("{name}:before"))? {
            run(podman(["tag", &format!("localhost/{name}:before"), &format!("localhost/{name}:latest")]))?;
            if name == "host" {
                files()?;
            }
        }
    }
    for name in DIRECTORIES {
        let [new, old] = [".new", ".old"].map(|end| format!("{STATE}/{name}{end}"));
        let _ = fs::remove_dir_all(&new);
        if Path::new(&old).exists() {
            let _ = fs::remove_file(format!("{STATE}/{name}.digest"));
            fs::rename(old, new)?;
        }
    }
    println!("Now restart");
    Ok(())
}

/// A kernel module, so it is built here: for the kernels of all versions of the host, also the one that the next restart brings.
fn fairydust() -> Result<()> {
    let mut kernels: Vec<_> = glob::glob("/sysroot/ostree/deploy/*/deploy/*/usr/lib/modules/*16k")?
        .filter_map(|path| Some(path.ok()?.file_name()?.to_str()?.to_owned()))
        .collect();
    kernels.sort();
    kernels.dedup();
    let options = ["--pull=newer", "--no-cache", "--layers=false", "--network=host", "--label=desktop=yes"];
    let kernels = format!("--build-arg=KERNELS={}", kernels.join(" "));
    let id = output(podman(["build", "--quiet"]).args(options).args([&kernels, "/etc/desktop/fairydust"]))?;
    tag("fairydust", &id)
}

/// The lock screen of GNOME needs GDM.
pub fn gnome_lock() -> Result<()> {
    update(&["gdm"])?;
    let policy = "/etc/dbus-1/system.d/gdm.conf"; // gdm.container looks for it
    write(policy, output(podman(["run", "--rm", "localhost/gdm", "cat", policy]))?)?;
    run(command("restorecon", ["-R", "/etc/dbus-1"]))?;
    run(command("systemctl", ["reload", "dbus-broker"]))?;
    run(command("systemctl", ["restart", "gdm"]))
}

/// A user in one encrypted file, /home/NAME.home, or in a subvolume. It opens at /home/NAME.host, and /home/NAME, the home that the
/// desktop has too, is a directory in there.
pub fn user(name: &str, options: &[&str]) -> Result<()> {
    let mut create = command("homectl", ["create", name, &format!("--home-dir=/home/{name}.host")]);
    if options.contains(&"--storage=subvolume") {
        // On the disk it belongs to "nobody", who could read it at any time. So where only root gets
        fs::create_dir_all("/home/.homes")?;
        fs::set_permissions("/home/.homes", fs::Permissions::from_mode(0o700))?;
        create.arg(format!("--image-path=/home/.homes/{name}.homedir"));
    } else {
        // A home starts with 1 GiB, homed then shares out what is free. Without a size the first to log in takes the whole disk.
        // The order matters: a size turns the sharing off, the weight turns it on again
        create.args(["--storage=luks", "--fs-type=btrfs", "--disk-size=1G", "--rebalance-weight=100"]);
    }
    run(create.args(options))?;
    symlink(format!("{name}.host/home"), format!("/home/{name}"))?;
    // useradd gives these by itself, homectl does not
    for file in ["/etc/subuid", "/etc/subgid"] {
        let mut text = read(file).unwrap_or_default();
        if let Some(first) = free_ids(&text, name) {
            text += &format!("{name}:{first}:65536\n");
            write(file, text)?;
        }
    }
    // For the login screen: the names of their systems
    let id = output(command("id", ["-u", name]))?;
    let names = Path::new(NAMES).join(&id);
    let _ = fs::remove_dir_all(&names); // of somebody who had the ID before
    fs::create_dir_all(&names)?;
    Ok(chown(names, Some(id.parse()?), None)?)
}

/// The next free block of subordinate IDs, unless the user has one.
fn free_ids(text: &str, name: &str) -> Option<u32> {
    let mut free = 524288;
    for line in text.lines() {
        let mut fields = line.split(':');
        if fields.next() == Some(name) {
            return None;
        }
        let mut number = || fields.next()?.parse::<u32>().ok();
        if let (Some(first), Some(count)) = (number(), number()) {
            free = free.max(first + count);
        }
    }
    Some(free)
}

/// An image can have files with SELinux labels that the policy of this host does not know, and then only real root could install it.
/// This tells the policy the names, as files like any other.
pub fn labels(image: &str) -> Result<()> {
    let had = podman(["image", "exists", image]).status()?.success();
    let found = output(podman(["run", "--rm", "--network=none", "--entrypoint=/bin/sh", image, "-c", LABELS]))?;
    if !had {
        run(podman(["rmi", image]).stdout(std::process::Stdio::null()))?;
    }
    if found.is_empty() {
        bail!("{image} says nothing about its labels");
    }
    policy(found.lines())
}
const LABELS: &str =
    "cat /etc/selinux/*/contexts/files/file_contexts /usr/etc/selinux/*/contexts/files/file_contexts 2> /dev/null |
    grep -o 'object_r:[a-zA-Z0-9_]*' | cut -d: -f2 | sort -u";

fn policy<'a>(names: impl Iterator<Item = &'a str>) -> Result<()> {
    if !Path::new("/sys/fs/selinux/context").exists() {
        return Ok(());
    }
    let before = read(POLICY).unwrap_or_default();
    let mut text = before.clone();
    text.extend([PROGRAM_LABEL, HOMED].into_iter().filter(|rule| !before.contains(rule)));
    let mut new = 0;
    for name in names {
        let known = fs::write("/sys/fs/selinux/context", format!("system_u:object_r:{name}:s0")).is_ok();
        if !known && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            text += &format!("(type {name}) (roletype object_r {name}) (typeattributeset file_type ({name}))\n");
            new += 1;
        }
    }
    println!("{new} new labels");
    if text != before {
        write(POLICY, text)?;
        run(command("semodule", ["-i", POLICY]))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::free_ids;

    #[test]
    fn ids() {
        assert_eq!(free_ids("", "ua"), Some(524288));
        assert_eq!(free_ids("ua:524288:65536\nub:589824:65536\n", "uc"), Some(655360));
        assert_eq!(free_ids("ua:524288:65536\n", "ua"), None);
        assert_eq!(free_ids("root:1:5\n", "ua"), Some(524288));
    }
}
