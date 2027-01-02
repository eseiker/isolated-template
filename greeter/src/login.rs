//! Who, the password, and if they want another one than last time, which system.
use crate::users::{self, User};
use crate::{greetd, window};
use anyhow::{Context, Result, bail};
use async_channel::{Receiver, Sender};
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::Command;
use std::rc::Rc;
use std::sync::Arc;

const LAYOUT: &str = "/etc/desktop/greeter.ui";
const OWN_LAYOUT: &str = "/etc/desktop/greeter/layout.ui";

pub fn show(app: &gtk::Application, demo: bool) {
    let own = Path::new(OWN_LAYOUT).exists().then(|| Parts::read(OWN_LAYOUT));
    // A mistake in it must not keep anybody out
    let (parts, wrong) = match own {
        Some(Ok(parts)) => (parts, None),
        Some(Err(e)) => (Parts::read(LAYOUT).expect("no layout"), Some(format!("Your layout is not used. {e:#}"))),
        None => (Parts::read(LAYOUT).expect("no layout"), None),
    };
    glib::spawn_future_local(Screen::new(app, parts, demo).serve(wrong));
}

/// What the layout has. Most of it is not needed to log in.
#[derive(Clone)]
struct Parts {
    screen: gtk::Widget,
    users: gtk::Box,
    password: gtk::PasswordEntry,
    pages: Option<gtk::Stack>,
    user: Option<gtk::Box>,
    system: Option<gtk::DropDown>,
    prompt: Option<gtk::Label>,
    message: Option<gtk::Label>,
    clock: Option<gtk::Label>,
    date: Option<gtk::Label>,
    back: Option<gtk::Button>,
    restart: Option<gtk::Button>,
    power_off: Option<gtk::Button>,
}

impl Parts {
    fn read(file: &str) -> Result<Parts> {
        let layout = gtk::Builder::new();
        layout.add_from_file(file)?;
        Ok(Parts {
            screen: layout.object("screen").context("there is no \"screen\"")?,
            users: layout.object("users").context("there is no GtkBox \"users\"")?,
            password: layout.object("password").context("there is no GtkPasswordEntry \"password\"")?,
            pages: layout.object("pages"),
            user: layout.object("user"),
            system: layout.object("system"),
            prompt: layout.object("prompt"),
            message: layout.object("message"),
            clock: layout.object("clock"),
            date: layout.object("date"),
            back: layout.object("back"),
            restart: layout.object("restart"),
            power_off: layout.object("power-off"),
        })
    }

    fn say(&self, text: &str) {
        if let Some(message) = &self.message {
            message.set_text(text);
            message.set_visible(!text.is_empty());
        }
    }

    fn ask(&self, prompt: &str) {
        if let Some(label) = &self.prompt {
            label.set_text(prompt);
        }
    }

    fn page(&self, name: &str) {
        if let Some(pages) = &self.pages {
            pages.set_visible_child_name(name);
        }
    }

    /// Runs once a second what the labels say.
    fn tick(&self) {
        let labels = [&self.clock, &self.date].into_iter().flatten();
        let labels: Vec<_> = labels.map(|label| (label.clone(), label.text())).collect();
        let zone = zone();
        let tick = move || {
            let now = glib::DateTime::now(&zone).ok();
            for (label, format) in &labels {
                label.set_text(&now.as_ref().and_then(|now| now.format(format).ok()).unwrap_or_default());
            }
            glib::ControlFlow::Continue
        };
        tick();
        glib::timeout_add_seconds_local(1, tick);
    }
}

enum Input {
    Text(String),
    Back,
}

#[derive(Clone)]
struct Screen {
    app: gtk::Application,
    parts: Parts,
    users: Rc<RefCell<Vec<User>>>,
    /// Which one of them
    picked: Rc<RefCell<Option<User>>>,
    sender: Sender<Input>,
    input: Receiver<Input>,
    demo: bool,
}

