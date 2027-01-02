# The program of the login screen
{ rustPlatform, lib, pkg-config, gtk4, wrapGAppsHook4 }:
rustPlatform.buildRustPackage {
  pname = "desktop-greeter";
  version = "0.1.0";
  src = lib.fileset.toSource {
    root = ../greeter;
    fileset = lib.fileset.unions [ ../greeter/Cargo.toml ../greeter/Cargo.lock ../greeter/src ];
  };
  cargoLock.lockFile = ../greeter/Cargo.lock;
  nativeBuildInputs = [ pkg-config wrapGAppsHook4 ];
  buildInputs = [ gtk4 ];
  meta.mainProgram = "desktop-greeter";
}
