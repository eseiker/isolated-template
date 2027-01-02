//! A bootc image as a user's system: into `sysroot` of its place, as the user, on the host. Later: bootc, in the desktop.
//!
//! The strategy for sharing one: the host keeps an ostree repository with the image. Files that are also in other images are hard links
//! there. The sysroot is then an overlay on top of it, and that directory has, beside what share.rs puts there:
//!   own: what only the user has: a newer image, /etc, /var    work: for the overlay
//! For a new version ostree makes links to the files of its repository. An overlay that copied each of them into the home first would share
//! nothing, so this one copies only owner, mode and labels (metacopy). Only root of the host can mount that, before the user's systemd starts.
use crate::share::{self, Shared, Strategy};
use crate::start::{Entry, System};
use crate::util::{command, first_id, output, read, run, user};
use anyhow::{Context, Result, bail};
use rustix::fs::{CWD, Dir, Gid, Mode, OFlags, ResolveFlags, Uid, fchown, mkdirat, openat2, readlinkat};
use rustix::mount::{MountFlags, MountPropagationFlags, UnmountFlags};
use rustix::mount::{mount, mount_bind_recursive, mount_change, unmount};
use rustix::process::{getgid, getuid};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

const OBJECTS: &str = "ostree/repo/objects";

/// What "bootc install" does: an ostree sysroot, which bootc in the desktop then updates.
pub fn install(image: &str, at: &Path) -> Result<()> {
    let sysroot = at.join("sysroot");
    let ids = Ids::own()?;
    let inside = |sysroot: &Path| {
        run(ids.enter().arg(env::current_exe()?).arg("install-bootc").arg(sysroot).arg(image)).with_context(|| {
            format!("{image} is not installed. If it says \"Invalid argument\", an administrator has to run \"sudo /etc/desktop/desktop labels {image}\" once")
        })
    };
    let name = share::name(image);
    let mounted = mount_point(getuid().as_raw(), &name);
    if let Ok(link) = fs::read_link(mounted.with_added_extension("on")) {
        let parts = at.with_file_name(&name);
        if !parts.is_dir() {
            bail!("You had this one just before. Log out and in again, then it can be installed anew");
        }
        let shared = Shared::parse(&link).context("no version")?;
        shared.keep()?;
        // What a try before this one left
        run(ids.enter().args(["sh", "-c", "rm -rf \"$1\"/ostree/deploy/* \"$1\"/boot/*", "-"]).arg(&mounted))?;
        inside(&mounted)?;
        let _ = fs::remove_file(parts.join("shared"));
        symlink(link, parts.join("shared"))?;
        return Ok(fs::rename(parts, sysroot)?);
    }
    let new = sysroot.with_extension("new");
    fs::create_dir(&new)?;
    run(ids.enter().args(["chown", "0:0"]).arg(&new))?;
    inside(&new)?;
    Ok(fs::rename(new, sysroot)?)
}

