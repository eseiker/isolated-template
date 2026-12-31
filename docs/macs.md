# Displays on USB-C, on Macs

For a Mac on an image with the kernel of Fedora Asahi, such as `quay.io/fedora-asahi-remix-atomic-desktops/base-atomic:45`, and with psboot's device trees:

    sudo ./base/fairydust.sh

It builds one kernel module, Asahi's fairydust, for the kernels of the host, and a container loads it at the start. After that what is on the USB-C ports is gone for a moment. Without a module that fits the kernel, the kernel's own stays, and only displays on USB-C do not work. `desktop-update.service` builds it for the kernel of a new version before you restart. When Fedora's kernel can do this by itself:

    sudo rm -r /etc/containers/systemd/fairydust.container /etc/desktop/images/fairydust
