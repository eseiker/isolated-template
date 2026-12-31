//! One /nix/store of the host for all users of NixOS, and one for namiOS. In their encrypted home each has only what differs, as an
//! overlay on top of the shared one.
//!
//! In /var/lib/NAME:
//!   E.N: a complete system, the N-th since the prune at E. Its store has all that the earlier ones of that E have
//!   now: a link to the last
//!   users/E.*: an empty file for each user who needs one of E
//! A new one is a new directory, because one must not change under somebody's desktop. They share their files as hard links.
//!
//! At a login the host mounts /var/lib/NAME at /run/desktop/UID/NAME, with an ID map: root of the user's system owns all of it. So the
//! programs in there can treat their store as any other. What they delete of the shared one is only hidden from them.
//!
//! In the home, beside the rest of the system:
//!   shared: a link to the E.N below    store: what only this user has    work: for the overlay
use crate::start::System;
use crate::util::{command, first_id, output, podman, run};
use anyhow::{Context, Result, bail};
use rustix::process::getuid;
use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

type Names = BTreeSet<String>;

/// Root in the containers that make them is nobody on the host.
pub const IDS: [&str; 2] = ["--uidmap=0:2000000000:65536", "--gidmap=0:2000000000:65536"];
const OWNER: u32 = 2000000000;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shared {
    system: System,
    epoch: u64,
    number: u32,
}

impl Shared {
    fn parse(system: System, path: &Path) -> Option<Shared> {
        let (epoch, number) = path.file_name()?.to_str()?.split_once('.')?;
        Some(Shared { system, epoch: epoch.parse().ok()?, number: number.parse().ok()? })
    }

    /// The one that a link leads to.
    fn linked(system: System, link: &Path) -> Option<Shared> {
        Self::parse(system, &fs::read_link(link).ok()?)
    }

    pub fn now(system: System) -> Option<Shared> {
        Self::linked(system, &all(system).join("now"))
    }

    fn versions(system: System) -> Result<Vec<Shared>> {
        let entries = fs::read_dir(all(system))?.collect::<std::io::Result<Vec<_>>>()?;
        Ok(entries.iter().filter_map(|entry| Self::parse(system, &entry.path())).collect())
    }

    /// The last one of an E.
    fn newest(system: System, epoch: u64) -> Result<Option<Shared>> {
        Ok(Self::versions(system)?.into_iter().filter(|v| v.epoch == epoch).max_by_key(|v| v.number))
    }

    fn name(&self) -> String {
        format!("{}.{}", self.epoch, self.number)
    }

    /// For root.
    pub fn path(&self) -> PathBuf {
        all(self.system).join(self.name())
    }

    /// For a user.
    pub fn mine(&self) -> PathBuf {
        mount_point(getuid().as_raw(), self.system).join(self.name())
    }

    /// Whether somebody is logged in on it.
    fn mounted(&self) -> Result<bool> {
        let name = format!("/{}/{}/", self.system.name(), self.name());
        let mut mounts = glob::glob("/proc/[0-9]*/mountinfo")?.flatten();
        Ok(mounts.any(|mounts| fs::read_to_string(mounts).is_ok_and(|text| text.contains(&name))))
    }

    /// Whether somebody has not moved from it to a later E.
    fn needed(&self) -> Result<bool> {
        Ok(Self::newest(self.system, self.epoch)? == Some(*self)
            && !marks(self.system, &self.epoch.to_string())?.is_empty())
    }

    /// As a user: root keeps it from now on, or one after it.
    pub fn keep(&self) -> Result<()> {
        if !marks(self.system, &self.epoch.to_string())?.iter().any(|mark| own(mark)) {
            output(command("mktemp", [all(self.system).join(format!("users/{}.XXXXXX", self.epoch))]))?;
        }
        if !self.mine().is_dir() {
            bail!("The host has just changed what it shares. Log out, wait a moment and log in again");
        }
        Ok(())
    }

