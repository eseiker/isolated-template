# Yours. After a change: sudo nixos-rebuild switch
{ ... }:
{
  imports = [ ./desktop.nix ];
  programs.sway.enable = true;
  system.stateVersion = "26.11";
}
