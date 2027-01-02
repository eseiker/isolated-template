use anyhow::{Context, Result, bail};
use std::borrow::BorrowMut;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::{env, fs, io::Write};

/// Runs a command to its end, and fails if it does.
pub fn run(mut command: impl BorrowMut<Command>) -> Result<()> {
    let command = command.borrow_mut();
    let status = command.status().with_context(|| format!("{:?}", command.get_program()))?;
    if !status.success() {
        bail!("{:?}: {status}", command.get_program());
    }
    Ok(())
}

pub fn command<S: AsRef<OsStr>>(program: &str, args: impl IntoIterator<Item = S>) -> Command {
    let mut command = Command::new(program);
    command.args(args);
    command
}

/// What a command prints.
pub fn output(mut command: impl BorrowMut<Command>) -> Result<String> {
    let command = command.borrow_mut();
    let output = command.output().with_context(|| format!("{:?}", command.get_program()))?;
    if !output.status.success() {
        bail!("{:?}: {}", command.get_program(), String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

/// A question over the whole screen: list, entry, confirm, say or progress.
pub fn question(kind: &str, text: &str) -> Command {
    command("desktop-greeter", [kind, text])
}

/// What the user chose or wrote, unless they cancelled. The rows of a list: the answer, the name, and what it says below, with tabs.
pub fn answer(dialog: &mut Command, rows: &str) -> Result<Option<String>> {
    let mut dialog = dialog.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    // It may have ended already
    let _ = dialog.stdin.take().context("no stdin")?.write_all(rows.as_bytes());
    let result = dialog.wait_with_output()?;
    let text = String::from_utf8(result.stdout)?.trim().to_owned();
    Ok((result.status.success() && !text.is_empty()).then_some(text))
}

pub fn read(path: impl AsRef<Path>) -> Result<String> {
    let path = path.as_ref();
    fs::read_to_string(path).with_context(|| path.display().to_string())
}

pub fn write(path: impl AsRef<Path>, text: impl AsRef<[u8]>) -> Result<()> {
    let path = path.as_ref();
    fs::write(path, text).with_context(|| path.display().to_string())
}

/// `$HOME`, without links.
pub fn home() -> Result<PathBuf> {
    Ok(fs::canonicalize(env::var_os("HOME").context("no HOME")?)?)
}

/// `$XDG_RUNTIME_DIR`
pub fn runtime() -> Result<PathBuf> {
    Ok(env::var_os("XDG_RUNTIME_DIR").context("no XDG_RUNTIME_DIR")?.into())
}

pub fn user() -> Result<String> {
    output(command("id", ["-un"]))
}

pub fn podman<S: AsRef<OsStr>>(args: impl IntoIterator<Item = S>) -> Command {
    command("podman", args)
}

/// A container that does one thing, with files of ours and the network.
pub fn container() -> Command {
    podman(["run", "--rm", "--log-driver=none", "--network=host", "--security-opt=label=disable"])
}

/// The IDs of a user's system: theirs is the same as outside, root is one of their subordinate ones.
pub const OWN_IDS: [&str; 2] = ["--user=0", "--userns=keep-id:size=65534"];

/// The first subordinate ID of a user, in /etc/subuid or /etc/subgid.
pub fn first_id(file: &str, user: &str) -> Result<u32> {
    let text = read(file)?;
    let mut lines = text.lines();
    let first = lines.find_map(|line| line.strip_prefix(user)?.strip_prefix(':')?.split(':').next()?.parse().ok());
    first.with_context(|| format!("{user} is not in {file}"))
}
