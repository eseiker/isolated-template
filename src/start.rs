//! Before a user's system starts, as the user, on the host.
use crate::util::{home, read, runtime, write};
use anyhow::{Context, Error, Result, bail};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::{env, fs};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum System {
    Bootc,
    Nixos,
    Namios,
}

impl System {
    const ALL: [System; 3] = [System::Bootc, System::Nixos, System::Namios];

    /// The name of its unit.
    pub fn name(self) -> &'static str {
        match self {
            System::Bootc => "desktop",
            System::Nixos => "nixos",
            System::Namios => "namios",
        }
    }

    /// Where it is in the home.
    pub fn directory(self) -> Result<PathBuf> {
        Ok(home()?.join(if self == System::Bootc { "sysroot" } else { self.name() }))
    }

    pub fn installed() -> Result<Option<System>> {
        for system in Self::ALL {
            if system.directory()?.is_dir() {
                return Ok(Some(system));
            }
        }
        Ok(None)
    }
}

impl FromStr for System {
    type Err = Error;
    fn from_str(name: &str) -> Result<System> {
        Self::ALL.into_iter().find(|s| s.name() == name).with_context(|| format!("not a system: {name}"))
    }
}

pub fn start(system: System) -> Result<()> {
    if system == System::Bootc {
        return bootc();
    }
    let runtime = runtime()?.join(system.name());
    // The login, for the desktop in there. Not as variables of the container: all of its services would take themselves for a part of it
    let login: String = env::vars()
        .filter(|(name, _)| name.starts_with("XDG_SE"))
        .map(|(name, value)| format!("{name}={value}\n"))
        .collect();
    write(runtime.join("env"), login)?;
    // And for the unit: where the store is, and which version of namiOS
    let shared = crate::share::start(system)?;
    let own = match system {
        System::Namios => format!("--volume={}/store:/nix/store", system.directory()?.display()),
        _ => String::new(),
    };
    let version = if system == System::Namios { crate::namios::version()? } else { String::new() };
    write(runtime.join("unit"), format!("STORE={}\nSYSTEM={version}\n", shared.unwrap_or(own)))
}

/// What the initramfs does in a boot: find the deployment to start.
fn bootc() -> Result<()> {
    let sysroot = System::Bootc.directory()?;
    let deployment = Entry::newest(&sysroot.join("boot"))?.deployment(&sysroot)?;
    // Programs in the desktop can write to the sysroot. A link that they left there must not lead to the user's files out here
    let var = sysroot.join("ostree/deploy/default/var");
    for path in [&deployment, &deployment.join("etc"), &sysroot.join("boot"), &var] {
        if !path.is_dir() || fs::canonicalize(path)? != *path {
            bail!("leads out of your system: {}", path.display());
        }
    }
    let link = runtime()?.join("desktop-root");
    let _ = fs::remove_file(&link);
    Ok(symlink(deployment, link)?)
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
