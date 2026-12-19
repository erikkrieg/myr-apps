set positional-arguments

@list:
    cargo metadata --locked --no-deps --format-version 1 | \
        jq -er '[.packages[] | select(any(.targets[]; .kind == ["bin"])) | .name] | sort[]'

run app="" *args:
    #!/usr/bin/env bash
    if [[ -z "$1" ]]; then
        exec just list
    fi
    exec cargo run --locked -p "$1" -- "${@:2}"
