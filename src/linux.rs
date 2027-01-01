//! An ordinary distribution as a user's system: into ~/linux, as the user, on the host. Later: its own package manager, in the desktop.
//!   root: / of the system, without /usr    usr: that    journal: its log    image: what it was made from, and the packages
//! The system never sees ~/linux itself, only what is in it. So no link made in there can change what the host mounts.
use crate::util::{container, home, podman, run, user, write};
use anyhow::{Context, Result};
use rustix::process::{getgid, getuid};
use std::fs;
use std::path::Path;
use std::process::Command;

const FILES: [&str; 2] = ["--volume=/etc/desktop/linux:/b:ro", "--volume=/etc/desktop/desktop:/run/desktop-program:ro"];
const PRIVILEGES: [&str; 2] = ["--cap-add=all", "--security-opt=unmask=all"]; // over its own container only
/// Else podman mounts its own files into /etc, which cannot be copied or replaced.
const OWN_ETC: [&str; 3] = ["--dns=none", "--no-hosts", "--no-hostname"];
const COPY: &str =
    "cd /; cp -a $(ls -A | grep -vxE 'proc|sys|dev|run|mnt') mnt/; cd mnt; mkdir -p proc sys dev run mnt";

/// `system`: an image and the packages to add to it, as in "docker.io/library/debian:trixie task-gnome-desktop"
pub fn install(system: &str) -> Result<()> {
    let (linux, new) = (home()?.join("linux"), home()?.join("linux.new"));
    let mut words = system.split_whitespace();
    let image = words.next().context("no image")?;
    run(podman(["unshare", "rm", "-rf"]).arg(&new))?;
    fs::create_dir(&new)?;
    let parts = ["root", "usr", "empty", "work", "journal"].map(|d| new.join(d));
    parts.iter().try_for_each(fs::create_dir)?;
    // 1 in "podman unshare" is root of the system
    run(podman(["unshare", "chown", "1:1"]).args(&parts))?;

    let volumes = ["root:/mnt", "usr:/mnt/usr"].map(|v| format!("--volume={}/{v}", new.display()));
    run(container().args(ids()).args(PRIVILEGES).args(OWN_ETC).args(volumes).args([
        "--entrypoint=sh",
        image,
        "-euc",
        COPY,
    ]))?;
    run(podman(["rmi", image]))?;
    run(inside(&new, &[]).args(["sh", "/b/install"]).args(words))?;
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
    let mut options = vec!["--user=0".to_owned()];
    for (kind, id, last) in [("uid", getuid().as_raw(), 65533), ("gid", getgid().as_raw(), 65535)] {
        options.push(format!("--{kind}map=0:1:{id}"));
        options.push(format!("--{kind}map={id}:0:1"));
        options.push(format!("--{kind}map={next}:{next}:{}", last - id, next = id + 1));
    }
    options
}
