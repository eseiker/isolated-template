//! An ordinary distribution as a user's system: into `linux` of its place, as the user, on the host. Later: its own package manager, in the desktop.
//!   root: / of the system, without /usr    usr: that    journal: its log    image: what it was made from, and the packages
//! The system never sees that directory itself, only what is in it. So no link made in there can change what the host mounts.
use crate::util::{command, container, home, output, podman, run, user, write};
use anyhow::{Context, Result, ensure};
use rustix::process::{getgid, getuid};
use serde_json::Value;
use std::env::consts::ARCH;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

const FILES: [&str; 2] = ["--volume=/etc/desktop/linux:/b:ro", "--volume=/etc/desktop/desktop:/run/desktop-program:ro"];
const PRIVILEGES: [&str; 2] = ["--cap-add=all", "--security-opt=unmask=all"]; // over its own container only
/// Else podman mounts its own files into /etc, which cannot be copied or replaced.
const OWN_ETC: [&str; 3] = ["--dns=none", "--no-hosts", "--no-hostname"];
const COPY: &str =
    "cd /; cp -a $(ls -A | grep -vxE 'proc|sys|dev|run|mnt') mnt/; cd mnt; mkdir -p proc sys dev run mnt";

/// Not a registry: archives of root file systems, for what has no image, as in "images.linuxcontainers.org/archlinux/current"
pub const LINUX_CONTAINERS: &str = "images.linuxcontainers.org/";

/// Makes an image of the newest one.
fn import(name: &str) -> Result<String> {
    let server = format!("https://{LINUX_CONTAINERS}");
    let index = output(command("curl", ["-sSf", &format!("{server}streams/v1/images.json")]))?;
    let index: Value = serde_json::from_str(&index)?;
    let here = if ARCH == "aarch64" { "arm64" } else { "amd64" };
    let product = format!("{}:{here}:default", name[LINUX_CONTAINERS.len()..].replace('/', ":"));
    let versions = index["products"][&product]["versions"].as_object();
    let newest =
        versions.and_then(|all| all.iter().max_by_key(|(date, _)| *date)).with_context(|| format!("no {product}"))?;
    let path = newest.1["items"]["root.tar.xz"]["path"].as_str().context("no root.tar.xz")?;
    let image = format!("localhost/{}", name[LINUX_CONTAINERS.len()..].replace('/', "-"));
    run(podman(["import", &format!("{server}{path}"), &image]))?;
    Ok(image)
}

