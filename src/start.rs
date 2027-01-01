//! Before a user's system starts, as the user, on the host.
use crate::share::Strategy;
use crate::util::{command, home, podman, read, run, runtime, write};
use anyhow::{Context, Error, Result, bail};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::{env, fs};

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

    /// Where it is in the home.
    pub fn directory(self) -> Result<PathBuf> {
        Ok(home()?.join(if self == System::Bootc { "sysroot" } else { self.name() }))
    }

    /// Which one the user gets with `image`.
    pub fn of(image: &str) -> System {
        match image {
            "namios" => System::Namios,
            "nixos" => System::Nixos,
            _ if image.starts_with("nixos-") && !image.contains(['/', ':']) => System::Nixos,
            _ if image.contains(' ') => System::Linux,
            _ => System::Bootc,
        }
    }

    /// How users share it. None: everybody has all of it.
    pub fn strategy(self) -> Option<&'static dyn Strategy> {
        match self {
            System::Bootc | System::Linux => None,
            System::Nixos => Some(&crate::nixos::STORE),
            System::Namios => Some(&crate::namios::STORE),
        }
    }

    /// All that are there, the one that starts at the login first: ~/system names it.
    pub fn installed() -> Result<Vec<System>> {
        let chosen = fs::read_to_string(home()?.join("system")).unwrap_or_default();
        let mut systems = Vec::new();
        for system in Self::ALL {
            if system.directory()?.is_dir() {
                systems.push(system);
            }
        }
        systems.sort_by_key(|system| system.name() != chosen.trim());
        Ok(systems)
    }

    pub fn choose(self) -> Result<()> {
        write(home()?.join("system"), self.name())
    }

    /// With its settings, but not the user's files.
    pub fn delete(self) -> Result<()> {
        run(command("systemctl", ["--user", "stop", self.name()]))?;
        let directory = self.directory()?;
        // The next installation deletes this too, should it end in the middle
        let old = directory.with_extension("new");
        let remove = || run(podman(["unshare", "rm", "-rf"]).arg(&old));
        remove()?;
        fs::rename(&directory, &old)?;
        crate::share::forget(self)?;
        remove()
    }
}

/// For the login screen: a line for each system, the one that starts first.
pub fn systems() -> Result<()> {
    for system in System::installed()? {
        let what = match system {
            System::Bootc => image().unwrap_or_default(),
            System::Linux => read(system.directory()?.join("image")).unwrap_or_default(),
            _ => String::new(),
        };
        println!("{}\t{what}", system.name());
    }
    Ok(())
}

/// The image that bootc in there follows.
fn image() -> Result<String> {
    let sysroot = System::Bootc.directory()?;
    let deployment = Entry::newest(&sysroot.join("boot"))?.deployment(&sysroot)?;
    let origin = read(deployment.with_added_extension("origin"))?;
    let image = origin.lines().find_map(|line| line.strip_prefix("container-image-reference="));
    Ok(image.context("no image")?.trim_start_matches("ostree-unverified-registry:").to_owned())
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
    if system == System::Linux {
        return write(runtime.join("unit"), format!("IDS={}\n", crate::linux::ids().join(" ")));
    }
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
