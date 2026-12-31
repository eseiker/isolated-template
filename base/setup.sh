#!/bin/bash
# All that root adds to a stock Fedora bootc
set -ex
cd "$(dirname "$0")"
# The containers of the host: the login screen, the sound of all desktops, and cockpit. They are built here, and again with each update of the host
install -Dm755 -t /etc/desktop update/update
mkdir -p /etc/desktop/images /var/lib/desktop
cp -r greetd sound cockpit /etc/desktop/images
/etc/desktop/update greetd sound cockpit
install -Dm644 -t /etc/containers/systemd greetd.container cockpit.container
install -Dm644 sound.container /etc/containers/systemd/users/sound.container
install -m644 -t /etc/systemd/system update/desktop-update.{service,path,timer}
# What it starts, the same for everyone
install -Dm644 desktop.container /etc/containers/systemd/users/desktop.container
# Their systems: the image of who has not chosen one, what runs before the desktop and in it, and what they reach on the system bus
install -Dm644 -t /etc/desktop desktop/{image,sysroot,init,session.service,bus,labels}
restorecon -R /etc/containers /etc/desktop /etc/systemd
systemctl daemon-reload
systemctl enable --now desktop-update.{path,timer}
systemctl set-default graphical.target
# Users with a home of systemd-homed, also as members of the system's groups: wheel
authselect enable-feature with-systemd-homed
authselect enable-feature with-group-merging
systemctl enable --now systemd-homed
# The password dialogs of the desktops: it checks the password. And for run0 it asks each time
systemctl enable --now polkit-agent-helper.socket
install -Dm644 ask-each-time.rules /etc/polkit-1/rules.d/zz-ask-each-time.rules
restorecon -R /etc/polkit-1
# The default image can have SELinux labels that this host does not know
bash /etc/desktop/labels "$(cat /etc/desktop/image)"
