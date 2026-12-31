#!/bin/bash
# Only on a Mac with the kernel of Fedora Asahi: displays on USB-C, until that kernel can do it by itself
set -ex
cd "$(dirname "$0")"
cp -r fairydust /etc/desktop/images
install -Dm644 fairydust.container /etc/containers/systemd/fairydust.container
restorecon -R /etc/containers /etc/desktop
/etc/desktop/update fairydust
systemctl daemon-reload
systemctl start fairydust
