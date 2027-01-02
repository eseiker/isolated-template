//! What a user types to get a system: the address of an image or of a live ISO.
use crate::start::{Installed, System};
use crate::util::{command, home, output};
use anyhow::{Result, bail};
use rustix::fs::statvfs;
use serde_json::Value;

/// Where to look for an image without a registry in its address
const REGISTRIES: [&str; 2] = ["docker.io", "quay.io"];

fn has_registry(image: &str) -> bool {
    image.split_once('/').is_some_and(|(host, _)| host.contains(['.', ':']) || host == "localhost")
}

/// On the host, as the user, for the installer: what is `typed`? In lines with a tab: the free space, a name for it, and what it is: bootc,
/// plain (an ordinary distribution without a desktop), iso, nixos or namios, and its whole address. Several, if more registries have one
pub fn check(typed: &str) -> Result<()> {
    let mut lines = vec![];
    match System::of(typed) {
        System::Linux => lines.push(format!("iso\t{typed}")),
        System::Bootc => {
            let addresses = match has_registry(typed) {
                true => vec![typed.to_owned()],
                false => REGISTRIES.map(|registry| format!("{registry}/{typed}")).to_vec(),
            };
            let mut errors = vec![];
            for address in addresses {
                match is_bootc(&address) {
                    Ok(bootc) => lines.push(format!("{}\t{address}", if bootc { "bootc" } else { "plain" })),
                    Err(e) => errors.push(format!("{address}: {}", reason(&e.to_string()))),
                }
            }
            if lines.is_empty() {
                bail!("No such image for this computer was found.\n{}", errors.join("\n"));
            }
        }
        kind => lines.push(format!("{}\t{typed}", kind.name())),
    }
    let space = statvfs(home()?)?;
    println!("free\t{} GB", space.f_bavail * space.f_frsize / 1_000_000_000);
    let taken: Vec<_> = Installed::all()?.iter().map(Installed::name).collect();
    println!("name\t{}\n{}", free(short(typed), &taken), lines.join("\n"));
    Ok(())
}

/// What says something in an error of skopeo: not the address where the registry explains it, nor the page that it sent.
fn reason(why: &str) -> &str {
    let why = why.split('<').next().unwrap_or(why);
    why.rsplit(": ").find(|part| !part.starts_with("http")).unwrap_or(why).trim_matches([' ', ',', '"', '\n'])
}

/// On the host, as the user. Else it is one of an ordinary distribution.
pub fn is_bootc(image: &str) -> Result<bool> {
    let about = output(command("skopeo", ["inspect", "--config", &format!("docker://{image}")]))?;
    let labels = &serde_json::from_str::<Value>(&about)?["config"]["Labels"];
    Ok(["containers.bootc", "ostree.bootable"].iter().any(|label| !labels[label].is_null()))
}

/// The last part of its name, without the tag or the ending.
pub fn short(image: &str) -> &str {
    let image = if image.starts_with('/') { image } else { image.split(' ').next().unwrap_or(image) };
    let last = image.rsplit('/').next().unwrap_or(image);
    last.split([':', '@', '#']).next().unwrap_or(last).trim_end_matches(".iso")
}

/// The name, and a number if that one is taken.
pub fn free(name: &str, taken: &[String]) -> String {
    let more = (2..).map(|number| format!("{name} {number}"));
    [name.to_owned()].into_iter().chain(more).find(|name| !taken.contains(name)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_a_registry() {
        assert!(["ghcr.io/you/yours", "localhost:5000/a", "localhost/a"].iter().all(|image| has_registry(image)));
        assert!(!["debian", "debian:13", "opensuse/leap:16.0"].iter().any(|image| has_registry(image)));
    }

    #[test]
    fn says_why() {
        let limit = "reading manifest: toomanyrequests: You have reached your limit: https://docker.com/limit";
        assert_eq!(reason(limit), "You have reached your limit");
        assert_eq!(
            reason("invalid status code from registry 404, \"<!doctype html>: a"),
            "invalid status code from registry 404"
        );
    }

    #[test]
    fn suggests_a_free_name() {
        let taken = ["Bluefin".to_owned(), "Bluefin 2".to_owned()];
        assert_eq!(free("Bluefin", &taken), "Bluefin 3");
        assert_eq!(short("https://d.org/live/debian-13-gnome.iso"), "debian-13-gnome");
        assert_eq!(short("/run/media/alice/My USB/Mint 27.iso"), "Mint 27");
        assert_eq!(short("localhost:5000/a/debian:trixie task-gnome-desktop"), "debian");
    }
}
