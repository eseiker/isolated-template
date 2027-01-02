# The program. Static, as it also runs in the systems of the users
{ pkgsStatic, lib }:
pkgsStatic.rustPlatform.buildRustPackage {
  pname = "desktop";
  version = "0.1.0";
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [ ../Cargo.toml ../Cargo.lock ../src ];
  };
  doCheck = false; # CI runs the tests, one wants the ID of a machine
  cargoLock.lockFile = ../Cargo.lock;
  meta.mainProgram = "desktop";
}
