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
      members = [ ./. ] ++ map (path: ./. + "/${path}") manifest.workspace.members;
      libraries = builtins.filter (dir: lib.hasPrefix "${toString ./crates}/" (toString dir)) members;
      apps = lib.subtractLists libraries members;
      librariesFor = root: let
        deps = (lib.importTOML (root + "/Cargo.toml")).dependencies;
      in builtins.filter (dir: builtins.hasAttr (lib.importTOML (dir + "/Cargo.toml")).package.name deps) libraries;
      projects = lib.listToAttrs (map (root: {
        name = (lib.importTOML (root + "/Cargo.toml")).package.name;
        value = root;
      }) apps);
      sourceFor = root: lib.fileset.toSource {
        root = ./.;
        fileset = lib.fileset.unions (
          [ ./Cargo.lock ./.cargo/config.toml (root + "/src") ]
          ++ map (dir: dir + "/Cargo.toml") members
          ++ map (file: lib.fileset.maybeMissing (root + "/${file}")) [
            "build.rs" "demo" "examples"
          ]
          ++ librariesFor root
          ++ lib.optional (root == ./.) ./apps/monitor/examples
        );
      };
    in {
      packages = each (system: let
        pkgs = import nixpkgs { inherit system; overlays = [ rust-overlay.overlays.default ]; };
        toolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
        craneLib = (crane.mkLib pkgs).overrideToolchain toolchain;
        buildApp = name: root: craneLib.buildPackage {
          pname = name;
          inherit (manifest.package) version;
          src = sourceFor root;
          # Cargo discovers targets for every workspace member, even with -p.
          # Give omitted members a target without importing their sources.
          postPatch = ''
            for manifest in Cargo.toml apps/*/Cargo.toml; do
              dir="$(dirname "$manifest")/src"
              if [[ ! -d "$dir" ]]; then
                mkdir -p "$dir"
                touch "$dir/main.rs"
              fi
            done
            for manifest in crates/*/Cargo.toml; do
              dir="$(dirname "$manifest")/src"
              if [[ ! -d "$dir" ]]; then
                mkdir -p "$dir"
                touch "$dir/lib.rs"
              fi
            done
          '';
          cargoArtifacts = null;
          cargoExtraArgs = "--locked --offline -p ${name}";
          cargoBuildExtraArgs = "--bin ${name}";
          CARGO_PROFILE = "release";
          CARGO_BUILD_JOBS = 2;
          RUST_TEST_THREADS = 2;
          strictDeps = true;
        };
        binaries = lib.mapAttrs buildApp projects;
      in binaries // {
        default = pkgs.symlinkJoin {
          name = "myr-apps-${manifest.package.version}";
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
