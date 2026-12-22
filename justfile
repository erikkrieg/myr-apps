set positional-arguments

@list:
    jq -r 'keys[]' tools/apps.json

run app="" *args:
    #!/usr/bin/env bash
    set -eu
    if [[ -z "$1" ]]; then
        exec just list
    fi
    dir=$(jq -er --arg name "$1" '.[$name] // error("Unknown app. Run just list.")' tools/apps.json)
    exec cargo run --locked --manifest-path "apps/$dir/Cargo.toml" -- "${@:2}"
