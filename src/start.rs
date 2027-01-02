//! The systems of a user, and what comes before one starts. As the user, on the host.
//!
//! Each is in ~/systems/NUMBER: `name`, which the user chose, and the system in a directory of its kind. ~/system leads to the one in use.
use crate::linux;
use crate::share::{self, Shared, relink};
use crate::util::{command, home, podman, read, run, runtime, write};
use anyhow::{Context, Error, Result, bail};
use rustix::process::getuid;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::{env, fs};

/// A directory for each user, which is theirs: NUMBER<TAB>NAME in a file `systems`
pub const NAMES: &str = "/var/lib/desktop/names";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum System {
    Bootc,
    Linux,
    Nixos,
    Namios,
}

impl System {
    pub const ALL: [System; 4] = [System::Bootc, System::Linux, System::Nixos, System::Namios];

    /// The name of its unit.
    pub fn name(self) -> &'static str {
        match self {
            System::Bootc => "desktop",
            System::Linux => "linux",
            System::Nixos => "nixos",
            System::Namios => "namios",
        }
    }

    /// The directory with one of them.
    fn part(self) -> &'static str {
        if self == System::Bootc { "sysroot" } else { self.name() }
    }

    /// Where the one in use is.
    pub fn directory(self) -> Result<PathBuf> {
        let link = home()?.join("system").join(self.part());
        fs::canonicalize(&link).with_context(|| link.display().to_string())
    }

    /// Which one the user gets with `image`. Bootc: or an ordinary one, which only the image itself says
    pub fn of(image: &str) -> System {
        let first = image.split(' ').next().unwrap_or_default();
        match first {
            "namios" => System::Namios,
            "nixos" => System::Nixos,
            _ if first.starts_with("nixos-") && !first.contains(['/', ':']) => System::Nixos,
            _ if image.contains(' ') || linux::is_iso(image) || image.starts_with(linux::LINUX_CONTAINERS) => {
                System::Linux
            }
            _ => System::Bootc,
        }
    }

    /// How users share it. None: everybody has all of it.
    pub fn strategy(self) -> Option<&'static dyn share::Strategy> {
        match self {
            System::Bootc => Some(&crate::bootc::Ostree),
            System::Linux => None,
            System::Nixos => Some(&crate::nixos::STORE),
            System::Namios => Some(&crate::namios::STORE),
        }
    }
}

/// One that is there.
pub struct Installed {
    pub id: u32,
    pub kind: System,
}

impl Installed {
    /// The one in use first.
    pub fn all() -> Result<Vec<Installed>> {
        let mut all: Vec<_> = (numbers()?.into_iter())
            .filter_map(|id| {
                let at = directory(id).ok()?;
                let kind = System::ALL.into_iter().find(|kind| at.join(kind.part()).is_dir())?;
                Some(Installed { id, kind })
            })
            .collect();
        let used = used();
        all.sort_by_key(|system| (Some(system.id) != used, system.id));
        Ok(all)
    }

    pub fn find(id: &str) -> Result<Installed> {
        Self::all()?.into_iter().find(|system| system.id.to_string() == id).with_context(|| format!("no system {id}"))
    }

    /// The system itself.
    pub fn directory(&self) -> Result<PathBuf> {
        Ok(directory(self.id)?.join(self.kind.part()))
    }

    pub fn name(&self) -> String {
        directory(self.id).and_then(|at| read(at.join("name"))).unwrap_or_else(|_| format!("System {}", self.id))
    }

    /// The one on the host that it is on top of.
    pub fn shared(&self) -> Option<Shared> {
        Shared::parse(&fs::read_link(self.directory().ok()?.join("shared")).ok()?)
    }

    /// For this login, and first in the list at the next one.
    pub fn choose(&self) -> Result<()> {
        relink(Path::new("systems").join(self.id.to_string()), &home()?.join("system"))?;
        tell()
    }

    pub fn rename(&self, name: &str) -> Result<()> {
        let name = free_name(name, Some(self.id))?;
        write(directory(self.id)?.join("name"), name)?;
        tell()
    }

    /// With its settings, but not the user's files.
    pub fn delete(&self) -> Result<()> {
        if used() == Some(self.id) {
            run(command("systemctl", ["--user", "stop", self.kind.name()]))?;
            fs::remove_file(home()?.join("system"))?;
        }
        // From here on it is none. Should this end in the middle, the next installation deletes the rest
        let system = self.directory()?;
        fs::rename(&system, system.with_extension("new"))?;
        share::tidy()?;
        tell()?;
        remove(self.id)
    }
}

/// An empty place for a new one. Not one whose number the host has still mounted since the login.
pub fn place() -> Result<(u32, PathBuf)> {
    let there: Vec<_> = Installed::all()?.iter().map(|system| system.id).collect();
    let mounted = |id: u32| crate::bootc::mount_point(getuid().as_raw(), &id.to_string()).exists();
    let id = (1..).find(|id| !there.contains(id) && !mounted(*id)).context("no number")?;
    remove(id)?;
    let at = directory(id)?;
    fs::create_dir_all(&at)?;
    Ok((id, at))
}