/// The rest of it, as root of the user's IDs. For a shared one, `pull`: as root, only what can be downloaded.
pub fn inside(sysroot: &Path, image: &str, pull: bool) -> Result<()> {
    // In a /run without what tells that the host is an ostree system, but with its DNS
    mount_change("/", MountPropagationFlags::PRIVATE | MountPropagationFlags::REC)?;
    mount("none", "/tmp", "tmpfs", MountFlags::empty(), None)?;
    // and with the sysroot, if it is on top of a shared one, and the programs of NixOS
    for kept in ["systemd", "desktop", "current-system"].iter().filter(|kept| Path::new("/run").join(kept).exists()) {
        fs::create_dir(Path::new("/tmp").join(kept))?;
        mount_bind_recursive(Path::new("/run").join(kept), Path::new("/tmp").join(kept))?;
    }
    mount_bind_recursive("/tmp", "/run")?;

    // In a unit of systemd a new bootc downloads as "nobody", whom these IDs do not have
    let tool =
        |program: &str, args: &[&str]| run(command(program, args).env("HOME", "/run").env_remove("INVOCATION_ID"));
    let path = sysroot.to_str().context("the home has a strange name")?;
    let repo = format!("{path}/ostree/repo");
    if !Path::new(&repo).exists() {
        tool("ostree", &["admin", "init-fs", "--modern", path])?;
        tool("ostree", &["config", "--repo", &repo, "set", "sysroot.bootloader", "none"])?;
    }
    let from = format!("ostree-unverified-registry:{image}");
    if pull {
        return tool("bootc", &["internals", "ostree-container", "image", "pull", &repo, &from]);
    }
    tool("ostree", &["admin", "os-init", "default", "--sysroot", path])?;
    let deploy = ["internals", "ostree-container", "image", "deploy", "--stateroot", "default"];
    tool("bootc", &[&deploy[..], &["--sysroot", path, "--imgref", &from]].concat())?;
    Ok(fs::create_dir_all(sysroot.join("ostree/deploy/default/var/home"))?)
}

/// Where the sysroot of a system is, and its /var. Programs in there use overlays in it, which cannot be on top of another one.
fn sysroot(system: &Path) -> Result<(PathBuf, PathBuf)> {
    let var = "ostree/deploy/default/var";
    let Ok(link) = fs::read_link(system.join("shared")) else {
        return Ok((system.to_owned(), system.join(var)));
    };
    let shared = Shared::parse(&link).context("no version")?;
    Ok((mounted(system, &shared.name), system.join("own").join(var)))
}

/// Root mounted it by its number. Or, if it was installed since then, as the one for a new system.
fn mounted(system: &Path, name: &str) -> PathBuf {
    let id = system.parent().and_then(|at| at.file_name()?.to_str()).unwrap_or_default();
    let own = mount_point(getuid().as_raw(), id);
    if own.exists() { own } else { mount_point(getuid().as_raw(), name) }
}

/// What the initramfs does in a boot: find the deployment to start.
pub fn start() -> Result<()> {
    let (sysroot, var) = sysroot(&System::Bootc.directory()?)?;
    let deployment = Entry::newest(&sysroot.join("boot"))?.deployment(&sysroot)?;
    // Programs in the desktop can write to the sysroot. A link that they left there must not lead to the user's files out here
    for path in [&deployment, &deployment.join("etc"), &sysroot.join("boot"), &var] {
        if !path.is_dir() || fs::canonicalize(path)? != *path {
            bail!("leads out of your system: {}", path.display());
        }
    }
    for (link, to) in [("desktop-root", deployment), ("desktop-sysroot", sysroot), ("desktop-var", var)] {
        let link = crate::util::runtime()?.join(link);
        let _ = fs::remove_file(&link);
        symlink(to, link)?;
    }
    Ok(())
}

/// The image that bootc in there follows.
pub fn image(system: &Path) -> Result<String> {
    let (sysroot, _) = sysroot(system)?;
    let deployment = Entry::newest(&sysroot.join("boot"))?.deployment(&sysroot)?;
    let origin = read(deployment.with_added_extension("origin"))?;
    let image = origin.lines().find_map(|line| line.strip_prefix("container-image-reference="));
    Ok(image.context("no image")?.trim_start_matches("ostree-unverified-registry:").to_owned())
}

pub struct Ostree;

impl Strategy for Ostree {
    /// As in the image. Hence nobody but root gets into it on the host: there are programs with setuid.
    fn owner(&self) -> u32 {
        0
    }

