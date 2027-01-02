# Yours. After a change: sudo nixos-rebuild switch
{ pkgs, ... }:
{
  imports = [ ./desktop.nix ];
  DESKTOP
  system.stateVersion = "26.11";
}
