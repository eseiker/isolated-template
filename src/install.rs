//! A new system into the home, as the user, on the host.
use crate::image::{free, is_bootc, short};
use crate::start::{Installed, System, free_name, place};
use crate::util::{command, home, run, write};
use anyhow::Result;
use std::fs;
use std::path::PathBuf;

/// `image`: a bootc image, an image of an ordinary distribution and its packages, `namios`, or `nixos` or a channel of it as
/// `nixos-unstable`, and its desktop
pub fn install(image: &str, name: Option<&str>) -> Result<()> {
    desktop_home()?;
    let taken: Vec<_> = Installed::all()?.iter().map(Installed::name).collect();
    let name = match name {
        Some(name) => name.to_owned(),
        None => free(short(image), &taken),
    };
    let name = free_name(&name, None)?;
    let kind = match System::of(image) {
        System::Bootc if !is_bootc(image)? => System::Linux,
        kind => kind,
    };
    let (id, at) = place()?;
    println!("Installing {image}");
    match kind {
        System::Nixos => crate::nixos::install(image, &at)?,
        System::Namios => crate::namios::install(&at)?,
        System::Linux => crate::linux::install(image, &at)?,
        System::Bootc => crate::bootc::install(image, &at)?,
    }
    write(at.join("name"), name)?;
    Installed { id, kind }.choose()
}

/// The user's files, which all of their systems have.
fn desktop_home() -> Result<PathBuf> {
    let home = home()?.join("home");
    if !home.exists() {
        run(command("cp", ["-r", "/etc/skel"]).arg(&home))?;
    }
    Ok(home)
}

/// Before live.container starts: what it mounts.
pub fn downloads() -> Result<()> {
    Ok(fs::create_dir_all(desktop_home()?.join("Downloads"))?)
}