    fn make(&self, image: &str, new: &Path, old: Option<&Path>, prune: bool) -> Result<bool> {
        let sysroot = new.join("sysroot");
        match old {
            Some(old) if !prune => run(command("cp", ["-al"]).arg(old.join("sysroot")).arg(&sysroot))?,
            _ => fs::DirBuilder::new().mode(0o700).create(&sysroot)?,
        }
        let program = env::current_exe()?;
        run(command("unshare", ["--mount"]).arg(program).args(["pull-bootc"]).arg(&sysroot).arg(image))?;
        let Some(old) = old else { return Ok(true) };
        join(&sysroot, &old.join("sysroot"))?;
        let has = |sysroot: &Path| {
            let repo = format!("--repo={}", sysroot.join("ostree/repo").display());
            output(command("ostree", ["refs", "--revision", "ostree/container/image", &repo]))
        };
        Ok(has(&sysroot)? != has(&old.join("sysroot"))?)
    }

    fn join(&self, new: &Path, others: &[Shared]) -> Result<()> {
        let others = others.iter().filter(|other| other.system() == System::Bootc);
        others.map(|other| other.path().join("sysroot")).try_for_each(|other| join(&new.join("sysroot"), &other))
    }

    /// Root has mounted it already.
    fn volume(&self, _: &Path, _: &Path) -> String {
        String::new()
    }

    fn bring(&self, home: &Path, old: &Shared, new: &Shared) -> Result<()> {
        let sysroot = mounted(home, &old.name);
        let mut bring = Ids::own()?.enter();
        run(bring.arg(env::current_exe()?).arg("bring-bootc").arg(sysroot).arg(new.mine().join("sysroot")))
    }

    fn renew(&self, home: &Path, shared: &Shared) -> Result<()> {
        let mut renew = Ids::own()?.enter();
        run(renew.arg(env::current_exe()?).arg("renew-bootc").arg(home.join("own")).arg(shared.mine().join("sysroot")))
    }
}

/// The files of a repository have the checksum of all that they are as their name. Those that `other` has too become links to its.
fn join(new: &Path, other: &Path) -> Result<()> {
    let other = other.join(OBJECTS);
    for object in objects(new)? {
        let (same, file) = (other.join(&object), new.join(OBJECTS).join(&object));
        if let Ok(same_is) = fs::symlink_metadata(&same)
            && same_is.ino() != fs::symlink_metadata(&file)?.ino()
        {
            let link = file.with_extension("link");
            fs::hard_link(same, &link)?;
            fs::rename(link, file)?;
        }
    }
    Ok(())
}

/// The names of all files, as "ab/cdef.file". What an overlay has to hide one is such a name too.
fn objects(sysroot: &Path) -> Result<Vec<String>> {
    let directory = sysroot.join(OBJECTS);
    let mut names = Vec::new();
    for part in fs::read_dir(&directory).with_context(|| directory.display().to_string())? {
        let part = part?.path();
        for object in fs::read_dir(&part)? {
            let name = object?.path();
            let name = name.strip_prefix(&directory)?.to_str().context("a strange name")?.to_owned();
            names.extend(name.ends_with(".file").then_some(name));
        }
    }
    Ok(names)
}

/// As root of the user's IDs, in `own`: what the shared one has too goes. Also what hides it: an image that needs it again could not start.
pub fn renew(own: &Path, shared: &Path) -> Result<()> {
    let there = own.join(OBJECTS);
    if !there.is_dir() {
        return Ok(());
    }
    for object in objects(own)?.iter().filter(|object| shared.join(OBJECTS).join(object).symlink_metadata().is_ok()) {
        fs::remove_file(there.join(object))?;
    }
    Ok(())
}

