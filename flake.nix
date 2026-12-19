{
  description = "Independent Myr sample applications";
  inputs.myr.url = "git+https://github.com/erikkrieg/myr.git?ref=main";
  outputs = { self, myr, ... }:
    let
      inherit (myr.inputs) crane nixpkgs rust-overlay;
      inherit (nixpkgs) lib;
      systems = [ "aarch64-darwin" "x86_64-darwin" "aarch64-linux" "x86_64-linux" ];
      each = lib.genAttrs (lib.intersectLists systems lib.systems.flakeExposed);
      manifest = lib.importTOML ./Cargo.toml;
      memberName = path: (lib.importTOML ./${path}/Cargo.toml).package.name;
      appNames = [ manifest.package.name ] ++ map memberName manifest.workspace.members;
    in {
      packages = each (system: let
        pkgs = import nixpkgs { inherit system; overlays = [ rust-overlay.overlays.default ]; };
        toolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
        craneLib = (crane.mkLib pkgs).overrideToolchain toolchain;
      in {
        default = craneLib.buildPackage {
          pname = "myr-apps";
          inherit (manifest.package) version;
          src = lib.fileset.toSource {
            root = ./.;
            fileset = lib.fileset.unions [
              ./Cargo.toml ./Cargo.lock ./.cargo/config.toml ./src ./apps
            ];
          };
          cargoArtifacts = null;
          cargoExtraArgs = "--locked --offline --workspace";
          cargoBuildExtraArgs = "--bins";
          CARGO_PROFILE = "release";
          CARGO_BUILD_JOBS = 2;
          RUST_TEST_THREADS = 2;
          strictDeps = true;
        };
      });
      apps = each (system: lib.genAttrs appNames (name: {
        type = "app";
        program = "${self.packages.${system}.default}/bin/${name}";
        meta.description = "Run the release build of ${name}";
      }));
      devShells = each (system: let
        pkgs = import nixpkgs { inherit system; };
        app = myr.devShells.${system}.app.overrideAttrs (old: {
          nativeBuildInputs = old.nativeBuildInputs ++ [ pkgs.jq pkgs.just ];
          shellHook = ''
            export CARGO_HOME="$PWD/.cargo-home"
            export CARGO_TARGET_DIR="$PWD/target"
          '';
        });
      in {
        default = app;
        checks = app.overrideAttrs (old: {
          nativeBuildInputs = old.nativeBuildInputs ++ [ pkgs.cargo-deny pkgs.rumdl ];
        });
      });
    };
}
