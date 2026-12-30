set positional-arguments

tool := "excerpt"
in_shell := if env("TOOL_SHELL", "") == tool { "" } else { "nix develop --command" }
in_profile_shell := "nix develop .#profile --command"
profile_seconds := "5"
malloc_tunables := "glibc.malloc.mmap_threshold=33554432:glibc.malloc.trim_threshold=268435456"

# Run every check, as CI does.
check: check-rust check-plugin check-package

# Check the format, the lints, and the tests.
check-rust:
    {{in_shell}} cargo fmt --all --check
    {{in_shell}} cargo clippy --locked --all-targets -- -D warnings
    {{in_shell}} cargo test --locked

# Validate the marketplace and the plugin, with the `claude` on PATH.
check-plugin:
    claude plugin validate --strict .
    claude plugin validate --strict claude-code/{{tool}}

# Build the package that Nix installs, and run it.
check-package:
    nix run . -- --version

# Run the binary from the tree.
run *ARGS:
    @{{in_shell}} cargo run --quiet -- "$@"

# Write the format that the gate checks.
format:
    {{in_shell}} cargo fmt --all

# Count what the guard did in this machine's transcripts: `just measure refusals --since 2026-10-18T01:16:32Z`.
measure *ARGS:
    @{{in_shell}} cargo run --quiet --release --package excerpt-measure -- "$@"

# Time the benchmarks: `just bench -- --save-baseline before`.
bench *ARGS:
    @{{in_shell}} env "GLIBC_TUNABLES={{malloc_tunables}}" cargo bench --locked "$@"

# Record where the time of one benchmark goes: `just profile outline rust/40002`.
profile BENCH FILTER:
    {{in_profile_shell}} env "GLIBC_TUNABLES={{malloc_tunables}}" cargo bench --locked --profile profiling --bench "$1" --config "target.'cfg(all())'.runner = ['samply', 'record', '--save-only', '--output', '{{justfile_directory()}}/target/profiling/$1.json', '--']" -- --profile-time {{profile_seconds}} "$2"

# Open the last recording of a benchmark in the browser.
profile-view BENCH:
    {{in_profile_shell}} samply load "target/profiling/$1.json"