    /// The option of podman for a system in `directory`.
    pub fn volume(&self, directory: &Path) -> String {
        let (shared, directory) = (store(self.system, &self.mine()), directory.display());
        format!("--volume={}:/nix/store:O,upperdir={directory}/store,workdir={directory}/work", shared.display())
    }
}

fn all(system: System) -> PathBuf {
    Path::new("/var/lib").join(system.name())
}

fn mount_point(uid: u32, system: System) -> PathBuf {
    format!("/run/desktop/{uid}/{}", system.name()).into()
}

fn store(system: System, shared: &Path) -> PathBuf {
    shared.join(if system == System::Nixos { "nix/store" } else { "store" })
}

fn marks(system: System, epoch: &str) -> Result<Vec<PathBuf>> {
    Ok(glob::glob(&format!("{}/users/{epoch}.*", all(system).display()))?.collect::<Result<_, _>>()?)
}

fn own(file: &Path) -> bool {
    fs::metadata(file).is_ok_and(|m| m.uid() == getuid().as_raw())
}

/// To root in the containers that make them.
pub fn chown(paths: &[&Path]) -> Result<()> {
    run(command("chown", ["-R", &format!("{OWNER}:{OWNER}")]).args(paths))
}

/// In one step.
fn relink(target: impl AsRef<Path>, link: &Path) -> Result<()> {
    let new = link.with_extension("new");
    let _ = fs::remove_file(&new);
    symlink(target, &new)?;
    Ok(fs::rename(new, link)?)
}

fn remove(directory: &Path) -> Result<()> {
    match fs::remove_dir_all(directory) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e).with_context(|| directory.display().to_string()),
        _ => Ok(()),
    }
}

