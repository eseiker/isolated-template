//! The installer: one window with the steps. The work is done on the host, by the program `desktop`.
use gtk::prelude::*;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::ffi::OsStr;
use std::process::exit;
use std::rc::Rc;

const STEPS: [&str; 4] = ["Source", "System", "Name", "Install"];

#[derive(Clone)]
struct Installer {
    pages: gtk::Stack,
    steps: gtk::Box,
    message: gtk::Label,
    back: gtk::Button,
    next: gtk::Button,
    step: Rc<Cell<usize>>,
    /// 1: an address, or a file
    address: gtk::Entry,
    from_file: gtk::CheckButton,
    files: gtk::ListBox,
    /// 2: what it is, and what to add
    about: gtk::Label,
    found: gtk::DropDown,
    terminal: gtk::CheckButton,
    add: gtk::CheckButton,
    packages: gtk::Entry,
    found_lines: Rc<RefCell<Vec<(String, String)>>>,
    /// 3
    name: gtk::Entry,
    /// 4
    summary: gtk::Label,
    bar: gtk::ProgressBar,
    log: gtk::TextView,
}

pub fn show(app: &gtk::Application) {
    let entry = |hint: &str| gtk::Entry::builder().placeholder_text(hint).hexpand(true).build();
    let choice = |text: &str, group: Option<&gtk::CheckButton>| {
        let choice = gtk::CheckButton::builder().label(text).build();
        choice.set_group(group);
        choice
    };
    let web = choice("From the web", None);
    let terminal = choice("Only a terminal, to install one from", None);
    let installer = Installer {
        pages: gtk::Stack::builder().vexpand(true).transition_type(gtk::StackTransitionType::Crossfade).build(),
        steps: gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(18).build(),
        message: label("error", ""),
        back: gtk::Button::with_label("Back"),
        next: gtk::Button::builder().label("Next").css_classes(["suggested-action"]).build(),
        step: Rc::default(),
        address: entry("Address of a container image or a live ISO"),
        from_file: choice("From a file: an ISO that you downloaded, or on a USB drive", Some(&web)),
        files: gtk::ListBox::builder().selection_mode(gtk::SelectionMode::Single).build(),
        about: label("dim-label", ""),
        found: gtk::DropDown::from_strings(&[]),
        add: choice("These packages:", Some(&terminal)),
        terminal,
        packages: entry("task-gnome-desktop"),
        found_lines: Rc::default(),
        name: entry(""),
        summary: label("dim-label", ""),
        bar: gtk::ProgressBar::new(),
        log: gtk::TextView::builder()
            .wrap_mode(gtk::WrapMode::WordChar)
            .editable(false)
            .cursor_visible(false)
            .focusable(false)
            .monospace(true)
            .build(),
    };
    installer.fill(&web);
    installer.window(app).present();
    installer.go(0);
}

fn label(class: &str, text: &str) -> gtk::Label {
    gtk::Label::builder().label(text).css_classes([class]).xalign(0.0).wrap(true).selectable(class == "error").build()
}

/// The one that says what to do, and what belongs to it.
fn page(title: &str, parts: &[&gtk::Widget]) -> gtk::Box {
    let page = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(14).build();
    page.append(&label("title-2", title));
    parts.iter().for_each(|part| page.append(*part));
    page
}

