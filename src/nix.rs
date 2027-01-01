//! The strategy for what has a /nix/store: the shared one, and on top of it what only the user has. All have the names of their programs in
//! it, so what came into one of the two can go from the other.
use crate::share::{Shared, Strategy};
use crate::start::System;
use crate::util::{command, podman, run};
use anyhow::{Context, Result};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::Command;

pub type Names = BTreeSet<String>;

/// What is different for NixOS and namiOS.
pub struct Nix {
    /// Where the store is in a shared one
    pub store: &'static str,
    /// See Strategy::make
    pub make: fn(&str, &Path, Option<&Path>, bool) -> Result<bool>,
    /// As the user, after a prune: collects the garbage, and tells what is left
    pub needed: fn(&Path, &Shared) -> Result<Names>,
    /// As the user: tells the system what the shared store has
    pub learn: fn(&Path, &Shared) -> Result<()>,
}

impl Strategy for Nix {
    fn make(&self, name: &str, new: &Path, old: Option<&Path>, prune: bool) -> Result<bool> {
        (self.make)(name, new, old, prune)
    }

    /// Files that are also in other stores, or twice in it, become hard links. Only the new one changes: those that came before have the
    /// priority, and went through this themselves.
    fn join(&self, new: &Path, others: &[Shared]) -> Result<()> {
        let others = others.iter().filter_map(|other| Some(other.path().join(stored(other.system())?)));
        let new = new.join(self.store);
        run(command("hardlink", ["--quiet", "--ignore-time", "--prioritize-trees"]).args(others).arg(new))
    }

    fn volume(&self, shared: &Path, home: &Path) -> String {
        let (shared, home) = (shared.join(self.store), home.display());
        format!("--volume={}:/nix/store:O,upperdir={home}/store,workdir={home}/work", shared.display())
    }

    /// What the system still needs of the old store, and the new one lacks, comes into the home.
    fn bring(&self, home: &Path, old: &Shared, new: &Shared) -> Result<()> {
        let needed = (self.needed)(home, old)?;
        let there: Names = &names(&home.join("store"))? | &names(&new.mine().join(self.store))?;
        let part = home.join("part");
        run(podman(["unshare", "rm", "-rf"]).arg(&part))?;
        fs::create_dir(&part)?;
        run(podman(["unshare", "chown", "1:1"]).arg(&part))?;
        each(&old.mine().join(self.store), needed.difference(&there), || copy(&part))?;
        each(&part, &names(&part)?, || {
            let mut finish = podman(["unshare", "mv", "-t"]);
            finish.arg(home.join("store"));
            finish
        })?;
        rustix::fs::sync();
        run(podman(["unshare", "rm", "-rf"]).arg(part))
    }

    /// While nothing runs on it: what the shared store has goes from the own part.
    fn renew(&self, home: &Path, shared: &Shared) -> Result<()> {
        let own = home.join("store");
        let both = &names(&own)? & &names(&shared.mine().join(self.store))?;
        each(&own, &both, || podman(["unshare", "rm", "-rf"]))?;
        (self.learn)(home, shared)
    }
}

fn stored(system: System) -> Option<&'static str> {
    match system {
        System::Nixos => Some(crate::nixos::STORE.store),
        System::Namios => Some(crate::namios::STORE.store),
        System::Bootc | System::Linux => None,
    }
}

/// The directories for a new system on top of a shared one.
pub fn install(new: &Path) -> Result<()> {
    for part in ["store", "work"] {
        fs::create_dir(new.join(part))?;
    }
    // 1 in "podman unshare" is root of the system
    run(podman(["unshare", "chown", "1:1"]).arg(new.join("store")))
}

fn names(directory: &Path) -> Result<Names> {
    let entries = fs::read_dir(directory).with_context(|| directory.display().to_string())?;
    Ok(entries.map(|entry| Ok(entry?.file_name().into_string().unwrap_or_default())).collect::<std::io::Result<_>>()?)
}

/// Runs `command` in `directory` with the names, as often as it takes.
fn each<'a>(
    directory: &Path,
    names: impl IntoIterator<Item = &'a String>,
    command: impl Fn() -> Command,
) -> Result<()> {
    let names: Vec<String> = names.into_iter().map(|name| format!("./{name}")).collect();
    for part in names.chunks(1000) {
        run(command().args(part).current_dir(directory))?;
    }
    Ok(())
}

/// A new store takes what is also in the old one as hard links, and the rest too unless it is a prune. Whether anything is new
pub fn reuse(new: &Path, old: &Path, prune: bool) -> Result<bool> {
    let (had, has) = (names(old)?, names(new)?);
    each(new, had.intersection(&has), || command("rm", ["-rf"]))?;
    let link = || {
        let mut link = command("cp", ["-al", "-t"]);
        link.arg(new);
        link
    };
    each(old, had.iter().filter(|name| !prune || has.contains(*name)), link)?;
    Ok(!has.is_subset(&had))
}

/// The start of a command that runs as root of the user's system. The home around it is closed to that one, hence the capability.
pub fn owner() -> Command {
    let mut owner = podman(["unshare", "setpriv", "--reuid=1", "--regid=1", "--clear-groups"]);
    owner.args(["--inh-caps=+dac_override", "--ambient-caps=+dac_override"]);
    owner
}

/// Copies into a directory as root of the user's system.
pub fn copy(to: &Path) -> Command {
    let mut copy = owner();
    copy.args(["cp", "-R", "--preserve=mode,timestamps,links", "-t"]).arg(to);
    copy
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    #[test]
    fn stores_are_reused() {
        let base = std::env::temp_dir().join(format!("reuse-{}", std::process::id()));
        let (old, new) = (base.join("old"), base.join("new"));
        for file in ["old/store/a/x", "old/store/b/x", "new/store/b/x", "new/store/c/x"] {
            fs::create_dir_all(base.join(file).parent().unwrap()).unwrap();
            fs::write(base.join(file), "x").unwrap();
        }
        let inode = |file: &str| fs::metadata(base.join(file)).unwrap().ino();
        assert!(reuse(&new.join("store"), &old.join("store"), true).unwrap());
        assert_eq!(names(&new.join("store")).unwrap().into_iter().collect::<Vec<_>>(), ["b", "c"]);
        assert_eq!(inode("old/store/b/x"), inode("new/store/b/x"));
        assert!(reuse(&new.join("store"), &old.join("store"), false).unwrap());
        assert_eq!(names(&new.join("store")).unwrap().into_iter().collect::<Vec<_>>(), ["a", "b", "c"]);
        fs::remove_dir_all(base).unwrap();
    }
}