pub fn names(directory: &Path) -> Result<Names> {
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

/// As root: makes the first one, or the next.
///   update    the next has all of the last one
///   prune     it has only what it needs itself. Users bring home what they still need at their next login. Until all have, the old one stays
///   force     an update that does not wait for them any longer. Who has not moved has to install anew
pub fn share(system: System, how: &str) -> Result<()> {
    // Homes that share the disk take most of it at a login. It fails if there are none
    let _ = command("homectl", ["rebalance"]).stderr(Stdio::null()).status();
    let all = all(system);
    let users = all.join("users");
    fs::create_dir_all(&users)?;
    fs::set_permissions(&users, fs::Permissions::from_mode(0o1777))?;
    // A label that containers may start programs from
    run(command("chcon", ["-t", "container_file_t"]).arg(&all))?;
    let [new, dropped] = ["new", "drop"].map(|name| all.join(name));
    remove(&new)?;
    remove(&dropped)?;
    fs::create_dir(&new)?;
    chown(&[&new])?;

    let last = Shared::now(system);
    let old = last.map(|last| last.path());
    let made = match system {
        System::Nixos => crate::nixos::share(&new, old.as_deref(), how == "prune"),
        System::Namios => crate::namios::share(&new).and_then(|()| match &old {
            Some(old) => reuse(system, &new, old, how == "prune"),
            None => Ok(true),
        }),
        System::Bootc => bail!("bootc systems have nothing to share"),
    };
    if made.is_err() {
        remove(&new)?; // the disk may be full
    }
    let changed = made?;
    let now = match last {
        Some(last) if how != "prune" && !changed => last,
        Some(last) if how != "prune" => Shared { number: last.number + 1, ..last },
        _ => Shared { system, epoch: SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(), number: 1 },
    };
    if Some(now) == last {
        println!("Nothing new");
        remove(&new)?;
    } else {
        fs::rename(&new, now.path())?;
        relink(now.name(), &all.join("now"))?;
    }

    for old in Shared::versions(system)?.into_iter().filter(|v| *v != now) {
        let busy = || Ok::<_, anyhow::Error>(old.mounted()? || how != "force" && old.needed()?);
        if !busy()? {
            // Out of reach first, and then another look: somebody may just have logged in
            fs::rename(old.path(), &dropped)?;
            if old.mounted()? {
                fs::rename(&dropped, old.path())?;
            } else {
                remove(&dropped)?;
            }
        }
    }
    let mut waiting = Names::new();
    for mark in marks(system, "*")? {
        if Shared::epoch_of(&mark) != Some(now.epoch) {
            waiting.insert(output(command("stat", ["-c", "%U"]).arg(&mark))?);
        }
    }
    waiting.iter().for_each(|user| println!("Not moved yet: {user}"));
    Ok(())
}

/// A new store takes what is also in the old one as hard links, and the rest too unless it is a prune. Whether anything is new
fn reuse(system: System, new: &Path, old: &Path, prune: bool) -> Result<bool> {
    let (new, old) = (store(system, new), store(system, old));
    let (had, has) = (names(&old)?, names(&new)?);
    each(&new, had.intersection(&has), || command("rm", ["-rf"]))?;
    let link = || {
        let mut link = command("cp", ["-al", "-t"]);
        link.arg(&new);
        link
    };
    each(&old, had.iter().filter(|name| !prune || has.contains(*name)), link)?;
    Ok(!has.is_subset(&had))
}

impl Shared {
    fn epoch_of(mark: &Path) -> Option<u64> {
        mark.file_name()?.to_str()?.split_once('.')?.0.parse().ok()
    }
}

/// As root, before a user's systemd starts: what is shared, as if root of their system owned it.
pub fn mount(uid: u32) -> Result<()> {
    let user = output(command("id", ["-un", &uid.to_string()]))?;
    unmount(uid)?;
    for system in [System::Nixos, System::Namios] {
        if Shared::now(system).is_none() {
            continue;
        }
        let (users, groups) = (first_id("/etc/subuid", &user)?, first_id("/etc/subgid", &user)?);
        let to = mount_point(uid, system);
        fs::create_dir_all(&to)?;
        let options = format!("ro,nosuid,nodev,X-mount.idmap=u:{OWNER}:{users}:1 g:{OWNER}:{groups}:1");
        run(command("mount", ["--bind", "-o", &options]).arg(all(system)).arg(to))?;
    }
    Ok(())
}

/// After it has ended.
pub fn unmount(uid: u32) -> Result<()> {
    for system in [System::Nixos, System::Namios] {
        let mounted = mount_point(uid, system);
        if mounted.exists() {
            let _ = command("umount", ["--lazy"]).arg(&mounted).stderr(Stdio::null()).status();
            fs::remove_dir(mounted)?;
        }
    }
    Ok(())
}

/// The directories for a new system on top of the shared one.
pub fn install(shared: Shared, new: &Path) -> Result<()> {
    shared.keep()?;
    for part in ["store", "work"] {
        fs::create_dir(new.join(part))?;
    }
    // 1 in "podman unshare" is root of the system
    run(podman(["unshare", "chown", "1:1"]).arg(new.join("store")))?;
    symlink(shared.mine(), new.join("shared"))?;
    // At its first start it learns what else is in the shared store
    Ok(fs::write(new.join("renew"), "")?)
}

/// As a user, without the system: the host need not keep anything for it.
pub fn forget(system: System) -> Result<()> {
    for mark in marks(system, "*")?.iter().filter(|mark| own(mark)) {
        fs::remove_file(mark)?;
    }
    Ok(())
}

/// Before the system starts: the option of podman for its store, if it is on top of a shared one.
pub fn start(system: System) -> Result<Option<String>> {
    let directory = system.directory()?;
    let link = directory.join("shared");
    let Some(had) = Shared::linked(system, &link) else {
        return Ok(None);
    };
    let gone = format!(
        "The host no longer has what your system needs. On a text console (Ctrl+Alt+F3), move {} away for a new one. Your settings are in there, in root/etc",
        directory.display()
    );
    let had = Shared::newest(system, had.epoch)?.context(gone)?;
    let mut now = Shared::now(system).unwrap_or(had);
    now.keep()?;
    if now.epoch != had.epoch {
        println!("Moving to the new shared store");
        if let Err(e) = bring(&directory, had, now) {
            println!("That failed, your system stays on the old one: {e:#}");
            now = had;
        }
    }
    let marker = directory.join("renew");
    if fs::read_link(&link)? != now.mine() || marker.exists() {
        fs::write(&marker, "")?;
        relink(now.mine(), &link)?;
        renew(&directory, now)?;
        fs::remove_file(marker)?;
    }
    for mark in marks(system, "*")? {
        if own(&mark) && Shared::epoch_of(&mark) != Some(now.epoch) {
            fs::remove_file(mark)?;
        }
    }
    Ok(Some(now.volume(&directory)))
}

/// After a prune: what the system still needs of the old store, and the new one lacks, comes into the home.
fn bring(directory: &Path, old: Shared, new: Shared) -> Result<()> {
    let needed: Names = match old.system {
        System::Nixos => crate::nixos::needed(directory, old)?,
        _ => crate::namios::needed(directory, old)?,
    };
    let there: Names = &names(&directory.join("store"))? | &names(&store(new.system, &new.mine()))?;
    let part = directory.join("part");
    run(podman(["unshare", "rm", "-rf"]).arg(&part))?;
    fs::create_dir(&part)?;
    run(podman(["unshare", "chown", "1:1"]).arg(&part))?;
    each(&store(old.system, &old.mine()), needed.difference(&there), || copy(&part))?;
    each(&part, &names(&part)?, || {
        let mut finish = podman(["unshare", "mv", "-t"]);
        finish.arg(directory.join("store"));
        finish
    })?;
    rustix::fs::sync();
    run(podman(["unshare", "rm", "-rf"]).arg(part))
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

/// On top of another shared store, while nothing runs on it: what that one has goes from the own part, and the system learns of it.
fn renew(directory: &Path, shared: Shared) -> Result<()> {
    let own = directory.join("store");
    let both = &names(&own)? & &names(&store(shared.system, &shared.mine()))?;
    each(&own, &both, || podman(["unshare", "rm", "-rf"]))?;
    match shared.system {
        System::Nixos => crate::nixos::learn(directory, shared),
        _ => crate::namios::learn(directory, shared),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse() {
        let shared = Shared::parse(System::Nixos, "/run/desktop/1000/nixos/1767000000.12".as_ref()).unwrap();
        assert_eq!((shared.epoch, shared.number), (1767000000, 12));
        assert_eq!(shared.path(), Path::new("/var/lib/nixos/1767000000.12"));
        assert_eq!(Shared::parse(System::Nixos, "/var/lib/nixos/new".as_ref()), None);
        assert_eq!(Shared::epoch_of("/var/lib/nixos/users/1767000000.aB3dEf".as_ref()), Some(1767000000));
    }

    #[test]
    fn stores_are_reused() {
        let base = std::env::temp_dir().join(format!("reuse-{}", std::process::id()));
        let (old, new) = (base.join("old"), base.join("new"));
        for file in ["old/store/a/x", "old/store/b/x", "new/store/b/x", "new/store/c/x"] {
            fs::create_dir_all(base.join(file).parent().unwrap()).unwrap();
            fs::write(base.join(file), "x").unwrap();
        }
        let inode = |file: &str| fs::metadata(base.join(file)).unwrap().ino();
        assert!(reuse(System::Namios, &new, &old, true).unwrap());
        assert_eq!(names(&new.join("store")).unwrap().into_iter().collect::<Vec<_>>(), ["b", "c"]);
        assert_eq!(inode("old/store/b/x"), inode("new/store/b/x"));
        assert!(reuse(System::Namios, &new, &old, false).unwrap());
        assert_eq!(names(&new.join("store")).unwrap().into_iter().collect::<Vec<_>>(), ["a", "b", "c"]);
        fs::remove_dir_all(base).unwrap();
    }
}
