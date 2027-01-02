# Your NixOS as a desktop of this machine: imported by your configuration.nix. NAME and UID are you
{ config, lib, pkgs, ... }:
let
  host = "/run/outside"; # what the host gives: its system bus behind a filter, its logins, what checks passwords
  mask = names: lib.genAttrs names (_: { enable = lib.mkForce false; });
  # What the Mesa of the host needs, where it looks for it. For a machine that has one: docs/mesa.md
  needs = pkgs.buildEnv {
    name = "mesa-needs";
    pathsToLink = [ "/lib" ];
    paths = map lib.getLib (with pkgs; [ stdenv.cc.cc elfutils expat libdrm libffi libgbm ncurses udev wayland xz zlib zstd xorg.libX11 xorg.libXext xorg.libxcb ]);
  };
  sessions = toString (map (package: "${package}/share/wayland-sessions") config.services.displayManager.sessionPackages);
  off = { unitConfig.ConditionVirtualization = "!container"; };
in
{
  boot.isContainer = true;
  boot.isNspawnContainer = true; # /proc, /dev and /run are mounted already

  # You, as on the host. Your password is not in here, so sudo cannot ask for it
  users.users.NAME = { isNormalUser = true; uid = UID; group = "NAME"; extraGroups = [ "wheel" ]; linger = true; };
  users.groups.NAME.gid = UID;
  security.sudo.wheelNeedsPassword = false;

  # The network is the host's
  networking = { useDHCP = false; firewall.enable = false; resolvconf.enable = false; networkmanager.enable = false; };
  environment.etc."resolv.conf".source = "${host}/systemd/resolve/stub-resolv.conf";

  # Your systemd --user and all in it take the login, the screen and the passwords from the host. The rest of the system has a bus and logins of its own
  systemd.services = {
    "user@UID" = {
      overrideStrategy = "asDropin";
      restartIfChanged = false;
      environment.DBUS_SYSTEM_BUS_ADDRESS = "unix:path=${host}/bus";
      serviceConfig.BindReadOnlyPaths = [
        "${host}/systemd/seats:/run/systemd/seats"
        "${host}/systemd/sessions:/run/systemd/sessions"
        "${host}/systemd/users:/run/systemd/users"
        "${host}/systemd/userdb:/run/systemd/userdb"
        "${host}/udev:/run/udev"
        "${host}/polkit:/run/polkit"
      ];
      # The login ends with it
      unitConfig = { SuccessAction = "exit"; FailureAction = "exit"; };
    };
  } // mask [ "console-getty" "systemd-machine-id-commit" "systemd-homed" "systemd-homed-activate" "systemd-homed-firstboot" ];

  # The desktop: the first session that your configuration has for login screens. When it ends, your systemd --user does
  systemd.user.services.session = {
    wantedBy = [ "default.target" ];
    restartIfChanged = false;
    unitConfig = { ConditionUser = "NAME"; SuccessAction = "exit"; FailureAction = "exit"; };
    environment.LIBSEAT_BACKEND = "logind"; # the one of the host. Without it an error there would be hidden behind another try, which cannot work in here
    serviceConfig = { EnvironmentFile = "${host}/login/env"; ExecStart = "${pkgs.runtimeShell} -lc 'exec /run/desktop-program session ${sessions}'"; };
  };

  # The drivers of the screen, which the modules of GNOME and KDE leave to those of a login screen
  hardware.graphics.enable = true;

  # The sound too is the host's: of PipeWire, only what programs need to reach it
  services.pipewire = { enable = true; alsa.enable = true; pulse.enable = true; };
  systemd.user.sockets = { pipewire = off; pipewire-pulse = off; };
  systemd.user.services.pipewire = off;
  systemd.user.services.pipewire-pulse = off;
  systemd.user.services.wireplumber = off;
  systemd.user.tmpfiles.rules = [
    "L+ %t/pipewire-0 - - - - ${host}/sound/pipewire-0"
    "d %t/pulse 0700"
    "L+ %t/pulse/native - - - - ${host}/sound/pulse/native"
  ];

  systemd.tmpfiles.rules = [
    "L+ /run/mesa-needs - - - - ${needs}/lib"
    "L+ /run/environment.d/mesa.conf - - - - /run/mesa/env"
  ];

  # The lock screen asks the homed of the host: only its PAM module is used in here
  services.homed.enable = true;
  services.userdbd.silenceHighSystemUsers = true;
}
