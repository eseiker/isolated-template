# One Mesa for all desktops

Programs draw with the Mesa of their own system. That of a stock image does not know the GPU driver of Aurora's kernel for Macs, `aurora`, so there the host brings one: [Aurora's](https://download.opensuse.org/repositories/home:/psboot:/aurora/EL_10/), in `/var/lib/desktop/mesa`. The login screen, every user's system and their Flatpaks draw with it. On other kernels, Fedora Asahi's too, none is needed, and nothing of this happens.

`desktop update` fetches it once Aurora's kernel runs. For a new host, before the first restart into that kernel:

    sudo /etc/desktop/desktop update mesa

A new one is in use after a restart. To be without it: `sudo rm -r /var/lib/desktop/mesa/*`, `sudo podman rmi localhost/mesa`, and the next login.

Nothing in a system is changed for it: `/run/mesa` is there, and variables in `/run/environment.d/mesa.conf` (`__EGL_VENDOR_LIBRARY_DIRS`, `GBM_BACKENDS_PATH`, `VK_ADD_DRIVER_FILES`) name it. So the system's own Mesa can be updated as ever. A Flatpak finds it as the GL extension `host`, in `/var/lib/flatpak/extension`. Only Mesa's list of workarounds for single programs is out of its reach. If one needs it:

    flatpak override --user --env=DRIRC_CONFIGDIR=/usr/lib/aarch64-linux-gnu/GL/host/drirc.d APPLICATION

It fits systems with glibc 2.39 or newer and the libraries of Debian 13 or newer. For another, the journal says "The Mesa of the host is not used" and why, and its own stays. Not for Alpine, which has musl, nor for namiOS, which has no version for these Macs. In NixOS, Flatpaks do not find it.

On x86_64 the image holds the Mesa of AlmaLinux 10. That is for tests only.
