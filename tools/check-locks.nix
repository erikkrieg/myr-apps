let
  flake = builtins.fromJSON (builtins.readFile ../flake.lock);
  root = flake.nodes.${flake.root};
  input = flake.nodes.${root.inputs.myr}.locked;
  cargo = builtins.fromTOML (builtins.readFile ../Cargo.lock);
  url = "https://github.com/erikkrieg/myr.git";
  expected = "git+${url}?branch=main#${input.rev}";
  # Local apps also have myr- names, but no Cargo source.
  fromMyr = pkg: pkg.name == "myr" || (pkg ? source && builtins.match "myr-.*" pkg.name != null);
  framework = builtins.filter fromMyr cargo.package;
in
if input.type != "git" || input.url != url || input.ref != "main" || builtins.match "[0-9a-f]{40}" input.rev == null then
  throw "Expected a locked revision of Myr main in flake.lock"
else if !(builtins.any (pkg: pkg.name == "myr") framework)
     || !(builtins.all (pkg: (pkg.source or "") == expected) framework) then
  throw "Cargo.lock and flake.lock must pin the same Myr revision. See docs/release-policy.md"
else
  input.rev
