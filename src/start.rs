//! Before a user's system starts, as the user, on the host.
use crate::util::{home, read, runtime};
use anyhow::{Context, Result, bail};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq)]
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

pub fn start(system: &str) -> Result<()> {
    match system {
        "desktop" => bootc(),
        "nixos" => crate::nixos::start(system),
        "namios" => crate::namios::start(),
        _ => bail!("not a system: {system}"),
    }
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
