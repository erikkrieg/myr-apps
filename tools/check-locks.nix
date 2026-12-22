let
  flake = builtins.fromJSON (builtins.readFile ../flake.lock);
  root = flake.nodes.${flake.root};
  input = flake.nodes.${root.inputs.myr}.locked;
  projects = builtins.fromJSON (builtins.readFile ./apps.json);
  dirs = builtins.filter (dir: builtins.pathExists (../apps + "/${dir}/Cargo.toml"))
    (builtins.attrNames (builtins.readDir ../apps));
  url = "https://github.com/erikkrieg/myr.git";
  expected = "git+${url}?branch=main#${input.rev}";
  # Local apps also have myr- names, but no Cargo source.
  fromMyr = pkg: pkg.name == "myr" || (pkg ? source && builtins.match "myr-.*" pkg.name != null);
  checkLock = dir: let
    lock = builtins.fromTOML (builtins.readFile (dir + "/Cargo.lock"));
    framework = builtins.filter fromMyr lock.package;
  in if builtins.any (pkg: pkg.name == "myr") framework
        && builtins.all (pkg: (pkg.source or "") == expected) framework then true
     else throw "${toString dir}/Cargo.lock disagrees with flake.lock. See docs/release-policy.md";
  checkApp = dir: let
    root = ../apps + "/${dir}";
    manifest = builtins.fromTOML (builtins.readFile (root + "/Cargo.toml"));
  in if !(manifest ? workspace) || (projects.${manifest.package.name} or null) != dir then
       throw "Expected an independent workspace registered in tools/apps.json for apps/${dir}"
     else checkLock root;
in
if input.type != "git" || input.url != url || input.ref != "main" || builtins.match "[0-9a-f]{40}" input.rev == null then
  throw "Expected a locked revision of Myr main in flake.lock"
else if builtins.sort builtins.lessThan (builtins.attrValues projects) != dirs then
  throw "tools/apps.json must list each app directory exactly once"
else
  builtins.deepSeq (map checkApp dirs ++ [ (checkLock ../crates) ]) input.rev
