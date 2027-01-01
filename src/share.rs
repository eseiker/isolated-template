//! What the host keeps once for all users of a kind of system. In their encrypted home each has only what differs, as an overlay on top of it.
//! What to share, and how, is a Strategy, in nix.rs and bootc.rs. What is the same for all is here: the versions, who still needs them, the mounts.
//!
//! In /var/lib/NAME, where NAME is "nixos", "nixos-unstable" or another channel, "namios", or "bootc-" and an image:
//!   E.N: a complete one, the N-th since the prune at E. It has all that the earlier ones of that E have
//!   now: a link to the last
//!   users/E.*: an empty file for each user who needs one of E
//! A new one is a new directory, because one must not change under somebody's desktop. They share their files as hard links.
//!
//! At a login the host mounts /var/lib/NAME at /run/desktop/UID/NAME, with an ID map: the files have the owners that the user's system
//! knows. So the programs in there can treat them as any other. What they delete of the shared ones is only hidden from them.
//!
//! In the home, beside the rest of the system:
//!   shared: a link to the E.N below
use crate::start::System;
use crate::util::{command, first_id, output, run};
use anyhow::{Context, Result, bail};
use rustix::process::getuid;
use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{SystemTime, UNIX_EPOCH};

/// Root in the containers that make them is nobody on the host.
pub const IDS: [&str; 2] = ["--uidmap=0:2000000000:65536", "--gidmap=0:2000000000:65536"];

pub trait Strategy {
    /// Who owns on the disk what root of a user's system owns.
    fn owner(&self) -> u32 {
        2000000000
    }
    /// As root: fills `new`. `old` is the last one. Whether it has anything that the last one has not
    fn make(&self, system: &str, new: &Path, old: Option<&Path>, prune: bool) -> Result<bool>;
    /// As root: what `new` and the last ones of others have in common is on the disk once.
    fn join(&self, new: &Path, others: &[Shared]) -> Result<()>;
    /// The option of podman for a system in `home`, on top of `shared`.
    fn volume(&self, shared: &Path, home: &Path) -> String;
    /// As the user, after a prune: `home` gets what it still needs of the old one.
    fn bring(&self, home: &Path, old: &Shared, new: &Shared) -> Result<()>;
    /// As the user, before the first start on top of `shared`.
    fn renew(&self, home: &Path, shared: &Shared) -> Result<()>;
}

