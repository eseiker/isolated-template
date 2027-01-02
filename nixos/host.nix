# A NixOS host for the systems of the users. What a stock Fedora bootc gets as containers comes from nixpkgs here
{ config, lib, options, pkgs, ... }:
let
  program = pkgs.callPackage ./desktop.nix { };
  greeter = pkgs.callPackage ./greeter.nix { };
  base = pkgs.callPackage ./base.nix { inherit program greeter; };
  # For the two containers that have the files of `base`. /etc/set-environment: where NixOS has its programs
  nixos = exec: {
    text = ''
      [Container]
      Rootfs=${base.root}:O
      Volume=/nix/store:/nix/store:ro
      Volume=${base.top}:/run/current-system:ro
      Volume=/run/opengl-driver:/run/opengl-driver:ro
      Environment=USER=%u
      ${exec}
    '';
  };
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
  environment.systemPackages = with pkgs; [ program bootc ostree skopeo util-linux cage greeter wlr-randr xdg-dbus-proxy ];
  environment.etc = {
    "desktop/desktop" = {
      source = lib.getExe program;
      mode = "0755";
    };
    "systemd/user-generators/podman-user-generator".source =
      "${config.virtualisation.podman.package}/lib/systemd/user-generators/podman-user-generator";
    "desktop/from".text = "ghcr.io/eseiker/isolated-template";
  }
  // from "desktop" [ "bus" "greeter.css" "greeter.ui" "linux" "namios" "nixos" "session.service" ]
  // from "containers/systemd/users" [ "desktop.container" "linux.container" "live.container" "namios.container" "nixos.container" "sound.container" ]
  // {
    "containers/systemd/users/live.container.d/nixos.conf" =
      nixos "Exec=/run/init -- /bin/sh -c '. /etc/set-environment; exec /run/desktop-program manager'";
    "containers/systemd/users/sound.container.d/nixos.conf" = nixos "Environment=PATH=/run/current-system/sw/bin";
  };
  systemd.tmpfiles.rules = [
    # A new home starts with what is in here
    "d /etc/skel 0755"
    "d /run/gdm 0755"
    "d /run/gdm/dbus 0711"
    "d /var/lib/desktop 0755"
    "d /var/lib/desktop/mesa 0755"
    "d /var/lib/desktop/names 0755"
    # Where Fedora has it: the small init of the users' containers
    "L+ /usr/libexec/podman/catatonit - - - - ${pkgs.catatonit}/bin/catatonit"
  ];

  # The login screen
  services.greetd = {
    enable = true;
    settings.default_session.command = "${lib.getExe pkgs.cage} -s -- desktop screen desktop-greeter login";
  };
  # For logind: greetd does not say what kind of session it starts, and GNOME refuses a "tty"
  systemd.services.greetd = {
    environment.XDG_SESSION_TYPE = "wayland";
    serviceConfig.ExecStartPre = "/etc/desktop/desktop switch";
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
  # For the names of the systems
  fonts.packages = [ pkgs.noto-fonts-cjk-sans ];
}