impl Screen {
    fn new(app: &gtk::Application, parts: Parts, demo: bool) -> Screen {
        let (sender, input) = async_channel::unbounded();
        let window = window(app, &parts.screen);
        parts.tick();
        for (button, verb) in [(&parts.restart, "reboot"), (&parts.power_off, "poweroff")] {
            let Some(button) = button else { continue };
            let parts = parts.clone();
            button.connect_clicked(move |_| {
                // In its container, with the host's processes in sight, systemctl believes to be in a chroot
                let mut systemctl = Command::new("systemctl");
                if !demo && let Err(e) = systemctl.arg(verb).env("SYSTEMD_IGNORE_CHROOT", "1").spawn() {
                    parts.say(&format!("systemctl: {e}"));
                }
            });
        }
        let screen =
            Screen { app: app.clone(), parts, users: Rc::default(), picked: Rc::default(), sender, input, demo };
        let parts = &screen.parts;
        let enter = screen.sender.clone();
        parts.password.connect_activate(move |password| {
            let _ = enter.try_send(Input::Text(password.text().into()));
        });
        if let Some(system) = &parts.system {
            let password = parts.password.clone();
            system.connect_selected_notify(move |_| {
                password.grab_focus();
            });
        }
        if let Some(back) = &parts.back {
            let screen = screen.clone();
            back.connect_clicked(move |_| screen.back());
        }
        let keys = gtk::EventControllerKey::new();
        let escape = screen.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                escape.back();
            }
            glib::Propagation::Proceed
        });
        window.add_controller(keys);
        screen
    }

    fn fill(&self, users: Vec<User>) {
        if !users.is_empty() && *self.users.borrow() == users {
            return;
        }
        while let Some(old) = self.parts.users.first_child() {
            self.parts.users.remove(&old);
        }
        let across = self.parts.users.orientation() == gtk::Orientation::Horizontal;
        let inside = if across { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal };
        for user in &users {
            let face = gtk::Box::builder().orientation(inside).build();
            show_user(&face, &user.name);
            let button = gtk::Button::builder().child(&face).build();
            let (screen, user) = (self.clone(), user.clone());
            button.connect_clicked(move |_| screen.pick(&user));
            self.parts.users.append(&button);
        }
        self.parts.password.set_visible(!users.is_empty());
        self.parts.say(if users.is_empty() {
            "No users yet. On the host: sudo /etc/desktop/desktop user NAME"
        } else {
            ""
        });
        if let Some(back) = &self.parts.back {
            back.set_visible(users.len() > 1);
        }
        let first = users.first().cloned();
        let several = users.len() > 1;
        self.users.replace(users);
        match first {
            // The one who was here last is a key away
            Some(user) => {
                self.pick(&user);
                if several {
                    self.back();
                }
            }
            None => self.parts.page("log-in"),
        }
    }

    /// Whatever was asked before is over.
    fn pick(&self, user: &User) {
        let _ = self.sender.try_send(Input::Back);
        let Parts { user: face, system, .. } = &self.parts;
        if let Some(face) = face {
            while let Some(old) = face.first_child() {
                face.remove(&old);
            }
            show_user(face, &user.name);
        }
        if let Some(system) = system {
            let names = user.systems.iter().map(|(_, name)| name.as_str());
            let names: Vec<_> = names.chain(["Manage systems"]).collect();
            system.set_model(Some(&gtk::StringList::new(&names)));
            // Who has none is asked anyway
            system.set_visible(!user.systems.is_empty());
        }
        for (button, one) in self.buttons().zip(self.users.borrow().iter()) {
            button.set_css_classes(if one == user { &["picked"] } else { &[] });
        }
        self.picked.replace(Some(user.clone()));
        self.parts.say("");
        self.parts.page("log-in");
        self.wait_for("Password");
    }

    fn back(&self) {
        let _ = self.sender.try_send(Input::Back);
        if !self.parts.users.is_sensitive() {
            return; // One moment
        }
        self.parts.say("");
        self.parts.password.set_text("");
        if self.users.borrow().len() < 2 {
            return;
        }
        self.parts.page("pick");
        if self.parts.pages.is_some() {
            // The same one again
            let users = self.users.borrow();
            let at = users.iter().position(|user| Some(user) == self.picked.borrow().as_ref()).unwrap_or(0);
            self.buttons().nth(at).map(|button| button.grab_focus());
        }
    }

    /// As many as there are users.
    fn buttons(&self) -> impl Iterator<Item = gtk::Widget> + use<> {
        std::iter::successors(self.parts.users.first_child(), |button| button.next_sibling())
    }

    async fn serve(self, wrong: Option<String>) {
        self.fill(if self.demo { users::demo() } else { users::all() });
        if let Some(wrong) = wrong {
            eprintln!("{wrong}");
            self.parts.page("log-in");
            self.parts.say(&wrong);
        }
        // A new user appears by itself
        let names = gio::File::for_path(users::NAMES);
        let monitor = names.monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE);
        if let (Ok(monitor), false) = (&monitor, self.demo) {
            let screen = self.clone();
            monitor.connect_changed(move |_, _, _, _| screen.fill(users::all()));
        }
        loop {
            let password = match self.input.recv().await {
                Ok(Input::Text(text)) if !text.is_empty() => text,
                Ok(_) => continue,
                Err(_) => return,
            };
            let Some(user) = self.picked.borrow().clone() else { continue };
            let system = self.parts.system.as_ref().map_or(0, |system| system.selected() as usize);
            let system = user.systems.get(system).map(|(id, _)| *id);
            self.parts.say("");
            let result = self.log_in(&user.name, system, password).await;
            if let Ok(true) = result {
                return self.app.quit();
            }
            // Who went back is there already
            if let Err(e) = result {
                self.wait_for("Password");
                self.parts.say(&format!("{e:#}"));
            }
            // What was typed meanwhile
            while self.input.try_recv().is_ok() {}
        }
    }

    fn wait_for(&self, prompt: &str) {
        self.parts.ask(prompt);
        self.parts.password.set_text("");
        self.sensitive(true);
        self.parts.password.grab_focus();
    }

    fn busy(&self) {
        self.parts.ask("One moment");
        self.sensitive(false);
    }

    fn sensitive(&self, now: bool) {
        self.parts.password.set_sensitive(now);
        self.parts.users.set_sensitive(now);
        if let Some(system) = &self.parts.system {
            system.set_sensitive(now);
        }
        if let Some(back) = &self.parts.back {
            back.set_sensitive(now);
        }
    }

    /// Whether the login goes on. Not if the user went back.
    async fn log_in(&self, user: &str, system: Option<u32>, password: String) -> Result<bool> {
        self.busy();
        if self.demo {
            glib::timeout_future_seconds(1).await;
            bail!("This is only to look at.");
        }
        let greetd = Arc::new(greetd::connect()?);
        let result = self.talk(&greetd, user, system, password).await;
        if !matches!(result, Ok(true)) {
            let _ = ask(&greetd, json!({ "type": "cancel_session" })).await;
        }
        result
    }

    async fn talk(&self, greetd: &Arc<UnixStream>, user: &str, system: Option<u32>, password: String) -> Result<bool> {
        let mut password = Some(password);
        let mut said = String::new();
        let mut reply = ask(greetd, json!({ "type": "create_session", "username": user })).await?;
        while reply["type"] == "auth_message" {
            let text = reply["auth_message"].as_str().unwrap_or_default().trim().to_owned();
            let response = match reply["auth_message_type"].as_str() {
                Some("secret") if password.is_some() => json!(password.take()),
                Some("secret" | "visible") => {
                    self.parts.say(&said);
                    said.clear();
                    self.wait_for(&text);
                    let Input::Text(answer) = self.input.recv().await? else { return Ok(false) };
                    self.busy();
                    json!(answer)
                }
                _ => {
                    said += &format!("{text}\n");
                    Value::Null
                }
            };
            reply = ask(greetd, json!({ "type": "post_auth_message_response", "response": response })).await?;
        }
        if reply["type"] == "success" {
            // Without a number: with the question which system
            let id = system.map(|id| id.to_string());
            let program: Vec<_> = ["desktop", "login"].into_iter().chain(id.as_deref()).collect();
            reply = ask(greetd, json!({ "type": "start_session", "cmd": program, "env": [] })).await?;
        }
        if reply["type"] == "success" {
            return Ok(true);
        }
        if reply["error_type"] == "auth_error" {
            bail!("{said}That password is not right.");
        }
        bail!("{said}{}", reply["description"].as_str().unwrap_or("greetd does not say why"))
    }
}

/// Checking a password takes a while, and opening a home too.
async fn ask(greetd: &Arc<UnixStream>, message: Value) -> Result<Value> {
    let greetd = greetd.clone();
    gio::spawn_blocking(move || greetd::ask(&greetd, &message)).await.ok().context("greetd")?
}

/// A picture, which is the first letter until the style has one for #user-NAME, and the name.
fn show_user(into: &gtk::Box, name: &str) {
    let letter = name.chars().next().unwrap_or_default().to_uppercase().to_string();
    let picture = gtk::Label::builder().label(letter).css_classes(["picture"]).name(format!("user-{name}"));
    into.append(&picture.halign(gtk::Align::Center).valign(gtk::Align::Center).build());
    into.append(&gtk::Label::builder().label(name).css_classes(["name"]).build());
}

/// The one of the host. Its container has a /etc of its own.
fn zone() -> glib::TimeZone {
    let asked = Command::new("timedatectl").args(["show", "--property=Timezone", "--value"]).output();
    let zone = asked.ok().and_then(|asked| String::from_utf8(asked.stdout).ok());
    glib::TimeZone::new(zone.as_deref().map(str::trim))
}
