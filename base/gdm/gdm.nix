# / of the container: GDM, and NixOS' PAM rules with systemd-homed
{ pkgs ? import (fetchTarball "https://channels.nixos.org/nixos-26.11/nixexprs.tar.xz") { } }:
let
  nixos = (pkgs.nixos {
    system.stateVersion = "26.11";
    services.homed.enable = true;
  }).config;
  flush = pkgs.runCommandCC "gdm-flush" { hardeningDisable = [ "bindnow" ]; } "mkdir -p $out/lib; cc -shared -fPIC ${./gdm-flush.c} -o $out/lib/gdm-flush.so";
  file = path: text: pkgs.lib.hiPrio (pkgs.writeTextDir path text);
in pkgs.buildEnv {
  name = "gdm";
  paths = [
    pkgs.gdm pkgs.bash pkgs.coreutils flush
    (file "etc/pam.d/gdm-password" nixos.security.pam.services.login.text)
    (file "etc/gdm/custom.conf" "[daemon]\nShowLocalGreeter=false\n")
    (file "etc/passwd" "root:x:0:0::/:/bin/sh\ngdm:x:42:42::/var/lib/gdm:/bin/false\n")
    (file "etc/group" "root:x:0:\ngdm:x:42:\n")
    (file "etc/nsswitch.conf" "passwd: files systemd\ngroup: files systemd\nshadow: files systemd\n")
    # For NSS
    (pkgs.linkFarm "nss" { "lib/libnss_systemd.so.2" = "${nixos.systemd.package}/lib/libnss_systemd.so.2"; })
    # Without any session GDM does not check a password
    (file "share/wayland-sessions/none.desktop" "[Desktop Entry]\nName=None\nExec=false\n")
  ];
  ignoreCollisions = true;
}
