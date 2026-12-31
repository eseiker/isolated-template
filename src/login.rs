//! The one session of the login screen, as the user.
use crate::util::{command, output, read, run, runtime};
use anyhow::{Context, Result, bail};
use rustix::io::{FdFlags, fcntl_setfd};
use rustix::pipe::pipe;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::AsRawFd;
use std::process::{Child, Command, Stdio};
use std::{env, fs, io};

const PROGRAM: &str = "/etc/desktop/desktop";
/// "Name<TAB>image" for each line of the question
const SYSTEMS: &str = "/etc/desktop/systems";

pub fn login() -> Result<()> {
    let _bus = system_bus()?;
    let session: Vec<_> = env::vars().map(|(name, _)| name).filter(|name| name.starts_with("XDG_S")).collect();
    run(command("systemctl", ["--user", "import-environment"]).args(session))?;
    if installed()?.is_empty() {
        // One Wayland screen for the question, the progress and what went wrong
        run(command("cage", ["-s", "--"]).arg(env::current_exe()?).arg("first-login"))?;
    }
    let system = installed()?;
    if system.is_empty() {
        return Ok(());
    }
    let ended = run(command("systemctl", ["--user", "restart", "--wait", &system]));
    if ended.is_err() {
        let why = output(host(&["why", &system]))?;
        let text = format!("--text={why}");
        run(command("cage", ["-s", "--", "zenity", "--error", "--no-markup", "--width=900", &text]))?;
    }
    Ok(())
}

/// The homes are not in the container of the login screen: the user's systemd on the host runs this for it.
fn host(args: &[&str]) -> Command {
    command("systemd-run", [&["--user", "--quiet", "--pipe", "--wait", PROGRAM], args].concat())
}

fn installed() -> Result<String> {
    output(host(&["which"]).stdin(Stdio::null()))
}

/// The system bus for the desktop, with only what /etc/desktop/bus names. Out here, as a part of the login session, so that logind and
/// polkit take its calls for those of the session, and nothing in the desktop can change it. It ends with this program.
fn system_bus() -> Result<Child> {
    let directory = runtime()?.join("desktop-bus");
    fs::create_dir_all(&directory)?;
    let rules = read("/etc/desktop/bus")?;
    let (ready, theirs) = pipe()?;
    fcntl_setfd(&theirs, FdFlags::empty())?;
    let bus = Command::new("xdg-dbus-proxy")
        .arg(format!("--fd={}", theirs.as_raw_fd()))
        .arg("unix:path=/run/dbus/system_bus_socket")
        .arg(directory.join("socket"))
        .arg("--filter")
        .args(rules.lines().filter(|line| line.starts_with("--")))
        .spawn()?;
    drop(theirs);
    fs::File::from(ready).read_exact(&mut [0]).context("no system bus for your system")?;
    Ok(bus)
}

/// On the host: what the log says about a system that ended with an error.
pub fn why(system: &str) -> Result<()> {
    let log = output(command("journalctl", ["--user", "-b", "-n8", "-ocat", "-u", system])).unwrap_or_default();
    println!("Your system ended with an error.\n\n{log}");
    if system == "namios" {
        println!("\n{}", crate::namios::help()?);
    }
    Ok(())
}

/// Which system, and its installation.
pub fn first() -> Result<()> {
    while let Some(image) = ask()? {
        match install(&image) {
            Ok(()) => break,
            Err(e) => zenity(&["--error", "--no-markup", "--width=700", &format!("--text={e:#}")]).status()?,
        };
    }
    Ok(())
}

fn zenity(args: &[&str]) -> Command {
    command("zenity", args)
}

fn ask() -> Result<Option<String>> {
    let systems = read(SYSTEMS)?;
    let mut list = zenity(&[
        "--list",
        "--title=Your system",
        "--text=Which system do you want? It is installed into your home.",
        "--width=800",
        "--height=600",
    ]);
    list.args(["--column=System", "--column=Image", "--print-column=2"]);
    for (name, image) in systems.lines().filter_map(|line| line.split_once('\t')) {
        list.args([name, image]);
    }
    list.args(["Another bootc image", "other"]);
    match answer(&mut list)? {
        Some(image) if image == "other" => answer(&mut zenity(&[
            "--entry",
            "--title=Your system",
            "--text=The bootc image, with a desktop:",
            "--entry-text=quay.io/",
            "--width=800",
        ])),
        image => Ok(image),
    }
}

/// What the user chose, unless they cancelled.
fn answer(dialog: &mut Command) -> Result<Option<String>> {
    let result = dialog.stderr(Stdio::inherit()).output()?;
    let text = String::from_utf8(result.stdout)?.trim().to_owned();
    Ok((result.status.success() && !text.is_empty()).then_some(text))
}

/// Shows the last line of what the installation says while it runs.
fn install(image: &str) -> Result<()> {
    let (output, input) = io::pipe()?;
    // The command keeps its ends of the pipe until it is dropped, here at the end of the statement
    let mut installation =
        host(&["install", image]).stdin(Stdio::null()).stdout(input.try_clone()?).stderr(input).spawn()?;
    let mut progress =
        zenity(&["--progress", "--pulsate", "--auto-close", "--no-cancel", "--title=Your system", "--width=800"]);
    let mut progress = progress.arg("--text=It is downloaded, which takes minutes.").stdin(Stdio::piped()).spawn()?;
    let mut said = Vec::new();
    for line in BufReader::new(output).lines() {
        let line = line?;
        let _ = writeln!(progress.stdin.as_mut().unwrap(), "# {line}");
        said.push(line);
    }
    drop(progress.stdin.take());
    progress.wait()?;
    if !installation.wait()?.success() {
        bail!("{}", said[said.len().saturating_sub(8)..].join("\n"));
    }
    Ok(())
}
