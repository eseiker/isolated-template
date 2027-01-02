//! systemd-homed starts this instead of systemd-homework, and it starts that. homed's own way to shrink an encrypted home at logout
//! leaves btrfs 16 MiB, and now and then that never ends: nobody gets into the home until a restart. So it shrinks here first, with room.
use crate::util::read;
use anyhow::{Context, Result, bail};
use rustix::fs::{MemfdFlags, SeekFrom};
use serde_json::{Value, json};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

const HOMEWORK: &str = "/usr/lib/systemd/systemd-homework";
/// What btrfs needs to move its data around: with 1 GiB half of the tries failed, with 2 none.
const ROOM: u64 = 2 << 30;
/// The file is this much larger than the file system in it: LUKS and a partition table.
const AROUND: u64 = 32 << 20;

pub fn work(verb: &str) -> Result<()> {
    // Also "deactivate-force"
    if !verb.starts_with("deactivate") {
        // Its input and its files are still there
        bail!(Command::new(HOMEWORK).arg(verb).exec());
    }
    let mut record = String::new();
    std::io::stdin().read_to_string(&mut record)?;
    if let Err(error) = wait(&record) {
        eprintln!("{error:#}");
    }
    let last = match shrink(&record) {
        Ok(record) => record,
        Err(error) => {
            // The home then closes as large as it is, homed's own shrinking could hang
            eprintln!("The home does not shrink: {error:#}");
            with(&record, json!({ "autoResizeMode": "off" }))?
        }
    };
    bail!(Command::new(HOMEWORK).arg(verb).stdin(input(&last)?).exec());
}

/// homed does not wait for the end of user@.service, which unmounts what the host shares: that has its upper directory in the home.
fn wait(record: &str) -> Result<()> {
    let id = uid(record, read("/etc/machine-id")?.trim()).context("no user ID in the record")?;
    let service = format!("/sys/fs/cgroup/user.slice/user-{id}.slice/user@{id}.service");
    for _ in 0..300 {
        if !fs::exists(&service)? {
            return Ok(());
        }
        sleep(Duration::from_millis(100));
    }
    bail!("user@{id}.service does not end")
}

fn uid(record: &str, machine: &str) -> Option<u64> {
    serde_json::from_str::<Value>(record).ok()?["binding"][machine]["uid"].as_u64()
}

/// Returns the record to close the home with.
fn shrink(record: &str) -> Result<String> {
    let name = serde_json::from_str::<Value>(record)?;
    let device = format!("/dev/mapper/home-{} ", name["userName"].as_str().context("no name")?);
    let mounts = read("/proc/self/mounts")?;
    let mount = mounts.lines().find_map(|line| line.strip_prefix(&device)).unwrap_or_default();
    let mut fields = mount.split(' ');
    let (Some(at), Some("btrfs")) = (fields.next(), fields.next()) else {
        return Ok(record.to_owned()); // Not LUKS, or without btrfs homed does not shrink it either
    };
    let file_system = rustix::fs::statvfs(at)?;
    let used = (file_system.f_blocks - file_system.f_bfree) * file_system.f_frsize;
    if let Some(size) = size(used, file_system.f_blocks * file_system.f_frsize) {
        homework("resize", &with(record, json!({ "diskSize": size }))?)?;
        // That put a record with this size into the home, which homed has not signed. The right one again
        homework("update", record)?;
    }
    with(record, json!({ "autoResizeMode": "off" }))
}

/// The size for the file of a home, if that is smaller.
fn size(used: u64, now: u64) -> Option<u64> {
    (used + ROOM < now).then_some(used + ROOM + AROUND)
}

/// The record with other settings on this machine: the last ones count.
fn with(record: &str, mut settings: Value) -> Result<String> {
    let mut record: Value = serde_json::from_str(record)?;
    settings["matchMachineId"] = read("/etc/machine-id")?.trim().into();
    let all = record.as_object_mut().context("not a record")?.entry("perMachine").or_insert(json!([]));
    all.as_array_mut().context("perMachine is not a list")?.push(settings);
    Ok(record.to_string())
}

fn homework(verb: &str, record: &str) -> Result<()> {
    // homed listens only to the process that it started, and wants one answer
    let mut command = Command::new(HOMEWORK);
    let status = command.arg(verb).env_remove("NOTIFY_SOCKET").stdin(input(record)?).stdout(Stdio::null()).status()?;
    if !status.success() {
        bail!("{verb}: {status}");
    }
    Ok(())
}

/// Not on any disk: a record can have a password in it.
fn input(record: &str) -> Result<File> {
    let mut file = File::from(rustix::fs::memfd_create("record", MemfdFlags::CLOEXEC)?);
    file.write_all(record.as_bytes())?;
    rustix::fs::seek(&file, SeekFrom::Start(0))?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_room_and_never_grows() {
        assert_eq!(size(5 << 30, 90 << 30), Some((7 << 30) + AROUND));
        assert_eq!(size(5 << 30, 7 << 30), None);
        assert_eq!(size(0, 1 << 30), None);
    }

    #[test]
    fn finds_the_user_id() {
        let record = r#"{"userName":"un","binding":{"m":{"uid":60166}}}"#;
        assert_eq!(uid(record, "m"), Some(60166));
        assert_eq!(uid(record, "other"), None);
    }

    #[test]
    fn settings_come_last() {
        let record = with(r#"{"userName":"un","perMachine":[{"diskSize":1}]}"#, json!({ "diskSize": 2 })).unwrap();
        let record: Value = serde_json::from_str(&record).unwrap();
        assert_eq!(record["userName"], "un");
        assert_eq!(record["perMachine"][0]["diskSize"], 1);
        assert_eq!(record["perMachine"][1]["diskSize"], 2);
        assert!(record["perMachine"][1]["matchMachineId"].is_string());
    }
}
