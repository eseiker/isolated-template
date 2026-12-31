//! One program for all that is not a container or a unit: on the host, on the login screen and in a user's system.
mod host;
mod init;
mod install;
mod login;
mod namios;
mod nixos;
mod start;
mod util;

use anyhow::Result;
use std::env;

const HELP: &str = "\
As root:
  desktop setup                       what a stock Fedora bootc needs, once
  desktop user NAME [OPTION...]       add a user; the options are those of homectl
  desktop update [NAME...]            fetch the containers of the host: host, greetd, sound, cockpit, gdm, fairydust
  desktop back                        the containers from before the last update
  desktop gnome-lock                  what GNOME's lock screen needs
  desktop labels IMAGE                the SELinux labels of an image that is not in the list of the first login
  desktop seed nixos|namios           one download for all users";

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["setup"] => host::setup(),
        ["user", name, ref options @ ..] => host::user(name, options),
        ["update", ref names @ ..] => host::update(names),
        ["back"] => host::back(),
        ["gnome-lock"] => host::gnome_lock(),
        ["labels", image] => host::labels(image),
        ["seed", system] => host::seed(system),
        ["switch"] => host::switch(),
        // In the container of the host's image
        ["files"] => host::copy("/etc".as_ref(), "/host/etc".as_ref()),
        // On the login screen, as the user
        ["login"] => login::login(),
        ["first-login"] => login::first(),
        // On the host, as the user
        ["which"] => {
            if let Some(system) = start::System::installed()? {
                println!("{}", system.name());
            }
            Ok(())
        }
        ["why", system] => login::why(system),
        ["install", image] => install::install(image),
        ["install-bootc", sysroot, image] => install::bootc_inside(sysroot.as_ref(), image),
        ["start", system] => start::start(system),
        // In the user's system
        ["init", user, uid, gid] => init::init(user, uid.parse()?, gid.parse()?),
        ["manager"] => init::manager(),
        ["session"] => init::session(),
        _ => {
            println!("{HELP}");
            std::process::exit(2);
        }
    }
}
