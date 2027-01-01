# A NixOS host for the systems of the users. What a stock Fedora bootc gets as containers comes from nixpkgs here
{ config, lib, options, pkgs, ... }:
let
  program = pkgs.callPackage ./desktop.nix { };
  # One file each, so that /etc/desktop stays a directory for more
  from = directory: names: lib.genAttrs (map (name: "${directory}/${name}") names) (name: { source = ../etc + "/${name}"; });
in
{
  # selinux is github:WitteShadovv/nixos-selinux. Labels in Fedora's images that its policy does not know: then a user could not install them
  security = {
    polkit.enable = true;
    polkit.extraConfig = builtins.readFile ../etc/polkit-1/rules.d/zz-ask-each-time.rules;
  } // lib.optionalAttrs (options.security ? selinux) {
    selinux.policy.extraModules = [ ./labels.cil ../etc/desktop/desktop-container.cil ./bus.cil ];
  };

  # The homes
  services.homed.enable = true;
  services.homed.promptOnFirstBoot = lib.mkDefault false;
  systemd.services."user@" = {
    overrideStrategy = "asDropin";
    # podman, and what it needs with setuid
    environment.PATH = lib.mkForce "/run/wrappers/bin:/run/current-system/sw/bin";
    # As etc/systemd/system/user@.service.d/desktop.conf
    serviceConfig = {
      TimeoutStartSec = "15min";
      ExecStartPre = "-+/etc/desktop/desktop mount %i";
      ExecStopPost = "-+/etc/desktop/desktop unmount %i";
    };
  };

  # The systems in them
  virtualisation.podman.enable = true;
  environment.systemPackages = with pkgs; [ program bootc ostree util-linux cage zenity xdg-dbus-proxy ];
  environment.etc = {
    "desktop/desktop" = {
      source = lib.getExe program;
      mode = "0755";
    };
    "systemd/user-generators/podman-user-generator".source =
      "${config.virtualisation.podman.package}/lib/systemd/user-generators/podman-user-generator";
    "desktop/from".text = "ghcr.io/eseiker/isolated-template";
    "greetd/environments".text = "desktop login\ndesktop choose\n";
  }
  // from "desktop" [ "bus" "linux" "namios" "nixos" "session.service" "systems" ]
  // from "containers/systemd/users" [ "desktop.container" "linux.container" "namios.container" "nixos.container" "sound.container" ];
  systemd.tmpfiles.rules = [
    # A new home starts with what is in here
    "d /etc/skel 0755"
    "d /run/gdm 0755"
    "d /run/gdm/dbus 0711"
    "d /var/lib/desktop 0755"
    "d /var/lib/desktop/mesa 0755"
    # Where Fedora has it: the small init of the users' containers
    "L+ /usr/libexec/podman/catatonit - - - - ${pkgs.catatonit}/bin/catatonit"
  ];

  # The login screen
  services.greetd = {
    enable = true;
    settings.default_session.command = "${lib.getExe pkgs.cage} -s -- ${lib.getExe pkgs.gtkgreet}";
  };
  # For logind: gtkgreet does not say what kind of session it starts, and GNOME refuses a "tty"
  systemd.services.greetd = {
    environment.XDG_SESSION_TYPE = "wayland";
    serviceConfig.ExecStartPre = "/etc/desktop/desktop switch";
  };

  # PipeWire for the desktops. A new one starts with the next restart
  systemd.services.desktop-update = {
    wants = [ "network-online.target" ];
    after = [ "network-online.target" ];
    path = [ config.virtualisation.podman.package pkgs.gnutar ];
    startAt = "weekly";
    wantedBy = [ "multi-user.target" ];
    serviceConfig = {
      Type = "oneshot";
      ExecStart = "/etc/desktop/desktop update sound";
      Restart = "on-failure";
      RestartSec = "10min";
    };
  };

  # NixOS writes these files anew at each switch, without the users of homed
  system.activationScripts.desktopKeepIds.text = ''
    mkdir -p /var/lib/desktop
    for file in subuid subgid; do
      [ ! -e /etc/$file ] || cat /etc/$file >> /var/lib/desktop/$file
    done
  '';
  system.activationScripts.users.deps = [ "desktopKeepIds" ];
  system.activationScripts.desktopIds = lib.stringAfter [ "users" ] ''
    for file in subuid subgid; do
      [ -e /var/lib/desktop/$file ] || continue
      sort -u /var/lib/desktop/$file | while IFS=: read -r name first count; do
        [ ! -e "/var/lib/systemd/home/$name.identity" ] || grep -q "^$name:" /etc/$file || echo "$name:$first:$count" >> /etc/$file
      done
      grep -v '^$' /etc/$file | sort -u > /var/lib/desktop/$file
    done
  '';
  # As in Fedora's images: their DNS is that of the host
  services.resolved.enable = true;
  systemd.defaultUnit = lib.mkDefault "graphical.target";
  hardware.graphics.enable = true;
  fonts.enableDefaultPackages = lib.mkDefault true;
}
