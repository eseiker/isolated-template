//! The one session of the login screen, as the user.
use crate::start::System;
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

/// `choose`: with the question which system, though there is one.
pub fn login(choose: bool) -> Result<()> {
    let _bus = system_bus()?;
    let session: Vec<_> = env::vars().map(|(name, _)| name).filter(|name| name.starts_with("XDG_S")).collect();
    run(command("systemctl", ["--user", "import-environment"]).args(session))?;
    if choose || installed()?.is_empty() {
        // One Wayland screen for the question, the progress and what went wrong
        run(command("cage", ["-s", "--"]).arg(env::current_exe()?).arg("first-login"))?;
    }
    let systems = installed()?;
    let Some((system, _)) = systems.first() else {
        return Ok(());
    };
    // Only one at a time has the screen. One that never ran is no error
    let others = System::ALL.map(System::name).into_iter().filter(|name| name != system);
    command("systemctl", ["--user", "stop"]).args(others).status()?;
    let ended = run(command("systemctl", ["--user", "restart", "--wait", system]));
    if ended.is_err() {
        let why = output(host(&["why", system]))?;
        let text = format!("--text={why}");
        run(command("cage", ["-s", "--", "zenity", "--error", "--no-markup", "--width=900", &text]))?;
    }
    Ok(())
}

/// The homes are not in the container of the login screen: the user's systemd on the host runs this for it.
fn host(args: &[&str]) -> Command {
    command("systemd-run", [&["--user", "--quiet", "--pipe", "--wait", PROGRAM], args].concat())
}

/// The names of the systems in the home, and the image of a bootc one. The first is the one that starts.
fn installed() -> Result<Vec<(String, String)>> {
    let systems = output(host(&["systems"]).stdin(Stdio::null()))?;
    let parts = systems.lines().map(|line| line.split_once('\t').unwrap_or((line, "")));
    Ok(parts.map(|(system, image)| (system.to_owned(), image.to_owned())).collect())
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

/// Which system, and its installation. Whoever cancels goes on with the one that they have.
pub fn first() -> Result<()> {
    loop {
        let installed = installed()?;
        let Some(answer) = ask(&installed)? else { break };
        let (what, system) = answer.split_once(' ').unwrap_or_default();
        let done = match what {
            "use" => run(host(&["use", system]).stdin(Stdio::null())),
            "delete" => {
                let image = installed.iter().find(|(name, _)| name == system).map_or("", |(_, image)| image);
                delete(system, &title(system, image)?)
            }
            _ => install(&answer),
        };
        match done {
            Ok(()) if what == "delete" => {}
            Ok(()) => break,
            Err(e) => {
                zenity(&["--error", "--no-markup", "--width=700", &format!("--text={e:#}")]).status()?;
            }
        }
    }
    Ok(())
}

fn zenity(args: &[&str]) -> Command {
    command("zenity", args)
}

fn ask(installed: &[(String, String)]) -> Result<Option<String>> {
    let systems = read(SYSTEMS)?;
    let systems: Vec<_> = systems.lines().filter_map(|line| line.split_once('\t')).collect();
    let mut list = zenity(&["--list", "--title=Your system", "--width=800", "--height=600"]);
    list.args(["--column=System", "--column=Image", "--column=", "--hide-column=3", "--print-column=3"]);
    list.arg(if installed.is_empty() {
        "--text=Which system do you want? It is installed into your home."
    } else {
        "--text=Which system do you want? Your files are the same in all of them; each has its own programs and settings in /etc and /var."
    });
    for (number, (system, image)) in installed.iter().enumerate() {
        let now = if number == 0 { "in use" } else { "installed" };
        list.args([&format!("{}, {now}", title(system, image)?), image, &format!("use {system}")]);
    }
    let has = |image: &str| installed.iter().any(|(system, _)| system == System::of(image).name());
    for (name, image) in systems.iter().filter(|(_, image)| !has(image)) {
        list.args([name, image, image]);
    }
    if !has("") || !has(" ") {
        list.args(["Another image", "", "other"]);
    }
    for (system, image) in installed {
        list.args([&format!("Delete {}", title(system, image)?), image, &format!("delete {system}")]);
    }
    match answer(&mut list)? {
        Some(image) if image == "other" => answer(&mut zenity(&[
            "--entry",
            "--title=Your system",
            "--text=A bootc image with a desktop. Or the image of an ordinary distribution, and the packages of its desktop:",
            "--entry-text=quay.io/",
            "--width=800",
        ])),
        answer => Ok(answer),
    }
}

/// What the question calls a system that is there.
fn title(system: &str, image: &str) -> Result<String> {
    let systems = read(SYSTEMS)?;
    let mut systems = systems.lines().filter_map(|line| line.split_once('\t'));
    let known = systems.find(|(_, known)| [system, image].contains(known));
    Ok(known.map_or("bootc image", |(name, _)| name).to_owned())
}

fn delete(system: &str, name: &str) -> Result<()> {
    let text =
        format!("--text=Delete {name}, with its programs and settings in /etc and /var? The files in your home stay.");
    let sure = zenity(&["--question", "--no-markup", "--default-cancel", "--title=Your system", "--width=700", &text])
        .status()?;
    if sure.success() { progress(&["delete", system], "Deleting it.") } else { Ok(()) }
}

/// What the user chose, unless they cancelled.
fn answer(dialog: &mut Command) -> Result<Option<String>> {
    let result = dialog.stderr(Stdio::inherit()).output()?;
    let text = String::from_utf8(result.stdout)?.trim().to_owned();
    Ok((result.status.success() && !text.is_empty()).then_some(text))
}

fn install(image: &str) -> Result<()> {
    progress(&["install", image], "Downloading it, which takes minutes.")
}

/// Runs it on the host, and shows the last line of what it says.
fn progress(work: &[&str], text: &str) -> Result<()> {
    let (output, input) = io::pipe()?;
    // The command keeps its ends of the pipe until it is dropped, here at the end of the statement
    let mut work = host(work).stdin(Stdio::null()).stdout(input.try_clone()?).stderr(input).spawn()?;
    let mut window =
        zenity(&["--progress", "--pulsate", "--auto-close", "--no-cancel", "--title=Your system", "--width=800"]);
    let mut window = window.arg(format!("--text={text}")).stdin(Stdio::piped()).spawn()?;
    let mut said = Vec::new();
    for line in BufReader::new(output).lines() {
        let line = line?;
        let _ = writeln!(window.stdin.as_mut().unwrap(), "# {line}");
        said.push(line);
    }
    drop(window.stdin.take());
    window.wait()?;
    if !work.wait()?.success() {
        bail!("{}", said[said.len().saturating_sub(8)..].join("\n"));
    }
    Ok(())
}
