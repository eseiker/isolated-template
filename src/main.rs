//! One program for all that is not a container or a unit: on the host, on the login screen and in a user's system.
mod bootc;
mod home;
mod host;
mod image;
mod init;
mod install;
mod linux;
mod login;
mod namios;
mod nix;
mod nixos;
mod share;
mod start;
mod util;

use anyhow::Result;
use start::Installed;
use std::env;

const HELP: &str = "\
As root:
  desktop setup                       what a stock Fedora bootc needs, once
  desktop user NAME [OPTION...]       add a user; the options are those of homectl
  desktop update [NAME...]            fetch the containers of the host: host, base, cockpit, gdm, mesa, fairydust
  desktop back                        the containers from before the last update
  desktop gnome-lock                  what GNOME's lock screen needs
  desktop labels IMAGE                the SELinux labels of a bootc image, if installing it says: Invalid argument
  desktop share SYSTEM                one store for all users of it: the first one, or an update. nixos, nixos-unstable, namios or a bootc image
  desktop share SYSTEM prune          an update, without what only older ones needed
  desktop share SYSTEM force          an update that no longer waits for who has not logged in since a prune

As a user, on the host:
  desktop systems                     yours: number, kind, name, image. The one in use first
  desktop install IMAGE [NAME]        one more: the address of an image or a live ISO, or the path of an ISO
  desktop rename NUMBER NAME
  desktop delete NUMBER               with its settings. Your files stay";

fn main() -> Result<()> {
    let mut args = env::args();
    // systemd-homed starts it under this name
    let homework = args.next().is_some_and(|name| name.ends_with("/systemd-homework"));
    let args: Vec<String> = args.collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        [verb] if homework => home::work(verb),
        ["setup"] => host::setup(),
        ["user", name, ref options @ ..] => host::user(name, options),
        ["update", ref names @ ..] => host::update(names),
        ["back"] => host::back(),
        ["gnome-lock"] => host::gnome_lock(),
        ["labels", image] => host::labels(image),
        ["share", system] => share::share(system, "update"),
        ["share", system, how @ ("prune" | "force")] => share::share(system, how),
        // Around a user's systemd
        ["mount", uid] => share::mount(uid.parse()?),
        ["unmount", uid] => share::unmount(uid.parse()?),
        ["switch"] => host::switch(),
        // In the container of the host's image
        ["copy"] => host::copy("/files".as_ref(), "/host/etc".as_ref()),
        // On the login screen, as the user
        ["login", id] => login::login(Some(id)),
        ["login"] => login::login(None),
        ["manage"] => login::manage(),
        ["screen", ref program @ ..] => login::screen(program),
        // In live.container
        ["host", ref words @ ..] => login::ask(words),
        // On the host, as the user
        ["systems"] => start::systems(),
        ["check", typed] => image::check(typed),
        ["files"] => linux::files(),
        ["downloads"] => install::downloads(),
        ["use", id] => Installed::find(id)?.choose(),
        // By ssh the name comes in words
        ["rename", id, ref name @ ..] => Installed::find(id)?.rename(&name.join(" ")),
        ["delete", id] => Installed::find(id)?.delete(),
        ["why", system] => login::why(system),
        ["install", image] => install::install(image, None),
        ["install", image, name] => install::install(image, Some(name)),
        ["install-bootc", sysroot, image] => bootc::inside(sysroot.as_ref(), image, false),
        ["pull-bootc", sysroot, image] => bootc::inside(sysroot.as_ref(), image, true),
        ["follow-bootc", id] => share::start(&Installed::find(id)?.directory()?).map(drop),
        ["bring-bootc", sysroot, new] => bootc::bring(sysroot.as_ref(), new.as_ref()),
        ["renew-bootc", own, shared] => bootc::renew(own.as_ref(), shared.as_ref()),
        ["start", system] => start::start(system.parse()?),
        // In the user's system
        ["init", user, uid, gid] => init::init(user, uid.parse()?, gid.parse()?),
        ["adopt", user, uid, gid] => init::adopt(user, uid.parse()?, gid.parse()?),
        ["boot", user, uid, gid] => init::boot(user, uid.parse()?, gid.parse()?),
        ["plain", user, uid, gid] => init::plain(user, uid.parse()?, gid.parse()?),
        ["join", uid] => init::join(uid),
        ["manager"] => init::manager(),
        ["session", ref places @ ..] => init::session(places),
        _ => {
            println!("{HELP}");
            std::process::exit(2);
        }
    }
}