/// Of a live ISO: the largest compressed file is the whole system, as it would be installed. In Debian: the host may lack the tools, and
/// Alpine's cannot read Fedora's. Without the user it has for trying it. On a USB drive made from an ISO that file is there by itself.
const UNPACK: &str = r#"export DEBIAN_FRONTEND=noninteractive; apt-get update -qq; apt-get install -y -qq --no-install-recommends ca-certificates curl erofs-utils libarchive-tools squashfs-tools > /dev/null
cd /mnt; file=/iso
if [ ! -e /iso ]; then
    # It goes on where a server hung up
    file=iso; tries=0; until curl -sSfL -C - -o iso "$1"; do tries=$((tries + 1)); [ $tries -lt 9 ]; sleep 5; done
    sum=$2; case ${#sum} in 64) echo "$sum  iso" | sha256sum -c ;; 128) echo "$sum  iso" | sha512sum -c ;; esac
fi
erofs() { dump.erofs "$file" > /dev/null 2>&1; }
if ! erofs && ! unsquashfs -s "$file" > /dev/null 2>&1; then
    live=$(bsdtar -tvf "$file" | grep -E '\.(squashfs|sfs|erofs)$|/squashfs\.img$' | sort -rnk5 | head -1 | awk '{ print $NF }')
    bsdtar -xOf "$file" "${live:?This is not the ISO of a live system}" > live; rm -f iso; file=live
fi
# rpm also complains of what is missing in /run
if erofs; then fsck.erofs --extract=. --overwrite "$file"; chroot . rpm --setcaps -a || true
else unsquashfs -q -n -f -d . -xattrs-exclude ^security.selinux -excludes "$file" dev; fi
rm -f live; ls usr/share/wayland-sessions/*.desktop > /dev/null || { echo "Its desktop is not one for Wayland" >&2; exit 1; }
mkdir -p proc sys dev run mnt
awk -F: '$3 >= 1000 && $3 < 60000 { print $1 }' etc/passwd | while read -r user; do chroot . userdel -rf "$user"; done"#;

/// A live ISO instead of an image: its address, with or without "#" and its checksum, or a file, which can also be what is in one
pub fn is_iso(image: &str) -> bool {
    let address = image.split('#').next().unwrap_or(image);
    image.starts_with('/') || address.starts_with("https://") && address.ends_with(".iso")
}

/// On the host: what `is_iso` takes of the user's files and on USB drives, which it mounts.
pub fn files() -> Result<()> {
    let drives = || -> Result<Vec<Value>> {
        let all: Value =
            serde_json::from_str(&output(command("lsblk", ["-Jlo", "PATH,HOTPLUG,SUBSYSTEMS,FSTYPE,MOUNTPOINT"]))?)?;
        let all = all["blockdevices"].as_array().cloned().unwrap_or_default();
        // HOTPLUG is false for a USB port of which the firmware does not say that it is outside
        let usb =
            |drive: &Value| drive["subsystems"].as_str().is_some_and(|all| all.split(':').any(|one| one == "usb"));
        let all = all.into_iter().filter(|drive| drive["hotplug"] == true || usb(drive));
        Ok(all.filter(|drive| !drive["fstype"].is_null()).collect())
    };
    for drive in drives()?.iter().filter(|drive| drive["mountpoint"].is_null()) {
        let path = drive["path"].as_str().context("a drive without a path")?;
        // One that is encrypted, or broken: the others are still of use
        if let Err(e) = output(command("udisksctl", ["mount", "--no-user-interaction", "-b", path])) {
            eprintln!("{e:#}");
        }
    }
    let mut places = vec![home()?.join("home").display().to_string()];
    places.extend(drives()?.iter().filter_map(|drive| drive["mountpoint"].as_str().map(str::to_owned)));
    let names = ["*.iso", "*.squashfs", "*.sfs", "*.erofs", "squashfs.img"].map(|name| ["-o", "-iname", name]).concat();
    let mut find = command("find", places);
    find.args(["-maxdepth", "4", "-type", "f", "-size", "+100M", "("]).args(&names[1..]).args([")", "-print"]);
    // It fails for a directory that it may not read, too
    print!("{}", String::from_utf8_lossy(&find.stderr(Stdio::null()).output()?.stdout));
    Ok(())
}

/// `system`: an image and the packages to add to it, as in "docker.io/library/debian:trixie task-gnome-desktop", or a live ISO.
/// Without any packages it gets a terminal
pub fn install(system: &str, at: &Path) -> Result<()> {
    let (linux, new) = (at.join("linux"), at.join("linux.new"));
    // The name of a file can have spaces
    let (image, packages) = if is_iso(system) { (system, "") } else { system.split_once(' ').unwrap_or((system, "")) };
    fs::create_dir(&new)?;
    let parts = ["root", "usr", "empty", "work", "journal"].map(|d| new.join(d));
    parts.iter().try_for_each(fs::create_dir)?;
    // 1 in "podman unshare" is root of the system
    run(podman(["unshare", "chown", "1:1"]).args(&parts))?;

    let volumes = ["root:/mnt", "usr:/mnt/usr"].map(|v| format!("--volume={}/{v}", new.display()));
    // With all users, as podman has to unpack it
    let mut copy = container();
    copy.args(ids_to(65534)).args(PRIVILEGES).args(volumes).arg("--entrypoint=sh");
    if is_iso(image) {
        let (address, sum) = image.split_once('#').unwrap_or((image, ""));
        if image.starts_with('/') {
            // The live system names it, and would get mounts of its own choice
            ensure!(!image.contains(','), "Rename the file first: it has a comma in its name.");
            copy.arg(format!("--mount=type=bind,source={image},target=/iso,readonly"));
        }
        run(copy.args(["docker.io/library/debian:trixie-slim", "-euc", UNPACK, "sh", address, sum]))?;
    } else {
        let image = &if image.starts_with(LINUX_CONTAINERS) { import(image)? } else { image.to_owned() };
        run(copy.args(OWN_ETC).args([image, "-euc", COPY]))?;
        run(podman(["rmi", image]))?;
    }
    run(inside(&new, &[]).args(["sh", "/b/install"]).args(packages.split_whitespace()))?;
    let (uid, gid) = (getuid().to_string(), getgid().to_string());
    run(inside(&new, &OWN_ETC).args(["/run/desktop-program", "adopt", &user()?, &uid, &gid]))?;
    write(new.join("image"), system)?;
    Ok(fs::rename(new, linux)?)
}

/// A container on a system that does not run. An overlay for /usr, because homes are nosuid and sudo is not to be.
fn inside(linux: &Path, options: &[&str]) -> Command {
    let at = linux.display();
    let mut inside = container();
    inside.args(ids()).args(PRIVILEGES).args(FILES).args(options);
    inside.arg(format!("--volume={at}/empty:/usr:O,upperdir={at}/usr,workdir={at}/work"));
    inside.arg("--rootfs").arg(linux.join("root"));
    inside
}

/// Theirs are the same as outside, root is one of their subordinate ones. Without the user 65534: udev's news of plugged-in devices
/// would come from "nobody", and be ignored. With the group, which apt and many services of Debian have.
pub fn ids() -> Vec<String> {
    ids_to(65533)
}

fn ids_to(last_user: u32) -> Vec<String> {
    let mut options = vec!["--user=0".to_owned()];
    for (kind, id, last) in [("uid", getuid().as_raw(), last_user), ("gid", getgid().as_raw(), 65535)] {
        options.push(format!("--{kind}map=0:1:{id}"));
        options.push(format!("--{kind}map={id}:0:1"));
        options.push(format!("--{kind}map={next}:{next}:{}", last - id, next = id + 1));
    }
    options
}
