# Your store has only what the one of the host lacks. The daemon knows it, by daemon.conf; everybody else asks the daemon, root too
{
  nix.settings.store = "daemon";
  environment.etc."nix/daemon.conf".source = ./daemon.conf;
  systemd.services.nix-daemon.environment.NIX_USER_CONF_FILES = "/etc/nix/daemon.conf";
}
