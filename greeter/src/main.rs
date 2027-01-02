//! The screen before the desktop: whose system, and the password (greetd runs it in cage), and after that the questions and the installer of `desktop login`.
//! How it looks: /etc/desktop/greeter.css and greeter.ui, and what is in /etc/desktop/greeter. `login --demo` shows it without greetd.
mod greetd;
mod install;
mod login;
mod question;
mod users;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use std::env;
use std::path::Path;

const LOOK: &str = "/etc/desktop/greeter.css";
const OWN_LOOK: &str = "/etc/desktop/greeter/style.css";

fn main() -> glib::ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let show: Box<dyn Fn(&gtk::Application)> = match args[..] {
        ["login"] => Box::new(|app| login::show(app, false)),
        ["login", "--demo"] => Box::new(|app| login::show(app, true)),
        ["install"] => Box::new(install::show),
        [kind, text, ref more @ ..] => match question::read(kind, text, more.first().copied()) {
            Some(question) => Box::new(move |app| question.show(app)),
            None => return usage(),
        },
        _ => return usage(),
    };
    // No D-Bus of a session here
    let app = gtk::Application::builder().flags(gio::ApplicationFlags::NON_UNIQUE).build();
    app.connect_activate(move |app| {
        look();
        show(app);
    });
    app.run_with_args::<&str>(&[])
}

fn usage() -> glib::ExitCode {
    eprintln!("desktop-greeter login [--demo] | install | list|entry|confirm|say|progress TEXT [WHAT IS IN THE FIELD]");
    glib::ExitCode::FAILURE
}

fn look() {
    let display = gdk::Display::default().expect("no screen");
    for (file, priority) in [(LOOK, 0), (OWN_LOOK, 1)] {
        if Path::new(file).exists() {
            let css = gtk::CssProvider::new();
            css.load_from_path(file);
            gtk::style_context_add_provider_for_display(
                &display,
                &css,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + priority,
            );
        }
    }
}

/// A window over the whole screen.
fn window(app: &gtk::Application, screen: &impl IsA<gtk::Widget>) -> gtk::ApplicationWindow {
    let window = gtk::ApplicationWindow::builder().application(app).decorated(false).child(screen).build();
    window.fullscreen();
    window.present();
    window
}