/// Names are for the user, and on the login screen for everybody.
pub fn free_name(name: &str, own: Option<u32>) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 60 || name.contains(char::is_control) {
        bail!("A name has 1 to 60 characters, on one line");
    }
    if Installed::all()?.iter().any(|system| Some(system.id) != own && system.name() == name) {
        bail!("You have a system with that name already: {name}");
    }
    Ok(name.to_owned())
}

/// The homes are closed when the login screen is there. So the names are outside of them too, last used first.
fn tell() -> Result<()> {
    let names = Path::new(NAMES).join(getuid().as_raw().to_string());
    if !names.is_dir() {
        return Ok(()); // No user of "desktop user"
    }
    let lines: String = Installed::all()?.iter().map(|system| format!("{}\t{}\n", system.id, system.name())).collect();
    write(names.join("new"), lines)?;
    Ok(fs::rename(names.join("new"), names.join("systems"))?)
}

fn numbers() -> Result<Vec<u32>> {
    let Ok(entries) = fs::read_dir(home()?.join("systems")) else { return Ok(Vec::new()) };
    Ok(entries.filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok()).collect())
}

fn directory(id: u32) -> Result<PathBuf> {
    Ok(home()?.join("systems").join(id.to_string()))
}

fn used() -> Option<u32> {
    fs::read_link(home().ok()?.join("system")).ok()?.file_name()?.to_str()?.parse().ok()
}

fn remove(id: u32) -> Result<()> {
    run(podman(["unshare", "rm", "-rf"]).arg(directory(id)?))
}

/// For the login screen: a line for each system, the one in use first. Number, kind, name, image
pub fn systems() -> Result<()> {
    for system in Installed::all()? {
        let image = match system.kind {
            System::Bootc => crate::bootc::image(&system.directory()?).unwrap_or_default(),
            System::Linux => read(system.directory()?.join("image")).unwrap_or_default(),
            kind => kind.name().to_owned(),
        };
        println!("{}\t{}\t{}\t{image}", system.id, system.kind.name(), system.name());
    }
    Ok(())
}

impl FromStr for System {
    type Err = Error;
    fn from_str(name: &str) -> Result<System> {
        Self::ALL.into_iter().find(|s| s.name() == name).with_context(|| format!("not a system: {name}"))
    }
}

pub fn start(system: System) -> Result<()> {
    if system == System::Bootc {
        return crate::bootc::start();
    }
    let runtime = runtime()?.join(system.name());
    // The login, for the desktop in there. Not as variables of the container: all of its services would take themselves for a part of it
    let login: String = env::vars()
        .filter(|(name, _)| name.starts_with("XDG_SE"))
        .map(|(name, value)| format!("{name}={value}\n"))
        .collect();
    write(runtime.join("env"), login)?;
    if system == System::Linux {
        return write(runtime.join("unit"), format!("IDS={}\n", linux::ids().join(" ")));
    }
    // And for the unit: where the store is, and which version of namiOS
    let shared = share::start(&system.directory()?)?;
    let own = match system {
        System::Namios => format!("--volume={}/store:/nix/store", system.directory()?.display()),
        _ => String::new(),
    };
    let version = if system == System::Namios { crate::namios::version()? } else { String::new() };
    write(runtime.join("unit"), format!("STORE={}\nSYSTEM={version}\n", shared.unwrap_or(own)))
}

/// A boot entry that ostree wrote.
pub struct Entry {
    pub options: String,
}

impl Entry {
    /// The one with the highest number is the default.
    pub fn newest(boot: &Path) -> Result<Entry> {
        let directory = boot.join("loader/entries");
        let mut entries = Vec::new();
        for entry in fs::read_dir(&directory).with_context(|| directory.display().to_string())? {
            let path = entry?.path();
            let number = path.file_stem().and_then(|s| s.to_str()?.split('-').nth(1)?.parse::<u32>().ok()); // ostree-2.conf
            entries.extend(number.map(|n| (n, path)));
        }
        let (_, path) = entries.into_iter().max().context("no boot entry")?;
        let text = read(path)?;
        let options = text.lines().find_map(|l| l.strip_prefix("options ")).context("a boot entry without options")?;
        Ok(Entry { options: options.trim().to_owned() })
    }

    /// Its deployment, which must be one of this sysroot.
    pub fn deployment(&self, sysroot: &Path) -> Result<PathBuf> {
        let link =
            self.options.split(' ').find_map(|o| o.strip_prefix("ostree=/")).context("no ostree= in the boot entry")?;
        let path = fs::canonicalize(sysroot.join(link))?;
        if path.parent() != Some(&sysroot.join("ostree/deploy/default/deploy")) {
            bail!("not a deployment of yours: {}", path.display());
        }
        Ok(path)
    }
}