/// Under which the host shares it.
pub fn name(system: &str) -> String {
    match System::of(system) {
        System::Bootc if !system.starts_with("bootc-") => format!("bootc-{}", system.replace(['/', ':', '@'], "-")),
        _ => system.to_owned(),
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Shared {
    pub name: String,
    pub epoch: u64,
    number: u32,
}

impl Shared {
    /// From NAME/E.N at the end of a path.
    pub fn parse(path: &Path) -> Option<Shared> {
        let (epoch, number) = path.file_name()?.to_str()?.split_once('.')?;
        let name = path.parent()?.file_name()?.to_str()?.to_owned();
        Some(Shared { name, epoch: epoch.parse().ok()?, number: number.parse().ok()? })
    }

    pub fn now(name: &str) -> Option<Shared> {
        let all = all(name);
        Self::parse(&all.join(fs::read_link(all.join("now")).ok()?))
    }

    /// The last ones of all names.
    pub fn all() -> Result<Vec<Shared>> {
        let names = glob::glob("/var/lib/nixos*")?.chain(glob::glob("/var/lib/namios")?);
        let names = names.chain(glob::glob("/var/lib/bootc-*")?);
        Ok(names.flatten().filter_map(|all| Self::now(all.file_name()?.to_str()?)).collect())
    }

    fn versions(name: &str) -> Result<Vec<Shared>> {
        let entries = fs::read_dir(all(name))?.collect::<std::io::Result<Vec<_>>>()?;
        Ok(entries.iter().filter_map(|entry| Self::parse(&entry.path())).collect())
    }

    /// The last one of an E.
    pub fn newest(name: &str, epoch: u64) -> Result<Option<Shared>> {
        Ok(Self::versions(name)?.into_iter().filter(|v| v.epoch == epoch).max_by_key(|v| v.number))
    }

    fn version(&self) -> String {
        format!("{}.{}", self.epoch, self.number)
    }

    /// For root.
    pub fn path(&self) -> PathBuf {
        all(&self.name).join(self.version())
    }

    /// For a user.
    pub fn of(&self, uid: u32) -> PathBuf {
        mount_point(uid, &self.name).join(self.version())
    }

    pub fn mine(&self) -> PathBuf {
        self.of(getuid().as_raw())
    }

    pub fn system(&self) -> System {
        System::of(&self.name)
    }

    /// Whether somebody is logged in on it.
    fn mounted(&self) -> Result<bool> {
        let name = format!("/{}/{}/", self.name, self.version());
        let mut mounts = glob::glob("/proc/[0-9]*/mountinfo")?.flatten();
        Ok(mounts.any(|mounts| fs::read_to_string(mounts).is_ok_and(|text| text.contains(&name))))
    }

    /// Whether somebody has not moved from it to a later E.
    fn needed(&self) -> Result<bool> {
        Ok(Self::newest(&self.name, self.epoch)?.as_ref() == Some(self)
            && !marks(&self.name, &self.epoch.to_string())?.is_empty())
    }

    /// As a user: root keeps it from now on, or one after it.
    pub fn keep(&self) -> Result<()> {
        if !marks(&self.name, &self.epoch.to_string())?.iter().any(|mark| own(mark)) {
            output(command("mktemp", [all(&self.name).join(format!("users/{}.XXXXXX", self.epoch))]))?;
        }
        if !self.mine().is_dir() {
            bail!("The host has just changed what it shares. Log out, wait a moment and log in again");
        }
        Ok(())
    }

    fn strategy(&self) -> Result<&'static dyn Strategy> {
        self.system().strategy().with_context(|| format!("nothing to share: {}", self.name))
    }

    /// The option of podman for a system in `home`.
    pub fn volume(&self, home: &Path) -> Result<String> {
        Ok(self.strategy()?.volume(&self.mine(), home))
    }
}

fn all(name: &str) -> PathBuf {
    Path::new("/var/lib").join(name)
}

fn mount_point(uid: u32, name: &str) -> PathBuf {
    format!("/run/desktop/{uid}/{name}").into()
}

fn marks(name: &str, epoch: &str) -> Result<Vec<PathBuf>> {
    Ok(glob::glob(&format!("{}/users/{epoch}.*", all(name).display()))?.collect::<Result<_, _>>()?)
}

fn own(file: &Path) -> bool {
    fs::metadata(file).is_ok_and(|m| m.uid() == getuid().as_raw())
}

/// To root in the containers that make them.
pub fn chown(paths: &[&Path]) -> Result<()> {
    run(command("chown", ["-R", "2000000000:2000000000"]).args(paths))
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

/// As root: makes the first one, or the next.
///   update    the next has all of the last one
///   prune     it has only what it needs itself. Users bring home what they still need at their next login. Until all have, the old one stays
///   force     an update that does not wait for them any longer. Who has not moved has to install anew
pub fn share(system: &str, how: &str) -> Result<()> {
    let strategy = System::of(system).strategy().with_context(|| format!("nothing to share: {system}"))?;
    let name = name(system);
    let name = name.as_str();
    let prune = how == "prune";
    // Homes that share the disk take most of it at a login. It fails if there are none
    let _ = command("homectl", ["rebalance"]).stderr(Stdio::null()).status();
    let all = all(name);
    let users = all.join("users");
    fs::create_dir_all(&users)?;
    fs::set_permissions(&users, fs::Permissions::from_mode(0o1777))?;
    // A label that containers may start programs from
    run(command("chcon", ["-t", "container_file_t"]).arg(&all))?;
    let [new, dropped] = ["new", "drop"].map(|name| all.join(name));
    remove(&new)?;
    remove(&dropped)?;
    fs::create_dir(&new)?;
    if strategy.owner() != 0 {
        chown(&[&new])?;
    }

    let last = Shared::now(name);
    let old = last.as_ref().map(Shared::path);
    let made = strategy.make(system, &new, old.as_deref(), prune);
    if made.is_err() {
        remove(&new)?; // the disk may be full
    }
    let changed = made?;
    let now = match last.clone() {
        Some(last) if !prune && !changed => last,
        Some(last) if !prune => Shared { number: last.number + 1, ..last },
        _ => {
            let epoch = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
            Shared { name: name.to_owned(), epoch, number: 1 }
        }
    };
    if last.as_ref() == Some(&now) {
        println!("Nothing new");
        remove(&new)?;
    } else {
        let others: Vec<_> = Shared::all()?.into_iter().filter(|other| other.name != name).collect();
        if let Err(e) = strategy.join(&new, &others) {
            println!("It takes more room than it could: {e:#}");
        }
        fs::rename(&new, now.path())?;
        relink(now.version(), &all.join("now"))?;
    }

    for old in Shared::versions(name)?.into_iter().filter(|v| *v != now) {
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
    let mut waiting = BTreeSet::new();
    for mark in marks(name, "*")? {
        if Shared::epoch_of(&mark) != Some(now.epoch) {
            waiting.insert(output(command("stat", ["-c", "%U"]).arg(&mark))?);
        }
    }
    waiting.iter().for_each(|user| println!("Not moved yet: {user}"));
    Ok(())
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
    for shared in Shared::all()? {
        // As podman's "keep-id:size=65534": the user's own ID is the same in there, and the others follow each other
        let owner = shared.strategy()?.owner();
        let map = |kind: &str, first: u32, id: u32| {
            let (own, after) = (owner + id, owner + id + 1);
            format!("{kind}:{owner}:{first}:{id} {kind}:{own}:{id}:1 {kind}:{after}:{}:{}", first + id, 65533 - id)
        };
        let users = map("u", first_id("/etc/subuid", &user)?, uid);
        let groups = map("g", first_id("/etc/subgid", &user)?, output(command("id", ["-g", &user]))?.parse()?);
        let to = mount_point(uid, &shared.name);
        fs::create_dir_all(&to)?;
        let options = format!("ro,nosuid,nodev,X-mount.idmap={users} {groups}");
        run(command("mount", ["--bind", "-o", &options]).arg(all(&shared.name)).arg(to))?;
    }
    crate::bootc::mount_all(uid, &user)
}

/// After it has ended.
pub fn unmount(uid: u32) -> Result<()> {
    crate::bootc::unmount_all(uid)?;
    for mounted in glob::glob(&mount_point(uid, "*").display().to_string())?.flatten() {
        let _ = command("umount", ["--lazy"]).arg(&mounted).stderr(Stdio::null()).status();
        fs::remove_dir(mounted)?;
    }
    Ok(())
}

/// For a new system in `new`, on top of the shared one.
pub fn install(shared: &Shared, new: &Path) -> Result<()> {
    shared.keep()?;
    symlink(shared.mine(), new.join("shared"))?;
    // At its first start it learns what else is there
    Ok(fs::write(new.join("renew"), "")?)
}

/// As a user, without the system: the host need not keep anything for it.
pub fn forget(system: System) -> Result<()> {
    let names = match system {
        System::Linux => return Ok(()),
        System::Bootc => "bootc-*",
        System::Nixos => "nixos*",
        System::Namios => "namios",
    };
    for mark in marks(names, "*")?.iter().filter(|mark| own(mark)) {
        fs::remove_file(mark)?;
    }
    Ok(())
}

/// Before the system starts: the option of podman for what it shares, if it does.
pub fn start(system: System) -> Result<Option<String>> {
    let directory = system.directory()?;
    let link = directory.join("shared");
    let Some(had) = fs::read_link(&link).ok().and_then(|shared| Shared::parse(&shared)) else {
        return Ok(None);
    };
    let name = had.name;
    let gone = format!(
        "The host no longer has what your system needs. On a text console (Ctrl+Alt+F3), move {} away for a new one. Your settings are in there, in root/etc",
        directory.display()
    );
    let had = Shared::newest(&name, had.epoch)?.context(gone)?;
    let strategy = had.strategy()?;
    let mut now = Shared::now(&name).unwrap_or_else(|| had.clone());
    now.keep()?;
    if now.epoch != had.epoch {
        println!("Moving to the new shared store");
        if let Err(e) = strategy.bring(&directory, &had, &now) {
            println!("That failed, your system stays on the old one: {e:#}");
            now = had;
        }
    }
    let marker = directory.join("renew");
    if fs::read_link(&link)? != now.mine() || marker.exists() {
        fs::write(&marker, "")?;
        relink(now.mine(), &link)?;
        strategy.renew(&directory, &now)?;
        fs::remove_file(marker)?;
    }
    for mark in marks(&name, "*")? {
        if own(&mark) && Shared::epoch_of(&mark) != Some(now.epoch) {
            fs::remove_file(mark)?;
        }
    }
    now.volume(&directory).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse() {
        let shared = Shared::parse("/run/desktop/1000/nixos-unstable/1767000000.12".as_ref()).unwrap();
        assert_eq!((shared.epoch, shared.number), (1767000000, 12));
        assert_eq!(shared.path(), Path::new("/var/lib/nixos-unstable/1767000000.12"));
        assert_eq!(Shared::parse("/var/lib/nixos/new".as_ref()), None);
        assert_eq!(Shared::epoch_of("/var/lib/nixos/users/1767000000.aB3dEf".as_ref()), Some(1767000000));
    }
}
