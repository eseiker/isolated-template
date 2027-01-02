//! The one session of the login screen, as the user.
use crate::start::System;
use crate::util::{answer, command, output, question, read, run, runtime, user, write};
use anyhow::{Context, Result, bail};
use rustix::io::{FdFlags, fcntl_setfd};
use rustix::pipe::pipe;
use rustix::process::{getgid, getuid};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::Shutdown;
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::process::{self, Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::{env, fs, io, thread};

const PROGRAM: &str = "/etc/desktop/desktop";
/// In the list of somebody's systems, where the others are numbers
const INSTALL: &str = "install";
/// The unit of live.container, and its runtime directory
const LIVE: &str = "live";

/// What `manage` says at its end, if a system is to start. Else INSTALL, or nothing
const START: &str = "start";
/// What live.container may ask for: these commands on the host as the user, and START
const HOST: [&str; 3] = ["check", "files", "install"];

/// `id`: the system that the login screen offered. Without one: what to do with them, or which one to install.
pub fn login(id: Option<&str>) -> Result<()> {
    let _bus = system_bus()?;
    let session: Vec<_> = env::vars().map(|(name, _)| name).filter(|name| name.starts_with("XDG_S")).collect();
    run(command("systemctl", ["--user", "import-environment"]).args(session))?;
    // Only one at a time has the screen, and ~/system changes only when none runs. One that never ran is no error
    command("systemctl", ["--user", "stop"]).args(System::ALL.map(System::name)).arg(LIVE).status()?;
    match id.filter(|id| installed().is_ok_and(|systems| systems.iter().any(|system| system.id == *id))) {
        Some(id) => run(host(&["use", id]).stdin(Stdio::null()))?,
        None => match manage_first()?.as_str() {
            START => {}
            INSTALL if live()? => {}
            _ => return Ok(()),
        },
    }
    let systems = installed()?;
    let Some(system) = systems.first() else {
        return Ok(());
    };
    start(&system.kind)
}

/// Until it ends.
fn start(unit: &str) -> Result<()> {
    if run(command("systemctl", ["--user", "restart", "--wait", unit])).is_err() {
        let why = output(host(&["why", unit]))?;
        run(cage(&["desktop-greeter", "say", &why]))?;
    }
    Ok(())
}

/// Who has no system needs one.
fn manage_first() -> Result<String> {
    if installed()?.is_empty() { Ok(INSTALL.to_owned()) } else { output(cage(&["desktop", "manage"])) }
}

/// The system without one, from which one is installed. Whether that is to start
fn live() -> Result<bool> {
    let directory = runtime()?.join(LIVE);
    if directory.exists() {
        fs::remove_dir_all(&directory)?;
    }
    fs::DirBuilder::new().mode(0o700).create(&directory)?;
    // podman cannot add the user to the files of the image, which are root's of the host
    let (name, uid, gid) = (user()?, getuid(), getgid());
    write(
        directory.join("passwd"),
        format!("root:x:0:0::/root:/bin/sh\n{name}:x:{uid}:{gid}:{name}:/home/{name}:/bin/bash\n"),
    )?;
    write(directory.join("group"), format!("root:x:0:\n{name}:x:{gid}:\n"))?;
    let socket = UnixListener::bind(directory.join("host"))?;
    let chosen = Arc::new(AtomicBool::new(false));
    let choose = chosen.clone();
    thread::spawn(move || {
        for stream in socket.incoming().flatten() {
            let choose = choose.clone();
            thread::spawn(move || {
                if let Err(e) = serve(stream, &choose, host) {
                    eprintln!("The live system asked: {e:#}");
                }
            });
        }
    });
    start(LIVE)?;
    Ok(chosen.load(Ordering::Relaxed))
}

/// Does what `ask` asks for: words, with NUL between them. Answers with what the command says, then NUL, and a 0 if all went well.
fn serve(mut stream: UnixStream, chosen: &AtomicBool, host: impl Fn(&[&str]) -> Command) -> Result<()> {
    let mut words = String::new();
    stream.read_to_string(&mut words)?;
    let words: Vec<_> = words.split('\0').collect();
    let well = if words == [START] {
        chosen.store(true, Ordering::Relaxed);
        true
    } else if HOST.contains(&words[0]) {
        let (output, errors) = (OwnedFd::from(stream.try_clone()?), OwnedFd::from(stream.try_clone()?));
        host(&words).stdin(Stdio::null()).stdout(output).stderr(errors).status()?.success()
    } else {
        false
    };
    Ok(stream.write_all(if well { b"\x000" } else { b"\x001" })?)
}

/// In the live system: see `serve`.
pub fn ask(words: &[&str]) -> Result<()> {
    let stream = UnixStream::connect(runtime()?.join("host")).context("the login screen")?;
    if !answered(stream, words, &mut io::stdout())? {
        process::exit(1);
    }
    Ok(())
}

fn answered(mut stream: UnixStream, words: &[&str], to: &mut impl Write) -> Result<bool> {
    stream.write_all(words.join("\0").as_bytes())?;
    stream.shutdown(Shutdown::Write)?;
    let mut stream = BufReader::new(stream);
    let mut line = vec![];
    while stream.read_until(b'\n', &mut line)? > 0 {
        let end = line.iter().position(|byte| *byte == 0);
        to.write_all(&line[..end.unwrap_or(line.len())])?;
        to.flush()?;
        if let Some(end) = end {
            return Ok(line[end + 1..] == *b"0");
        }
        line.clear();
    }
    bail!("the login screen has gone")
}

fn cage(command: &[&str]) -> Command {
    self::command("cage", [&["-s", "--", "desktop", "screen"], command].concat())
}

/// On a Wayland screen: runs the command, with everything larger on a screen with many pixels. On 1080 lines one is one.
pub fn screen(program: &[&str]) -> Result<()> {
    // Not worth a login that fails
    if let Err(e) = scale() {
        eprintln!("The size of the screen: {e:#}");
    }
    let (program, args) = program.split_first().context("which program?")?;
    Err(command(program, args).exec().into())
}

fn scale() -> Result<()> {
    let screens: Value = serde_json::from_str(&output(command("wlr-randr", ["--json"]))?)?;
    for screen in screens.as_array().into_iter().flatten() {
        let modes = screen["modes"].as_array().into_iter().flatten();
        let lines = modes.filter(|mode| mode["current"] == true).filter_map(|mode| mode["height"].as_f64()).next();
        let (Some(name), Some(lines)) = (screen["name"].as_str(), lines) else { continue };
        let scale = (lines / 1080.0 * 4.0).floor().max(4.0) / 4.0;
        run(command("wlr-randr", ["--output", name, "--scale", &scale.to_string()]))?;
    }
    Ok(())
}

/// The homes are not in the container of the login screen: the user's systemd on the host runs this for it.
fn host(args: &[&str]) -> Command {
    command("systemd-run", [&["--user", "--quiet", "--pipe", "--wait", PROGRAM], args].concat())
}

/// What `desktop systems` says of one.
struct Mine {
    id: String,
    kind: String,
    name: String,
    image: String,
}

/// The first is the one in use.
fn installed() -> Result<Vec<Mine>> {
    let systems = output(host(&["systems"]).stdin(Stdio::null()))?;
    let parts = systems.lines().map(|line| line.splitn(4, '\t').map(str::to_owned).collect::<Vec<_>>());
    let systems = parts.filter_map(|parts| <[String; 4]>::try_from(parts).ok());
    Ok(systems.map(|[id, kind, name, image]| Mine { id, kind, name, image }).collect())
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

/// All that can be done with the systems of a user.
pub fn manage() -> Result<()> {
    loop {
        let installed = installed()?;
        let picked = if installed.is_empty() { Some(INSTALL.to_owned()) } else { pick(&installed)? };
        let Some(picked) = picked else { return Ok(()) };
        let Some(system) = installed.iter().find(|system| system.id == picked) else {
            println!("{INSTALL}");
            return Ok(());
        };
        match change(system) {
            Ok(true) => {
                println!("{START}");
                return Ok(());
            }
            Ok(false) => {}
            Err(e) => drop(question("say", &format!("{e:#}")).status()?),
        }
    }
}

fn pick(installed: &[Mine]) -> Result<Option<String>> {
    let rows = installed.iter().map(|system| format!("{}\t{}\t\n", system.id, system.name)).collect::<String>();
    answer(&mut question("list", ""), &(rows + INSTALL + "\tInstall another system\t\n"))
}

/// Whether it is to start.
fn change(system: &Mine) -> Result<bool> {
    let Mine { id, name, image, .. } = system;
    let rows = "start\tStart\t\nrename\tRename\t\ndelete\tDelete\t\n";
    match answer(&mut question("list", &format!("{name}\n{}", address(image))), rows)?.as_deref() {
        Some("start") => run(host(&["use", id]).stdin(Stdio::null())).map(|()| true),
        Some("rename") => {
            if let Some(name) = answer(question("entry", "Name").arg(name), "")? {
                output(host(&["rename", id, &name]).stdin(Stdio::null()))?;
            }
            Ok(false)
        }
        Some("delete") => {
            let text = format!(
                "Delete {name}?\nWith its programs and settings in /etc and /var. The files in your home stay."
            );
            if question("confirm", &text).stdout(Stdio::null()).status()?.success() {
                progress(&["delete", id], "Deleting it.")?;
            }
            Ok(false)
        }
        _ => Ok(false),
    }
}

/// What to show of an image. NixOS and namiOS have none.
fn address(image: &str) -> &str {
    if image.contains('/') { image.split('#').next().unwrap_or(image) } else { "" }
}

/// Runs it on the host, and shows the last line of what it says.
fn progress(work: &[&str], text: &str) -> Result<()> {
    let (output, input) = io::pipe()?;
    // The command keeps its ends of the pipe until it is dropped, here at the end of the statement
    let mut work = host(work).stdin(Stdio::null()).stdout(input.try_clone()?).stderr(input).spawn()?;
    let mut window = question("progress", text).stdin(Stdio::piped()).spawn()?;
    let mut said = Vec::new();
    for line in BufReader::new(output).lines() {
        let line = line?;
        let _ = writeln!(window.stdin.as_mut().unwrap(), "{line}");
        said.push(line);
    }
    drop(window.stdin.take());
    window.wait()?;
    if !work.wait()?.success() {
        bail!("{}", said[said.len().saturating_sub(8)..].join("\n"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_live_system_asks() -> Result<()> {
        let ask = |words: &[&str]| -> Result<(bool, String, bool)> {
            let (ours, theirs) = UnixStream::pair()?;
            let chosen = Arc::new(AtomicBool::new(false));
            let choose = chosen.clone();
            let echo = |words: &[&str]| {
                command("sh", ["-c", "echo \"$@\"; echo of it >&2; [ \"$2\" != bad ]", "sh"].iter().chain(words))
            };
            let server = thread::spawn(move || serve(theirs, &choose, echo));
            let mut said = vec![];
            let well = answered(ours, words, &mut said)?;
            server.join().unwrap()?;
            Ok((well, String::from_utf8(said)?, chosen.load(Ordering::Relaxed)))
        };
        assert_eq!(ask(&["check", "a b"])?, (true, "check a b\nof it\n".into(), false));
        assert_eq!(ask(&["install", "bad"])?, (false, "install bad\nof it\n".into(), false));
        assert_eq!(ask(&["delete", "1"])?, (false, String::new(), false));
        assert_eq!(ask(&["start"])?, (true, String::new(), true));
        Ok(())
    }
}
