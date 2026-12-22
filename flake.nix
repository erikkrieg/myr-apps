{
  description = "Independent Myr sample applications";
  inputs.myr.url = "git+https://github.com/erikkrieg/myr.git?ref=main";
  outputs = { self, myr, ... }:
    let
      inherit (myr.inputs) crane nixpkgs rust-overlay;
      inherit (nixpkgs) lib;
      systems = [ "aarch64-darwin" "x86_64-darwin" "aarch64-linux" "x86_64-linux" ];
      each = lib.genAttrs (lib.intersectLists systems lib.systems.flakeExposed);
      projects = lib.importJSON ./tools/apps.json;
      sourceFor = root: manifest: let
        local = builtins.filter (dep: builtins.isAttrs dep && dep ? path)
          (lib.attrValues manifest.dependencies);
      in lib.fileset.toSource {
        root = ./.;
        fileset = lib.fileset.unions (
          [ ./.cargo/config.toml ]
          ++ map (file: root + "/${file}") [ "Cargo.toml" "Cargo.lock" "src" ]
          ++ map (file: lib.fileset.maybeMissing (root + "/${file}")) [ "build.rs" "demo" "examples" ]
          ++ lib.optional (local != []) ./crates/Cargo.toml
          ++ map (dep: root + "/${dep.path}") local
        );
      };
    in {
      packages = each (system: let
        pkgs = import nixpkgs { inherit system; overlays = [ rust-overlay.overlays.default ]; };
        toolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
        craneLib = (crane.mkLib pkgs).overrideToolchain toolchain;
        buildApp = name: dir: let
          root = ./apps + "/${dir}";
          manifest = lib.importTOML (root + "/Cargo.toml");
        in craneLib.buildPackage {
          pname = name;
          inherit (manifest.package) version;
          src = sourceFor root manifest;
          postUnpack = ''sourceRoot="$sourceRoot/apps/${dir}"'';
          cargoVendorDir = craneLib.vendorCargoDeps { cargoLock = root + "/Cargo.lock"; };
          cargoArtifacts = null;
          cargoExtraArgs = "--locked --offline";
          cargoBuildExtraArgs = "--bin ${name}";
          CARGO_PROFILE = "release";
          CARGO_BUILD_JOBS = 2;
          RUST_TEST_THREADS = 2;
          strictDeps = true;
        };
        binaries = lib.mapAttrs buildApp projects;
      in binaries // {
        default = pkgs.symlinkJoin {
          name = "myr-apps";
          paths = lib.attrValues binaries;
        };
      });
      apps = each (system: lib.mapAttrs (name: _: {
        type = "app";
        program = "${self.packages.${system}.${name}}/bin/${name}";
        meta.description = "Run the release build of ${name}";
      }) projects);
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
