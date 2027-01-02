# The login screen

It shows the users. Who is picked types the password, and can take another of their systems; otherwise the one used last starts. The questions after it, such as which system to install, look the same.

Yours, on the host:

| | |
|---|---|
| `/etc/desktop/greeter/background` | a JPEG or PNG picture, under this name without an ending |
| `/etc/desktop/greeter/style.css` | colours, fonts, sizes, borders, pictures: CSS, as far as GTK 4 knows it |
| `/etc/desktop/greeter/layout.ui` | where the parts are, and what they say: GTK 4's format for GtkBuilder |

They are there at the next login screen; no image is built, and an update leaves them alone.

Your rules come after those of [`/etc/desktop/greeter.css`](../etc/desktop/greeter.css), which has all the names to use. For instance:

    window { color: #2a2438; }
    #clock { font-family: serif; color: white; }
    #card { background: rgba(255, 250, 245, 0.82); }
    #user-alice { background: url("alice.jpg") center / cover; color: transparent; }
    #logo { min-width: 96px; min-height: 96px; background: url("logo.svg") center / contain no-repeat; }

`#user-alice` is the picture of the user `alice`.

Your layout replaces [`/etc/desktop/greeter.ui`](../etc/desktop/greeter.ui), and at its top is which parts there are. Start with a copy. With an error in yours, the login screen uses its own again and says what is wrong.

Try them in any desktop with GTK 4, with `greeter.css`, `greeter.ui` and yours in the same places: `cargo run --manifest-path greeter/Cargo.toml -- login --demo`.

On a screen with more than 1080 lines everything gets larger in proportion.
