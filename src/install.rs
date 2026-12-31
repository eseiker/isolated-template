//! The first time: a system into the home, as the user, on the host.
use crate::start::System;
use crate::util::{command, home, read, run, user};
use anyhow::{Context, Result, bail};
use rustix::mount::{MountFlags, MountPropagationFlags, mount, mount_bind_recursive, mount_change};
use rustix::process::{getgid, getuid};
use std::path::Path;
use std::process::Command;
use std::{env, fs};

/// `image`: a bootc image, `nixos` or `namios`
pub fn install(image: &str) -> Result<()> {
    let desktop_home = home()?.join("home");
    if !desktop_home.exists() {
        run(command("cp", ["-r", "/etc/skel"]).arg(&desktop_home))?;
    }
    if let Some(system) = System::installed()? {
        bail!("there is one already: {}", system.directory()?.display());
    }
    println!("Installing {image}");
    match image {
        "nixos" => crate::nixos::install(),
        "namios" => crate::namios::install(),
        _ => bootc(image),
    }
}

/// What "bootc install" does: an ostree sysroot, which bootc in the desktop then updates.
fn bootc(image: &str) -> Result<()> {
    let sysroot = System::Bootc.directory()?;
    let new = sysroot.with_extension("new");
    let ids = Ids::own()?;
    let program = env::current_exe()?;
    if new.exists() {
        run(ids.enter().args(["rm", "-rf"]).arg(&new))?;
    }
    fs::create_dir(&new)?;
    run(ids.enter().args(["chown", "0:0"]).arg(&new))?;
    run(ids.enter().arg(program).arg("install-bootc").arg(&new).arg(image)).with_context(|| {
        format!("{image} is not installed. If it says \"Invalid argument\", an administrator has to run \"sudo /etc/desktop/desktop labels {image}\" once")
    })?;
    Ok(fs::rename(new, sysroot)?)
}

/// The rest of it, as root of the user's IDs.
pub fn bootc_inside(sysroot: &Path, image: &str) -> Result<()> {
    // In a /run without what tells that the host is an ostree system, but with its DNS
    mount_change("/", MountPropagationFlags::PRIVATE | MountPropagationFlags::REC)?;
    mount("none", "/tmp", "tmpfs", MountFlags::empty(), None)?;
    fs::create_dir("/tmp/systemd")?;
    mount_bind_recursive("/run/systemd", "/tmp/systemd")?;
    mount_bind_recursive("/tmp", "/run")?;

    let tool = |program: &str, args: &[&str]| run(command(program, args).env("HOME", "/run"));
    let path = sysroot.to_str().context("the home has a strange name")?;
    tool("ostree", &["admin", "init-fs", "--modern", path])?;
    tool("ostree", &["admin", "os-init", "default", "--sysroot", path])?;
    tool("ostree", &["config", "--repo", &format!("{path}/ostree/repo"), "set", "sysroot.bootloader", "none"])?;
    let from = format!("ostree-unverified-registry:{image}");
    let deploy = ["internals", "ostree-container", "image", "deploy", "--stateroot", "default"];
    tool("bootc", &[&deploy[..], &["--sysroot", path, "--imgref", &from]].concat())?;
    Ok(fs::create_dir_all(sysroot.join("ostree/deploy/default/var/home"))?)
}

/// The IDs of the user's container, `keep-id:size=65534`: files get the owners that it sees.
struct Ids(Vec<String>);

impl Ids {
    fn own() -> Result<Ids> {
        let name = user()?;
        let mut options = Vec::new();
        let kinds = [("users", "/etc/subuid", getuid().as_raw()), ("groups", "/etc/subgid", getgid().as_raw())];
        for (kind, file, id) in kinds {
            let text = read(file)?;
            let first = text
                .lines()
                .find_map(|line| line.strip_prefix(&name)?.strip_prefix(':')?.split(':').next()?.parse::<u32>().ok());
            let first = first.with_context(|| format!("{name} is not in {file}"))?;
            options.push(format!("--map-{kind}=0:{first}:{id}"));
            options.push(format!("--map-{kind}={id}:{id}:1"));
            options.push(format!("--map-{kind}={}:{}:{}", id + 1, first + id, 65533 - id));
        }
        Ok(Ids(options))
    }

    /// The start of a command that runs as root of them.
    fn enter(&self) -> Command {
        let mut unshare = command("unshare", ["--user", "--mount", "--setuid=0", "--setgid=0"]);
        unshare.args(&self.0);
        unshare
    }
}
