# NixOS as the host

The same on NixOS instead of a Fedora bootc. The users' systems are the same, and start the same way. The host gets nothing from a registry: the login screen is greetd as usual, and the containers of the live system and the sound have their files from the same nixpkgs as the host.

    inputs.isolated.url = "github:eseiker/isolated-template";
    inputs.isolated.inputs.nixpkgs.follows = "nixpkgs";

and among the modules of the machine `isolated.nixosModules.default`. Rebuild, restart, then add users as in the [README](../README.md):

    sudo desktop user NAME

`mutableUsers` may stay as it is: these users are homed's, not in the configuration.

Different from Fedora:

- Updates of the host are `nixos-rebuild`, with the input of the flake. `desktop update` is only for [`mesa`](mesa.md).
- Homes that share the free space need systemd 262.3. With an older one give a size: `sudo desktop user NAME --disk-size=100G --fs-type=ext4 --rebalance-weight=off`.
- Not there yet: GNOME's [lock screen](lock-screen.md), cockpit, fairydust, and one store for all users.

## SELinux

NixOS has none of its own. With [nixos-selinux](https://github.com/WitteShadovv/nixos-selinux), Fedora's policy for NixOS, this module adds the labels that Fedora's desktop images have and that policy does not, and the types of the [users' containers](host-root.md#what-your-desktop-can-still-reach). For an image with still others, add a file like [`labels.cil`](../nixos/labels.cil) to `security.selinux.policy.extraModules`: `desktop labels` cannot change the policy here.
