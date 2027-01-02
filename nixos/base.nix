# What the image `base` is on Fedora, for the live system and the sound, from the packages of this host: a NixOS of which only the files are used
{ pkgs, lib, program, greeter }:
let
  system = import "${pkgs.path}/nixos/lib/eval-config.nix" {
    system = null;
    modules = [{
      nixpkgs.pkgs = pkgs;
      boot.isContainer = true;
      system.stateVersion = lib.trivial.release;
      documentation.enable = false;
      services.desktopManager.gnome.enable = true;
      services.desktopManager.gnome.extraGSettingsOverrides = builtins.readFile ../containers/base/zz-live.gschema.override;
      services.desktopManager.gnome.extraGSettingsOverridePackages = [ pkgs.ibus-engines.hangul ];
      services.gnome.core-apps.enable = false;
      environment.systemPackages = [ program greeter launcher ] ++ (with pkgs; [ gnome-session nautilus ptyxis ]);
      environment.etc."xdg/autostart/desktop-greeter.desktop".source = ../containers/base/autostart.desktop;
      programs.firefox = { enable = true; inherit (lib.importJSON ../containers/base/policies.json) policies; };
      i18n.inputMethod = { enable = true; type = "ibus"; ibus.engines = [ pkgs.ibus-engines.hangul ]; };
      fonts.packages = [ pkgs.noto-fonts-cjk-sans ];
      services.pipewire = { enable = true; alsa.enable = true; pulse.enable = true; };
    }];
  };
  inherit (system) config;
  launcher = pkgs.runCommand "launcher" { } "install -D ${../containers/base/desktop-greeter.desktop} $out/share/applications/desktop-greeter.desktop";
in
{
  top = config.system.build.toplevel;
  # What podman mounts on has to be there: nobody can make it in the store
  root = pkgs.runCommand "base" { } ''
    mkdir -p $out/{bin,dev,home,nix/store,proc,run,sys,tmp,usr/bin,usr/lib/systemd,usr/share,var/log/journal}
    cp -r --no-dereference ${config.system.build.etc}/etc $out/etc
    chmod -R u+w $out/etc
    cd $out/etc
    mkdir -p desktop
    for file in passwd group machine-id desktop/desktop; do rm -f $file; touch $file; done
    ln -sf /run/systemd/resolve/stub-resolv.conf resolv.conf
    ln -s ${lib.getExe pkgs.bash} $out/bin/bash
    ln -s bash $out/bin/sh
    ln -s ${pkgs.coreutils}/bin/env $out/usr/bin/env
    ln -s ${config.systemd.package}/lib/systemd/systemd $out/usr/lib/systemd/systemd
    ln -s ${pkgs.gnome-session.sessions}/share/wayland-sessions $out/usr/share/wayland-sessions
  '';
}
