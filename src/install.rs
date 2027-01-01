//! The first time: a system into the home, as the user, on the host.
use crate::start::System;
use crate::util::{command, home, run};
use anyhow::{Result, bail};

/// `image`: a bootc image, an image of an ordinary distribution and its packages, `nixos`, a channel of it as `nixos-unstable`, or `namios`
pub fn install(image: &str) -> Result<()> {
    let desktop_home = home()?.join("home");
    if !desktop_home.exists() {
        run(command("cp", ["-r", "/etc/skel"]).arg(&desktop_home))?;
    }
    let system = System::of(image);
    if system.directory()?.exists() {
        bail!("there is one already: {}", system.directory()?.display());
    }
    println!("Installing {image}");
    match system {
        System::Nixos => crate::nixos::install(image)?,
        System::Namios => crate::namios::install()?,
        System::Linux => crate::linux::install(image)?,
        System::Bootc => crate::bootc::install(image)?,
    }
    system.choose()
}
