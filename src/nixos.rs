//! NixOS as a user's system: into `nixos` of its place, as the user, on the host. Later: nixos-rebuild, in the desktop.
//!   root: / of the system    journal: its log    and for a shared store: share.rs
//! The system never sees that directory itself, only what is in it. So no link made in there can change what the host mounts.
use crate::nix::{self, Names, Nix};
use crate::share::{self, Shared};
use crate::util::{OWN_IDS, command, container, home, output, podman, run, user, write};
use anyhow::Result;
use rustix::process::getuid;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Command;

const IMAGE: &str = "docker.io/nixos/nix"; // forgotten again at the end
const FILES: &str = "--volume=/etc/desktop/nixos:/b:ro";

pub static STORE: Nix = Nix { store: "nix/store", make: share, needed, learn };

/// `image`: "nixos", or "nixos-unstable" for that channel, or another one, and a desktop that etc/desktop/nixos/build knows
pub fn install(image: &str, at: &Path) -> Result<()> {
    let (nixos, new) = (at.join("nixos"), at.join("nixos.new"));
    let root = new.join("root");
    fs::create_dir_all(new.join("journal"))?;
    fs::create_dir(&root)?;
    // 1 in "podman unshare" is root of the system
    run(podman(["unshare", "chown", "1:1"]).arg(&root).arg(new.join("journal")))?;
    let (user, uid) = (user()?, getuid().to_string());
    let (channel, desktop) = image.split_once(' ').unwrap_or((image, "sway"));
    if let Some(shared) = Shared::now(channel) {
        // All but the store
        share::install(&shared, &new)?;
        nix::install(&new)?;
        let from = shared.mine();
        run(nix::copy(&root).args(["bin", "etc", "root", "tmp"].map(|d| from.join(d))))?;
        run(nix::owner().args(["mkdir", "-p"]).arg(root.join("nix/store")))?;
        run(nix::copy(&root.join("nix")).arg(from.join("nix/var")))?;
        run(inside(&new, Some(&shared))?.args(["/bin/sh", "/b/build", &user, &uid, desktop, "copy"]))?;
    } else {
        download(channel, &root, &OWN_IDS, &user, &uid, desktop)?;
    }
    Ok(fs::rename(new, nixos)?)
}

/// A container on a system that does not run.
fn inside(nixos: &Path, shared: Option<&Shared>) -> Result<Command> {
    let mut inside = container();
    inside.args(OWN_IDS).arg(FILES).args(shared.map(|shared| shared.volume(nixos)).transpose()?);
    inside.arg("--rootfs").arg(nixos.join("root"));
    Ok(inside)
}

/// All of it, with Nix from its own image.
fn download(channel: &str, root: &Path, ids: &[&str], user: &str, uid: &str, desktop: &str) -> Result<()> {
    let root = root.display();
    let copy = "mkdir -p /mnt/etc/nixos /mnt/root; cp -a /nix /mnt/";
    run(container().args(ids).args([&format!("--volume={root}:/mnt"), IMAGE, "sh", "-euc", copy]))?;
    let volumes = ["nix:/nix", "etc/nixos:/etc/nixos", "root:/root"].map(|v| format!("--volume={root}/{v}"));
    run(container()
        .args(ids)
        .args(volumes)
        .args([FILES, IMAGE, "sh", "/b/build", user, uid, desktop, "new", channel]))?;
    run(podman(["rmi", IMAGE]))
}

/// As root, for a user called "user". Whether it is another one than `old`
fn share(name: &str, new: &Path, old: Option<&Path>, prune: bool) -> Result<bool> {
    let shell = |script: &[&str]| {
        run(container().args(share::IDS).args([FILES, "--rootfs"]).arg(new).arg("/bin/sh").args(script))
    };
    if let Some(old) = old {
        fs::create_dir(new.join("nix"))?;
        run(command("cp", ["-al"]).arg(old.join("nix/store")).arg(new.join("nix")))?;
        run(command("cp", ["-a"]).arg(old.join("nix/var")).arg(new.join("nix")))?;
        run(command("cp", ["-a", "-t"]).arg(new).args(["bin", "etc", "root", "tmp"].map(|d| old.join(d))))?;
        shell(&["/b/build", "user", "1000", "sway", if prune { "prune" } else { "update" }])?;
    } else {
        download(name, new, &share::IDS, "user", "1000", "sway")?;
        // What Nix needs to build in there: a shell, and its users
        fs::create_dir(new.join("bin"))?;
        fs::create_dir(new.join("tmp"))?;
        symlink("/nix/var/nix/profiles/system/sw/bin/sh", new.join("bin/sh"))?;
        let builders = 1..=32;
        let users: String = builders.clone().map(|i| format!("nixbld{i}:x:{}:30000::/:\n", 30000 + i)).collect();
        write(new.join("etc/passwd"), format!("root:x:0:0::/root:\n{users}"))?;
        let names: Vec<_> = builders.map(|i| format!("nixbld{i}")).collect();
        write(new.join("etc/group"), format!("nixbld:x:30000:{}\n", names.join(",")))?;
        share::chown(&["bin", "etc", "tmp"].map(|d| new.join(d)).each_ref().map(|d| d.as_path()))?;
    }
    shell(&["-c", "PATH=/nix/var/nix/profiles/system/sw/bin; nix-store --dump-db > /etc/nixos/paths"])?;
    // Locks, which only root may read
    let state = new.join("nix/var/nix");
    let _ = fs::remove_file(state.join("db/big-lock"));
    let _ = fs::remove_file(state.join("gc.lock"));
    let _ = fs::remove_dir_all(state.join("userpool"));

    let system = |of: &Path| {
        let profiles = of.join("nix/var/nix/profiles");
        fs::read_link(profiles.join(fs::read_link(profiles.join("system")).ok()?)).ok()
    };
    Ok(old.is_none_or(|old| system(old) != system(new)))
}

/// After a prune: collects the garbage, and tells what is left.
fn needed(nixos: &Path, shared: &Shared) -> Result<Names> {
    // Programs in the home may be roots too
    let home = format!("--volume={}:/home/{}", home()?.join("home").display(), user()?);
    let script = "PATH=/nix/var/nix/profiles/system/sw/bin; nix-collect-garbage >&2; nix-store --gc --print-live";
    let mut inside = container();
    inside.args(OWN_IDS).arg(home).arg(shared.volume(nixos)?).arg("--rootfs").arg(nixos.join("root"));
    let live = output(inside.args(["/bin/sh", "-euc", script]).stderr(std::process::Stdio::inherit()))?;
    Ok(live.lines().filter_map(|path| path.strip_prefix("/nix/store/")).map(str::to_owned).collect())
}

/// Tells Nix what the shared store has.
fn learn(nixos: &Path, shared: &Shared) -> Result<()> {
    let paths = format!("--volume={}/etc/nixos/paths:/paths:ro", shared.mine().display());
    let script = "PATH=/nix/var/nix/profiles/system/sw/bin; nix-store --load-db < /paths";
    let mut inside = container();
    inside.args(OWN_IDS).arg(paths).arg(shared.volume(nixos)?).arg("--rootfs").arg(nixos.join("root"));
    run(inside.args(["/bin/sh", "-euc", script]))
}