fn scroll(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder()
        .child(child)
        .vexpand(true)
        .has_frame(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build()
}

impl Installer {
    fn fill(&self, web: &gtk::CheckButton) {
        for (number, name) in (1..).zip(STEPS) {
            self.steps.append(&gtk::Label::builder().label(format!("{number}. {name}")).xalign(0.0).build());
        }
        let hint = label(
            "dim-label",
            "Such as debian:trixie, quay.io/fedora-ostree-desktops/silverblue:45 or https://…/live.iso",
        );
        web.set_active(true);
        let again = gtk::Button::with_label("Look again");
        again.set_halign(gtk::Align::Start);
        let files = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(10).vexpand(true).build();
        files.append(&scroll(&self.files));
        files.append(&again);
        let (this, address) = (self.clone(), hint.clone());
        self.from_file.bind_property("active", &files, "visible").sync_create().build();
        self.from_file.connect_toggled(move |from_file| {
            this.address.set_visible(!from_file.is_active());
            address.set_visible(!from_file.is_active());
            if from_file.is_active() {
                this.look();
            }
        });
        let this = self.clone();
        again.connect_clicked(move |_| this.look());

        self.add.bind_property("active", &self.packages, "visible").sync_create().build();
        self.terminal.set_active(true);
        let this = self.clone();
        self.found.connect_selected_notify(move |_| this.describe());

        let log = scroll(&self.log);
        let pages = [
            page(
                "Which system?",
                &[
                    web.upcast_ref(),
                    self.address.upcast_ref(),
                    hint.upcast_ref(),
                    self.from_file.upcast_ref(),
                    files.upcast_ref(),
                ],
            ),
            page(
                "This is what was found",
                &[
                    self.found.upcast_ref(),
                    self.about.upcast_ref(),
                    self.terminal.upcast_ref(),
                    self.add.upcast_ref(),
                    self.packages.upcast_ref(),
                ],
            ),
            page(
                "What do you want to call it?",
                &[
                    self.name.upcast_ref(),
                    &label("dim-label", "The login screen shows this name to everybody.").upcast(),
                ],
            ),
            page("Install", &[self.summary.upcast_ref(), self.bar.upcast_ref(), log.upcast_ref()]),
        ];
        for (page, name) in pages.iter().zip(STEPS) {
            self.pages.add_named(page, Some(name));
        }
        for entry in [&self.address, &self.packages, &self.name] {
            let this = self.clone();
            entry.connect_activate(move |_| this.next());
        }
        let this = self.clone();
        self.files.connect_row_activated(move |_, _| this.next());
        let this = self.clone();
        self.next.connect_clicked(move |_| this.next());
        let this = self.clone();
        self.back.connect_clicked(move |_| match this.step.get() {
            4 => exit(0),
            step => this.go(step - 1),
        });
    }

    fn window(&self, app: &gtk::Application) -> gtk::ApplicationWindow {
        let buttons = gtk::Box::builder().spacing(10).halign(gtk::Align::End).build();
        buttons.append(&self.back);
        buttons.append(&self.next);
        let right = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).hexpand(true).build();
        right.append(&self.pages);
        right.append(&self.message);
        right.append(&buttons);
        let all = gtk::Box::builder().spacing(36).build();
        all.append(&self.steps);
        all.append(&right);
        all.set_margin_top(24);
        all.set_margin_bottom(24);
        all.set_margin_start(30);
        all.set_margin_end(30);
        let window = gtk::ApplicationWindow::builder().application(app).title("Install a system").child(&all);
        let window = window.default_width(860).default_height(540).build();
        // An installation would end with it
        let this = self.clone();
        window.connect_close_request(move |_| {
            let busy = this.step.get() == 3 && !this.next.is_sensitive();
            if busy {
                this.message.set_text("It is not finished yet.");
            }
            if busy { glib::Propagation::Stop } else { glib::Propagation::Proceed }
        });
        window
    }

    /// To a step. The fifth: it is installed
    fn go(&self, step: usize) {
        self.step.set(step);
        self.message.set_text("");
        if let Some(name) = STEPS.get(step) {
            self.pages.set_visible_child_name(name);
        }
        let mut steps = self.steps.first_child();
        for number in 0.. {
            let Some(label) = steps else { break };
            label.set_css_classes(if number == step.min(3) { &["heading"] } else { &["dim-label"] });
            steps = label.next_sibling();
        }
        self.bar.set_visible(false);
        self.back.set_visible(step != 0);
        self.next.set_label(["Next", "Next", "Next", "Install", "Start it"][step]);
        self.back.set_label(if step == 4 { "Later" } else { "Back" });
        self.busy(false);
        match step {
            0 => _ = self.address.grab_focus(),
            2 => _ = self.name.grab_focus(),
            _ => _ = self.next.grab_focus(),
        }
    }

    fn busy(&self, busy: bool) {
        self.back.set_sensitive(!busy);
        self.next.set_sensitive(!busy);
        self.pages.set_sensitive(!busy || self.step.get() == 3);
    }

    fn next(&self) {
        let this = self.clone();
        match self.step.get() {
            0 => {
                let typed = match self.files.selected_row().filter(|_| self.from_file.is_active()) {
                    Some(row) => row.tooltip_text().unwrap_or_default(),
                    None if self.from_file.is_active() => return self.message.set_text("Choose a file first."),
                    None => self.address.text(),
                };
                if !typed.trim().is_empty() {
                    glib::spawn_future_local(async move { this.check(typed.trim()).await });
                }
            }
            1 => self.go(2),
            2 if self.name.text().trim().is_empty() => self.message.set_text("It needs a name."),
            2 => {
                let text = format!(
                    "{}\nas “{}”. That downloads some gigabytes, which takes minutes.",
                    self.image(),
                    self.name.text()
                );
                self.summary.set_text(&text);
                self.log.buffer().set_text("");
                self.go(3);
            }
            3 => _ = glib::spawn_future_local(async move { this.install().await }),
            _ => {
                _ = glib::spawn_future_local(async {
                    host(&["start"], |_| ()).await;
                    let quit = ["--logout", "--no-prompt", "--force"];
                    let _ = std::process::Command::new("gnome-session-quit").args(quit).status();
                    exit(0)
                })
            }
        }
    }

    /// The ISOs that are there
    fn look(&self) {
        let this = self.clone();
        self.files.remove_all();
        self.message.set_text("Looking for ISOs.");
        glib::spawn_future_local(async move {
            let (_, said) = host(&["files"], |_| ()).await;
            // Between them may be why a drive was not mounted
            let (files, why): (Vec<_>, Vec<_>) = said.iter().partition(|line| line.starts_with('/'));
            this.message.set_text(&if files.is_empty() {
                let why: String = why.into_iter().map(|line| format!("\n{line}")).collect();
                format!("No ISO is there, neither in your files nor on a USB drive.{why}")
            } else {
                String::new()
            });
            this.files.remove_all();
            for file in files {
                let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
                let (place, name) = file.rsplit_once('/').unwrap_or(("", file));
                for (class, part) in [("heading", name), ("dim-label", place)] {
                    text.append(&gtk::Label::builder().label(part).xalign(0.0).css_classes([class]).build());
                }
                this.files.append(&gtk::ListBoxRow::builder().child(&text).tooltip_text(file).build());
            }
            this.files.select_row(this.files.row_at_index(0).as_ref());
        });
    }

    /// What is it?
    async fn check(&self, typed: &str) {
        let (image, packages) =
            if typed.starts_with('/') { (typed, "") } else { typed.split_once(' ').unwrap_or((typed, "")) };
        self.busy(true);
        self.message.set_text("Looking for it.");
        let (well, said) = host(&["check", image], |_| ()).await;
        self.busy(false);
        if !well {
            return self.message.set_text(&said.join("\n"));
        }
        let mut lines: Vec<_> = said.iter().filter_map(|line| line.split_once('\t')).collect();
        let mut take =
            |key: &str| lines.iter().position(|line| line.0 == key).map(|at| lines.remove(at).1).unwrap_or_default();
        let (free, name) = (take("free"), take("name"));
        self.name.set_text(name);
        self.packages.set_text(packages);
        (if packages.is_empty() { &self.terminal } else { &self.add }).set_active(true);
        self.about.set_tooltip_text(Some(free));
        let addresses: Vec<_> = lines.iter().map(|line| line.1).collect();
        self.found.set_model(Some(&gtk::StringList::new(&addresses)));
        self.found.set_sensitive(addresses.len() > 1);
        *self.found_lines.borrow_mut() =
            lines.iter().map(|(kind, address)| (kind.to_string(), address.to_string())).collect();
        self.describe();
        self.go(1);
    }

    fn describe(&self) {
        let lines = self.found_lines.borrow();
        let Some((kind, _)) = lines.get(self.found.selected() as usize) else { return };
        let what = match kind.as_str() {
            "bootc" => "A bootc image, which has to come with a desktop. bootc updates it as a whole.",
            "iso" => {
                "A live ISO. Its system gets installed with its desktop, and then updates itself as on a computer of its own."
            }
            "nixos" => "NixOS. What desktop do you want: gnome, kde, cosmic or sway? Or minimal: only a terminal.",
            "namios" => "namiOS, with the desktop niri.",
            _ => "An ordinary distribution, without a desktop. What should be there at the start?",
        };
        let free = self.about.tooltip_text().unwrap_or_default();
        self.about.set_text(&format!("{what}\n\nFree: {free}. Most systems take 5 to 8 GB."));
        let plain = kind == "plain";
        self.terminal.set_visible(plain);
        self.add.set_visible(plain);
        if kind == "nixos" {
            self.add.set_active(true);
            if self.packages.text().is_empty() {
                self.packages.set_text("gnome");
            }
        } else if !plain {
            self.terminal.set_active(true);
        }
    }

    /// With what is to be added
    fn image(&self) -> String {
        let image = self.found_lines.borrow().get(self.found.selected() as usize).map(|line| line.1.clone());
        let packages = if self.add.is_active() { self.packages.text() } else { Default::default() };
        format!("{} {packages}", image.unwrap_or_default()).trim_end().to_owned()
    }

    async fn install(&self) {
        self.busy(true);
        self.message.set_text("");
        self.bar.set_visible(true);
        let (bar, buffer, log) = (self.bar.clone(), self.log.buffer(), self.log.clone());
        let pulse = glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
            bar.pulse();
            glib::ControlFlow::Continue
        });
        let (image, name) = (self.image(), self.name.text());
        let (well, _) = host(&["install", &image, name.trim()], |line| {
            buffer.insert(&mut buffer.end_iter(), &format!("{line}\n"));
            log.scroll_to_mark(&buffer.create_mark(None, &buffer.end_iter(), false), 0.0, false, 0.0, 0.0);
        })
        .await;
        pulse.remove();
        self.go(if well { 4 } else { 3 });
        if well {
            self.summary.set_text(&format!("“{}” is installed.", name.trim()));
        } else {
            self.message.set_text("That did not work. Above is why.");
        }
    }
}

/// Runs the program on the host. Whether it went well, and all that it said
async fn host(args: &[&str], mut each: impl FnMut(&str)) -> (bool, Vec<String>) {
    let all: Vec<&OsStr> = ["desktop", "host"].iter().chain(args).map(OsStr::new).collect();
    let flags = gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_MERGE;
    let (program, mut said) = match gio::Subprocess::newv(&all, flags) {
        Ok(program) => (program, vec![]),
        Err(e) => return (false, vec![e.to_string()]),
    };
    let lines = gio::DataInputStream::new(&program.stdout_pipe().expect("it has one"));
    while let Ok(Some(line)) = lines.read_line_future(glib::Priority::DEFAULT).await {
        let line = String::from_utf8_lossy(&line).into_owned();
        each(&line);
        said.push(line);
    }
    (program.wait_check_future().await.is_ok(), said)
}
