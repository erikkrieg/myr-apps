{
  description = "Independent Myr sample applications";
  inputs.myr.url = "git+https://github.com/erikkrieg/myr.git?ref=codex/kitty-graphics";
  outputs = { myr, ... }:
    let
      systems = [ "aarch64-darwin" "x86_64-darwin" "aarch64-linux" "x86_64-linux" ];
      each = myr.inputs.nixpkgs.lib.genAttrs systems;
    in {
      devShells = each (system: let
        pkgs = import myr.inputs.nixpkgs { inherit system; };
      in {
        default = myr.devShells.${system}.app.overrideAttrs (old: {
          nativeBuildInputs = (old.nativeBuildInputs or []) ++ [
            pkgs.cargo-deny
            (pkgs.python3.withPackages (p: [ p.pyte p.pillow ]))
          ];
          shellHook = ''
            export CARGO_HOME="$PWD/.cargo-home"
            export CARGO_TARGET_DIR="$PWD/target"
          '';
        });
      });
    };
}
