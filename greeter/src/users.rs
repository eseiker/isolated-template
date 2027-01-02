//! Who can log in, and the names of their systems. The homes are closed, so "desktop" keeps these outside of them.
use anyhow::{Result, bail};
use rustix::fs::OFlags;
use std::fs::{self, OpenOptions};
use std::io::Read;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::process::Command;
use std::time::SystemTime;

/// A directory for each user, as in src/start.rs
pub const NAMES: &str = "/var/lib/desktop/names";

#[derive(Clone, Debug, PartialEq)]
pub struct User {
    pub name: String,
    /// Number and name, the one used last first
    pub systems: Vec<(u32, String)>,
}

/// Who was here last comes first, then the new ones by name.
pub fn all() -> Vec<User> {
    let mut users = Vec::new();
    for directory in fs::read_dir(NAMES).into_iter().flatten().flatten() {
        let Some(uid) = directory.file_name().to_str().and_then(|uid| uid.parse().ok()) else { continue };
        let Some(name) = name(uid) else { continue };
        let (time, systems) = systems(&directory.path(), uid).unwrap_or((SystemTime::UNIX_EPOCH, Vec::new()));
        users.push((time, User { name, systems }));
    }
    users.sort_by(|(a, one), (b, other)| (b, &one.name).cmp(&(a, &other.name)));
    users.into_iter().map(|(_, user)| user).collect()
}

/// None: nobody has that ID any more.
fn name(uid: u32) -> Option<String> {
    let id = Command::new("id").args(["-un", &uid.to_string()]).output().ok()?;
    id.status.success().then(|| String::from_utf8_lossy(&id.stdout).trim().to_owned())
}

/// The user wrote it, and could have written anything.
fn systems(directory: &Path, uid: u32) -> Result<(SystemTime, Vec<(u32, String)>)> {
    let flags = OFlags::NOFOLLOW | OFlags::NONBLOCK;
    let file = OpenOptions::new().read(true).custom_flags(flags.bits() as i32).open(directory.join("systems"))?;
    let about = file.metadata()?;
    if !about.is_file() || about.uid() != uid {
        bail!("not a list of theirs");
    }
    let mut text = Vec::new();
    file.take(64 << 10).read_to_end(&mut text)?;
    Ok((about.modified()?, parse(&String::from_utf8_lossy(&text))))
}

fn parse(text: &str) -> Vec<(u32, String)> {
    let systems = text.lines().filter_map(|line| line.split_once('\t'));
    let systems = systems.filter(|(_, name)| !name.trim().is_empty() && !name.contains(char::is_control));
    systems.filter_map(|(id, name)| Some((id.parse().ok()?, name.chars().take(60).collect()))).collect()
}

/// For `--demo`.
pub fn demo() -> Vec<User> {
    let user = |name: &str, systems: &[&str]| User {
        name: name.to_owned(),
        systems: (1..).zip(systems.iter().map(|system| (*system).to_owned())).collect(),
    };
    vec![user("alice", &["GNOME (Fedora)", "KDE (Fedora)", "GNOME (AlmaLinux 10)", "업무용 NixOS"]), user("guest", &[])]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_can_have_anything() {
        let text = "2\tGNOME (Fedora)\nx\tno number\n3\t\n4\tred \u{1b}[31m\n5\t업무용\n-1\tno\n7 no tab\n";
        assert_eq!(parse(text), [(2, "GNOME (Fedora)".to_owned()), (5, "업무용".to_owned())]);
    }
}
