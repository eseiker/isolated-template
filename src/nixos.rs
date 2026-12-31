//! NixOS as a user's system: into ~/nixos, as the user, on the host. Later: nixos-rebuild, in the desktop.
//!   root: / of the system    journal: its log
//! The system never sees ~/nixos itself, only what is in it. So no link made in there can change what the host mounts.
use crate::util::{OWN_IDS, SEED_IDS, SEED_OWNER, command, container, home, podman, run, runtime, user, write};
use anyhow::Result;
use rustix::process::getuid;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

const IMAGE: &str = "docker.io/nixos/nix"; // forgotten again at the end
const SEED: &str = "/var/lib/nixos/seed";

pub fn install() -> Result<()> {
    let (nixos, new) = (home()?.join("nixos"), home()?.join("nixos.new"));
    let root = new.join("root");
    run(podman(["unshare", "rm", "-rf"]).arg(&new))?;
    fs::create_dir_all(new.join("journal"))?;
    fs::create_dir(&root)?;
    // 1 in "podman unshare" is root of the system
    run(podman(["unshare", "chown", "1:1"]).arg(&root).arg(new.join("journal")))?;
    if Path::new(SEED).is_dir() {
        copy_seed(Path::new(SEED), &root)?;
        let mut build = container();
        build.args(OWN_IDS).args(["--volume=/etc/desktop/nixos:/b:ro", "--rootfs"]).arg(&root);
        run(build.args(["/bin/sh", "/b/build", &user()?, &getuid().to_string()]))?;
    } else {
        download(&root, &OWN_IDS, &user()?, getuid().as_raw())?;
    }
    Ok(fs::rename(new, nixos)?)
}

/// All of it, with Nix from its own image.
fn download(root: &Path, ids: &[&str], user: &str, uid: u32) -> Result<()> {
    let root = root.display();
    let copy = "mkdir -p /mnt/etc/nixos /mnt/root; cp -a /nix /mnt/";
    run(container().args(ids).args([&format!("--volume={root}:/mnt"), IMAGE, "sh", "-euc", copy]))?;
    let volumes = ["nix:/nix", "etc/nixos:/etc/nixos", "root:/root"].map(|v| format!("--volume={root}/{v}"));
    run(container().args(ids).args(volumes).args([
        "--volume=/etc/desktop/nixos:/b:ro",
        IMAGE,
        "sh",
        "/b/build",
        user,
        &uid.to_string(),
    ]))?;
    run(podman(["rmi", IMAGE]))
}

/// As the user, with the owners that their system sees.
pub fn copy_seed(from: &Path, to: &Path) -> Result<()> {
    let copy = ["cp", "-R", "--preserve=mode,timestamps,links", "--reflink=auto"];
    run(podman(["unshare", "setpriv", "--reuid=1", "--regid=1", "--clear-groups"])
        .args(copy)
        .arg(from.join("."))
        .arg(".")
        .current_dir(to))
}

/// As root, for a user called "user".
pub fn seed(new: &Path) -> Result<()> {
    run(command("chown", [SEED_OWNER]).arg(new))?;
    download(new, &SEED_IDS, "user", 1000)?;
    // What Nix needs to build in there: a shell, and its users
    fs::create_dir(new.join("bin"))?;
    fs::create_dir(new.join("tmp"))?;
    symlink("/nix/var/nix/profiles/system/sw/bin/sh", new.join("bin/sh"))?;
    let builders = 1..=32;
    let users: String = builders.clone().map(|i| format!("nixbld{i}:x:{}:30000::/:\n", 30000 + i)).collect();
    write(new.join("etc/passwd"), format!("root:x:0:0::/root:\n{users}"))?;
    let names: Vec<_> = builders.map(|i| format!("nixbld{i}")).collect();
    write(new.join("etc/group"), format!("nixbld:x:30000:{}\n", names.join(",")))?;
    // Locks, which only root may read
    let state = new.join("nix/var/nix");
    let _ = fs::remove_file(state.join("db/big-lock"));
    let _ = fs::remove_file(state.join("gc.lock"));
    let _ = fs::remove_dir_all(state.join("userpool"));
    Ok(())
}

/// The login, for the desktop in there. Not as variables of the container: all of its services would take themselves for a part of it
pub fn start(system: &str) -> Result<()> {
    let login: String = std::env::vars()
        .filter(|(name, _)| name.starts_with("XDG_SE"))
        .map(|(name, value)| format!("{name}={value}\n"))
        .collect();
    write(runtime()?.join(system).join("env"), login)
}