/// As root of the user's IDs, with the sysroot on top of the old one: all that its versions need, and the new one lacks, comes into the home.
pub fn bring(sysroot: &Path, new: &Path) -> Result<()> {
    let repo = format!("--repo={}", sysroot.join("ostree/repo").display());
    let (here, there) = (sysroot.join(OBJECTS), new.join(OBJECTS));
    let lacks = |object: &str| there.join(object).symlink_metadata().is_err();
    // A file that is opened for writing is copied, with all its links in the home
    let copy = |file: &Path| fs::OpenOptions::new().write(true).open(file).with_context(|| file.display().to_string());
    for deployment in glob::glob(&sysroot.join("ostree/deploy/default/deploy/*.[0-9]*").display().to_string())? {
        let deployment = deployment?;
        if !deployment.is_dir() {
            continue;
        }
        let name = deployment.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        let commit = name.split('.').next().unwrap_or_default();
        let object = |checksum: &str, kind: &str| format!("{}/{}.{kind}", &checksum[..2], &checksum[2..]);
        for kind in ["commit", "commitmeta"] {
            let file = here.join(object(commit, kind));
            if file.exists() {
                copy(&file)?;
            }
        }
        // "-00755 0 0 1234 CHECKSUM /path", a directory with two
        for line in output(command("ostree", ["ls", "-R", "-C", &repo, commit]))?.lines() {
            let (about, path) = line.split_once(" /").context("a strange list")?;
            let sums: Vec<_> = about.split_whitespace().skip(4).filter(|word| word.len() == 64).collect();
            if about.starts_with('d') {
                for (sum, kind) in sums.iter().zip(["dirtree", "dirmeta"]) {
                    let object = object(sum, kind);
                    if lacks(&object) {
                        copy(&here.join(object))?;
                    }
                }
                continue;
            }
            let object = object(sums.first().context("no checksum")?, "file");
            let file = here.join(&object);
            if !lacks(&object) {
                continue;
            }
            if about.starts_with('l') {
                // Of a link there is no part to copy later. One more name brings it into the home
                let one = file.with_extension("one");
                fs::hard_link(&file, &one)?;
                fs::remove_file(one)?;
                continue;
            }
            let used = deployment.join(path);
            copy(&file)?;
            // The same file already, if it is still a link to that
            if used.is_file() {
                copy(&used)?;
            }
        }
    }
    rustix::fs::sync();
    Ok(())
}

pub fn mount_point(uid: u32, name: &str) -> PathBuf {
    format!("/run/desktop/{uid}/own/{name}").into()
}

/// As root, before a user's systemd starts: each sysroot that they have on top of a shared one. And one for each that they may install.
pub fn mount_all(uid: u32, name: &str) -> Result<()> {
    let shared: Vec<_> = Shared::all()?.into_iter().filter(|shared| shared.system() == System::Bootc).collect();
    if shared.is_empty() {
        return Ok(());
    }
    let passwd = output(command("getent", ["passwd", name]))?;
    let path = passwd.split(':').nth(5).context("no home")?;
    let home = openat2(CWD, path, OFlags::DIRECTORY | OFlags::CLOEXEC, Mode::empty(), ResolveFlags::empty())?;
    let group = output(command("id", ["-g", name]))?.parse()?;
    let systems = make(&home, "systems", [uid, group])?;
    for now in &shared {
        mount_one([uid, group], name, &systems, &now.name, &now.name, now)?;
    }
    let mut numbers: Vec<String> = Vec::new();
    for entry in Dir::read_from(&systems)? {
        let entry = entry?.file_name().to_string_lossy().into_owned();
        numbers.extend(entry.parse::<u32>().is_ok_and(|number| number.to_string() == entry).then_some(entry));
    }
    for id in numbers {
        // One that fails does not keep the user from the others
        if let Err(e) = mount_system([uid, group], name, path, &systems, &id, &shared) {
            eprintln!("System {id}: {e:#}");
        }
    }
    Ok(())
}

