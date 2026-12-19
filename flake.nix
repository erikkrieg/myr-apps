{
  description = "Independent Myr sample applications";
  inputs.myr.url = "git+https://github.com/erikkrieg/myr.git?ref=main";
  outputs = { myr, ... }:
    let
      systems = [ "aarch64-darwin" "x86_64-darwin" "aarch64-linux" "x86_64-linux" ];
      each = myr.inputs.nixpkgs.lib.genAttrs systems;
    in {
      devShells = each (system: let
        pkgs = import myr.inputs.nixpkgs { inherit system; };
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
