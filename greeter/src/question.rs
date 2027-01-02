//! One question, or a message. The answer goes to standard output; whoever cancels ends it with an error.
use crate::window;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use std::io::{self, BufRead};
use std::process::exit;
use std::time::Duration;

enum Kind {
    /// For each line of the standard input: the answer, the name, and what it says beside it
    List(Vec<[String; 3]>),
    Entry(String),
    Confirm,
    Say,
    /// Shows the lines of the standard input until it ends
    Progress,
}

/// Of a list, at most
const HEIGHT: i32 = 560;

pub struct Question {
    kind: Kind,
    text: String,
}

pub fn read(kind: &str, text: &str, now: Option<&str>) -> Option<Question> {
    let kind = match kind {
        "list" => Kind::List(rows()),
        "entry" => Kind::Entry(now.unwrap_or_default().to_owned()),
        "confirm" => Kind::Confirm,
        "say" => Kind::Say,
        "progress" => Kind::Progress,
        _ => return None,
    };
    Some(Question { kind, text: text.to_owned() })
}

fn rows() -> Vec<[String; 3]> {
    let lines = io::stdin().lines().map_while(Result::ok);
    lines.filter_map(|row| row.splitn(3, '\t').map(str::to_owned).collect::<Vec<_>>().try_into().ok()).collect()
}

fn answer(text: &str) -> ! {
    println!("{text}");
    exit(0)
}

fn cancel() -> ! {
    exit(1)
}

impl Question {
    pub fn show(&self, app: &gtk::Application) {
        let card = gtk::Box::builder().name("card").orientation(gtk::Orientation::Vertical);
        let card = card.halign(gtk::Align::Center).valign(gtk::Align::Center).build();
        let (title, below) = self.text.split_once('\n').unwrap_or((&self.text, ""));
        for (name, text) in [("question", title), ("about", below)].into_iter().filter(|(_, text)| !text.is_empty()) {
            card.append(&label(name, text));
        }
        let buttons = gtk::Box::builder().name("buttons").halign(gtk::Align::End).build();
        let focus: gtk::Widget = match &self.kind {
            Kind::List(rows) => {
                let list = list(rows);
                let answers: Vec<_> = rows.iter().map(|[answer, ..]| answer.clone()).collect();
                list.connect_row_activated(move |_, row| answer(&answers[row.index() as usize]));
                card.append(&scroll(&list));
                buttons.append(&button("cancel", "Back", || cancel()));
                list.row_at_index(0).map_or(list.upcast(), |row| row.upcast())
            }
            Kind::Entry(now) => {
                let entry = gtk::Entry::builder().name("entry").text(now).build();
                entry.connect_activate(|entry| answer(&entry.text()));
                card.append(&entry);
                buttons.append(&button("cancel", "Back", || cancel()));
                let text = entry.clone();
                buttons.append(&button("ok", "OK", move || answer(&text.text())));
                entry.upcast()
            }
            Kind::Confirm => {
                let no = button("cancel", "Cancel", || cancel());
                buttons.append(&no);
                buttons.append(&button("ok", "OK", || answer("")));
                no.upcast()
            }
            Kind::Say => {
                let ok = button("ok", "OK", || answer(""));
                buttons.append(&ok);
                ok.upcast()
            }
            Kind::Progress => {
                let (bar, last) = (gtk::ProgressBar::new(), label("last", ""));
                last.set_ellipsize(gtk::pango::EllipsizeMode::End);
                last.set_lines(3);
                card.append(&bar);
                card.append(&last);
                let pulse = bar.clone();
                glib::timeout_add_local(Duration::from_millis(100), move || {
                    pulse.pulse();
                    glib::ControlFlow::Continue
                });
                let (sender, lines) = async_channel::unbounded();
                gio::spawn_blocking(move || {
                    for line in io::stdin().lock().split(b'\n').map_while(Result::ok) {
                        let _ = sender.send_blocking(String::from_utf8_lossy(&line).into_owned());
                    }
                });
                glib::spawn_future_local(async move {
                    while let Ok(line) = lines.recv().await {
                        last.set_text(&line);
                    }
                    answer("")
                });
                bar.upcast()
            }
        };
        card.append(&buttons);
        let window = window(app, &card);
        focus.grab_focus();
        if !matches!(self.kind, Kind::Progress) {
            let keys = gtk::EventControllerKey::new();
            keys.connect_key_pressed(
                |_, key, _, _| if key == gdk::Key::Escape { cancel() } else { glib::Propagation::Proceed },
            );
            window.add_controller(keys);
        }
    }
}

fn list(rows: &[[String; 3]]) -> gtk::ListBox {
    let list = gtk::ListBox::builder().name("list").selection_mode(gtk::SelectionMode::Browse).build();
    for [_, name, beside] in rows {
        list.append(&line(name, beside));
    }
    list
}

/// As high as it needs to be, unless that is more than the screen has.
fn scroll(list: &gtk::ListBox) -> gtk::ScrolledWindow {
    let scroll = gtk::ScrolledWindow::builder().child(list).propagate_natural_height(true).max_content_height(HEIGHT);
    scroll.hscrollbar_policy(gtk::PolicyType::Never).build()
}

fn button(name: &str, text: &str, work: impl Fn() + 'static) -> gtk::Button {
    let button = gtk::Button::builder().name(name).label(text).build();
    button.connect_clicked(move |_| work());
    button
}

fn label(name: &str, text: &str) -> gtk::Label {
    gtk::Label::builder().name(name).label(text).wrap(true).build()
}

/// And what it says beside the name.
fn line(name: &str, beside: &str) -> gtk::ListBoxRow {
    let text = gtk::Box::builder().spacing(24).build();
    text.append(&gtk::Label::builder().label(name).xalign(0.0).hexpand(true).css_classes(["name"]).build());
    let ellipsize = gtk::pango::EllipsizeMode::Middle;
    text.append(&gtk::Label::builder().label(beside).ellipsize(ellipsize).css_classes(["beside"]).build());
    gtk::ListBoxRow::builder().child(&text).build()
}