fn mount_system(ids: [u32; 2], name: &str, home: &str, systems: &OwnedFd, id: &str, shared: &[Shared]) -> Result<()> {
    let at = open(systems, id)?;
    let installed = || {
        let link = readlinkat(open(&at, "sysroot").ok()?, "shared", Vec::new()).ok()?;
        Shared::parse(Path::new(link.to_str().ok()?))
    };
    let Some(had) = installed() else { return Ok(()) };
    let now = shared.iter().find(|now| now.name == had.name).context("the host no longer has what it needs")?;
    let had = Shared::newest(&had.name, had.epoch)?.context("the host no longer has what it needs")?;
    mount_one(ids, name, &at, "sysroot", id, &had)?;
    if installed().as_ref() == Some(now) {
        return Ok(());
    }
    // It moves to the last one
    let mut follow = command("setpriv", [format!("--reuid={}", ids[0]), format!("--regid={}", ids[1])]);
    follow.args(["--init-groups", "--inh-caps=-all"]).arg(env::current_exe()?).args(["follow-bootc", id]);
    run(follow.env("HOME", home).env("USER", name))?;
    unmount(mount_point(ids[0], id), UnmountFlags::empty())?;
    mount_one(ids, name, &at, "sysroot", id, &installed().context("no version")?)
}

/// A directory of the user's. Never through a link: it could lead anywhere, and this is root.
fn open(parent: &OwnedFd, name: &str) -> rustix::io::Result<OwnedFd> {
    let flags = ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_XDEV;
    openat2(parent, name, OFlags::DIRECTORY | OFlags::CLOEXEC, Mode::empty(), flags)
}

/// As `open`, and makes it if it is not there.
fn make(parent: &OwnedFd, name: &str, [uid, gid]: [u32; 2]) -> Result<OwnedFd> {
    if let Ok(there) = open(parent, name) {
        return Ok(there);
    }
    mkdirat(parent, name, Mode::from_raw_mode(0o755))?;
    let new = open(parent, name)?;
    fchown(&new, Some(Uid::from_raw(uid)), Some(Gid::from_raw(gid)))?;
    Ok(new)
}

/// What is `directory` in `parent`, on top of `shared`, as `to` of `mount_point`.
fn mount_one(ids: [u32; 2], name: &str, parent: &OwnedFd, directory: &str, to: &str, shared: &Shared) -> Result<()> {
    let root = [first_id("/etc/subuid", name)?, first_id("/etc/subgid", name)?];
    let parts = make(parent, directory, ids)?;
    let (own, work) = (make(&parts, "own", root)?, make(&parts, "work", root)?);
    let uid = ids[0];
    let to = mount_point(uid, to);
    fs::create_dir_all(&to)?;
    let options = format!(
        "metacopy=on,redirect_dir=on,lowerdir={}/sysroot,upperdir=/proc/self/fd/{},workdir=/proc/self/fd/{}",
        shared.of(uid).display(),
        own.as_raw_fd(),
        work.as_raw_fd()
    );
    let options = std::ffi::CString::new(options)?;
    mount("sysroot", &to, "overlay", MountFlags::NOSUID | MountFlags::NODEV, Some(options.as_c_str()))?;
    let on = to.with_added_extension("on");
    let _ = fs::remove_file(&on);
    Ok(symlink(shared.of(uid), on)?)
}

/// After the user's systemd has ended, and before the home closes.
pub fn unmount_all(uid: u32) -> Result<()> {
    for mounted in glob::glob(&mount_point(uid, "*").display().to_string())?.flatten() {
        if mounted.is_symlink() {
            fs::remove_file(mounted)?;
            continue;
        }
        unmount(&mounted, UnmountFlags::empty()).or_else(|_| unmount(&mounted, UnmountFlags::DETACH))?;
        fs::remove_dir(mounted)?;
    }
    let _ = fs::remove_dir(mount_point(uid, "x").with_file_name(""));
    Ok(())
}

/// The IDs of the user's container, `keep-id:size=65534`: files get the owners that it sees.
struct Ids(Vec<String>);

impl Ids {
    fn own() -> Result<Ids> {
        let name = user()?;
        let mut options = Vec::new();
        let kinds = [("users", "/etc/subuid", getuid().as_raw()), ("groups", "/etc/subgid", getgid().as_raw())];
        for (kind, file, id) in kinds {
            let first = first_id(file, &name)?;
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
