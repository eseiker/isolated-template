//! namiOS as a user's system: into `namios` of its place, as the user, on the host. Later: nami, in the desktop.
//!   root: / of the system    store: /nix/store    os: its versions    journal: its log    and for a shared store: share.rs
//! The system never sees that directory itself, only what is in it. So no link made in there can change what the host mounts.
use crate::nix::{self, Names, Nix};
use crate::share::{self, Shared};
use crate::start::System;
use crate::util::{OWN_IDS, container, output, podman, read, run, user};
use anyhow::{Context, Result};
use rustix::process::getuid;
use std::fs;
use std::path::Path;

const IMAGE: &str = "docker.io/library/buildpack-deps:curl"; // forgotten again at the end
const FILES: &str = "--volume=/etc/desktop/namios:/b:ro";
const LIST: &str = "nami/state/db"; // what nami knows of its store
const PRIVILEGES: [&str; 2] = ["--cap-add=all", "--security-opt=unmask=all"]; // over its own container only

pub static STORE: Nix = Nix { store: "store", make: share, needed, learn };

pub fn install(at: &Path) -> Result<()> {
    let (namios, new) = (at.join("namios"), at.join("namios.new"));
    fs::create_dir(&new)?;
    let parts = ["root", "os", "journal"].map(|d| new.join(d));
    parts.iter().try_for_each(fs::create_dir)?;
    // 1 in "podman unshare" is root of the system
    run(podman(["unshare", "chown", "1:1"]).args(&parts))?;

    let new_ = new.display();
    let mut build = container();
    build.args(OWN_IDS).args(PRIVILEGES).arg(FILES);
    build.args(["root:/mnt", "os:/mnt/nami/os"].map(|v| format!("--volume={new_}/{v}")));
    if let Some(shared) = Shared::now("namios") {
        share::install(&shared, &new)?;
        nix::install(&new)?;
        build.arg(shared.volume(&new)?).arg(format!("--volume={}:/shared:ro", shared.mine().display()));
    } else {
        let store = new.join("store");
        fs::create_dir(&store)?;
        run(podman(["unshare", "chown", "1:1"]).arg(&store))?;
        build.arg(format!("--volume={new_}/store:/nix/store"));
    }
    run(build.args([IMAGE, "bash", "/b/build", &user()?, &getuid().to_string()]))?;
    run(podman(["rmi", IMAGE]))?;
    Ok(fs::rename(new, namios)?)
}

/// As root, for a user called "user": the store, and nami itself.
fn share(_: &str, new: &Path, old: Option<&Path>, prune: bool) -> Result<bool> {
    let volumes = [":/new", "/store:/nix/store"].map(|v| format!("--volume={}{v}", new.display()));
    let store = new.join("store");
    fs::create_dir(&store)?;
    share::chown(&[&store])?;
    let mut build = container();
    build
        .args(share::IDS)
        .args(PRIVILEGES)
        .args(volumes)
        .args([FILES, IMAGE, "bash", "/b/build", "user", "1000", "share"]);
    run(build)?;
    run(podman(["rmi", IMAGE]))?;
    match old {
        Some(old) => nix::reuse(&store, &old.join("store"), prune),
        None => Ok(true),
    }
}

/// After a prune: collects the garbage, and tells what is left.
fn needed(namios: &Path, shared: &Shared) -> Result<Names> {
    let mut inside = container();
    inside.args(OWN_IDS).args(PRIVILEGES).arg(shared.volume(namios)?);
    inside.arg(format!("--volume={}/os:/nami/os", namios.display()));
    run(inside.arg("--rootfs").arg(namios.join("root")).args(["/nami/bin/nami", "gc"]))?;
    let list = output(podman(["unshare", "ls"]).arg(namios.join("root").join(LIST)))?;
    Ok(list.lines().filter_map(|name| name.strip_suffix(".json")).map(str::to_owned).collect())
}

/// Tells nami what the shared store has: a file for each path.
fn learn(namios: &Path, shared: &Shared) -> Result<()> {
    let (from, to) = (shared.mine().join(LIST).join("."), namios.join("root").join(LIST));
    run(nix::copy(&to).arg("--update=none").arg(from))
}

/// The newest version, or the one that ~/system/namios/version names: there is no boot menu.
pub fn version() -> Result<String> {
    let versions = versions()?;
    let named = read(System::Namios.directory()?.join("version")).unwrap_or_default();
    let version = versions.iter().find(|v| *v == named.trim()).or(versions.last());
    version.cloned().context("there is no version of namiOS")
}

/// The oldest first.
fn versions() -> Result<Vec<String>> {
    let mut versions = Vec::new();
    for entry in fs::read_dir(System::Namios.directory()?.join("os"))? {
        let name = entry?.file_name().into_string().unwrap_or_default();
        versions.extend(name.strip_prefix("system-").and_then(|n| n.parse::<u32>().ok()));
    }
    versions.sort();
    Ok(versions.into_iter().map(|n| format!("system-{n}")).collect())
}

/// For the login screen, if the system ended with an error.
pub fn help() -> Result<String> {
    let versions = versions()?.join(" ");
    Ok(format!(
        "There are these versions of your namiOS: {versions}\nTo start another one, on a text console (Ctrl+Alt+F3): echo NAME > ~/system/namios/version"
    ))
}
