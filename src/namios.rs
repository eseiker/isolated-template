//! namiOS as a user's system: into ~/namios, as the user, on the host. Later: nami, in the desktop.
//!   root: / of the system    store: /nix/store    os: its versions    journal: its log
//! The system never sees ~/namios itself, only what is in it. So no link made in there can change what the host mounts.
use crate::util::{OWN_IDS, SEED_IDS, SEED_OWNER, command, container, home, podman, read, run, runtime, user, write};
use anyhow::{Context, Result};
use rustix::process::getuid;
use std::fs;
use std::path::Path;

const IMAGE: &str = "docker.io/library/buildpack-deps:curl"; // forgotten again at the end
const SEED: &str = "/var/lib/namios/seed";
const PRIVILEGES: [&str; 2] = ["--cap-add=all", "--security-opt=unmask=all"]; // over its own container only

pub fn install() -> Result<()> {
    let (namios, new) = (home()?.join("namios"), home()?.join("namios.new"));
    run(podman(["unshare", "rm", "-rf"]).arg(&new))?;
    fs::create_dir(&new)?;
    let parts = ["root", "store", "os", "journal"].map(|d| new.join(d));
    parts.iter().try_for_each(fs::create_dir)?;
    // 1 in "podman unshare" is root of the system
    run(podman(["unshare", "chown", "1:1"]).args(&parts))?;

    let new_ = new.display();
    let mut build = container();
    build.args(OWN_IDS).args(PRIVILEGES).arg("--volume=/etc/desktop/namios:/b:ro");
    build.args(["root:/mnt", "os:/mnt/nami/os", "store:/nix/store"].map(|v| format!("--volume={new_}/{v}")));
    let seed = Path::new(SEED);
    if seed.is_dir() {
        crate::nixos::copy_seed(&seed.join("store"), &new.join("store"))?;
        build.arg(format!("--volume={SEED}:/seed:ro"));
    }
    run(build.args([IMAGE, "bash", "/b/build", &user()?, &getuid().to_string()]))?;
    run(podman(["rmi", IMAGE]))?;
    Ok(fs::rename(new, namios)?)
}

/// As root, for a user called "user": the store, and nami itself.
pub fn seed(new: &Path) -> Result<()> {
    fs::create_dir(new.join("store"))?;
    run(command("chown", ["-R", SEED_OWNER]).arg(new))?;
    let volumes = [format!("--volume={}:/new", new.display()), format!("--volume={}/store:/nix/store", new.display())];
    run(container().args(SEED_IDS).args(PRIVILEGES).args(volumes).args([
        "--volume=/etc/desktop/namios:/b:ro",
        IMAGE,
        "bash",
        "/b/build",
        "user",
        "1000",
        "seed",
    ]))?;
    run(podman(["rmi", IMAGE]))
}

/// The newest version, or the one that ~/namios/version names: there is no boot menu.
pub fn start() -> Result<()> {
    crate::nixos::start("namios")?;
    let versions = versions()?;
    let named = read(home()?.join("namios/version")).unwrap_or_default();
    let version = versions.iter().find(|v| *v == named.trim()).or(versions.last());
    let version = version.context("there is no version of namiOS")?;
    write(runtime()?.join("namios/system"), format!("SYSTEM={version}\n"))
}

/// The oldest first.
fn versions() -> Result<Vec<String>> {
    let mut versions = Vec::new();
    for entry in fs::read_dir(home()?.join("namios/os"))? {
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
        "There are these versions of your namiOS: {versions}\nTo start another one, on a text console (Ctrl+Alt+F3): echo NAME > ~/namios/version"
    ))
}
