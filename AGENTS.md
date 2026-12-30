# excerpt

`README.md` says what the tool does and how to install it, and `excerpt --help` prints the grammar of its commands. This file states only what is specific to this repository.

## Running things

`just check` is the gate and must stay green, and CI runs the same recipe. It takes `claude` from the `PATH` and everything else from the flake, whose shell a recipe enters by itself where it needs it. `just format` writes the format that the gate checks, and `just run <arguments>` runs the program from the tree. Nix reads only files that git tracks, so `git add` a new file before running the gate. The package that Nix installs is built from the files `flake.nix` lists, `Cargo.toml`, `Cargo.lock`, and `crates`, so a file the build reads from anywhere else joins that list.

The gate compiles for the host's target alone. Code under `cfg(target_env = "musl")`, where the program takes mimalloc as its allocator, is linted and tested only by the `musl` job in CI. The grammars are C, so every build needs a C compiler, which the flake carries.

To try the plugin with a program from the tree, run `cargo build` in the flake's shell, then `PATH="$PWD/target/debug:$PATH" claude --plugin-dir claude-code/excerpt`.

`just bench` runs the benchmarks in `crates/excerpt/benches/` and `crates/excerpt-cli/benches/`. They stand outside the gate because timings vary between runs, though the gate still lints them. Each case checks the outcome it declares before it is timed. `outline.rs` times parsing in process and counts throughput in lines, so linear work holds its lines per second as a file grows. `process.rs` starts the built program against a generated tree, so its timings include starting the process and walking the directory. To compare a change, record `just bench -- --save-baseline before` on the parent commit and run `just bench -- --baseline before` on the change.

`just profile <bench> <filter>` records the cases the filter matches under samply, and `just profile-view <bench>` opens the recording in the browser. Both enter the flake's `profile` shell, the only one that holds samply. On Linux samply needs `kernel.perf_event_paranoid` at 1 or lower, and on a machine with many CPUs `kernel.perf_event_mlock_kb` at 1028 or more.

`just measure <measure> --since <instant>` counts what the guard did in this machine's Claude Code transcripts, and `just measure --help` lists the measures. It reads them through `claude-code-transcript`, a git dependency pinned to a release tag. Moving the pin changes the tag in the root `Cargo.toml` and the hash under `outputHashes` in `flake.nix`. The first package build after the move fails and prints the hash to set.

## The layers

Each layer knows only the one below it. A new decision goes into the library, with a test.

| Layer | Where | What it does | What it may not do |
| --- | --- | --- | --- |
| Plugin | `claude-code/excerpt/` | Brings the program to the agent: a skill that says when to use it, and hooks that run it. | Repeat a decision the library makes. |
| Program | `crates/excerpt-cli/` | Reads the arguments, walks directories, reads files and a hook's input under size bounds, prints what the library worded, and exits. | Decide what an item or a use is, what to print of the matches, or which call is blocked. |
| Library | `crates/excerpt/` | Finds items and uses in a file's text, reads names and places such as `PATH:LINE`, chooses and words what is printed, and judges a call. It takes values and returns values. | Read a file, print, or look at the environment, which the compiler refuses. Pick an exit code. |

The library's `report` words every message except those about the arguments, about files found or not read, and about a hook's input. The program words these, in `grammar`, `file_message`, and `hook`. How the guard judges a command and what it replaces stands in `crates/excerpt/src/guard/AGENTS.md`.

`crates/excerpt-measure/`, the program behind `just measure`, is neither released nor installed. It is split the same way, though only habit keeps its library from files. Its verdicts come from excerpt's library in the same tree, so a figure and the guard it measures are one commit. It can't use the program's grammar, so its `uses_arguments` reads the words of a recorded `excerpt uses` call by the same rules, and a change to those arguments is made in both. A test, `crates/excerpt-cli/src/cli/tests/measured_uses.rs`, holds the two equal.

### Items and names

An item's lines run from the first comment or attribute directly above it, with no blank line between, to its last line. A comment trailing code on its own first line and a `//!` module doc belong to no item.

Every word of an item's qualified name is text of its file, which lets `show` skip parsing a file that lacks a word of the name. Code that names an item with text the file does not hold breaks this, so a new way of naming items adds a row to the cases in `crates/excerpt/src/query/tests.rs`.

### Ending a run

Every way a run ends stands in the program's `Exit` with its code. clap never ends the process, because its own code for a mistake is 2.

### Crashing on a mistake of our own

The lints deny `unwrap`, `expect`, `panic!`, indexing, slicing, `as` casts, and unchecked arithmetic. A programmer error crashes through `assert!` or `unreachable!` with a message, arithmetic goes through `checked_*` with a `let ... else { unreachable!(..) }`, and slicing through `.get(..)`.

## Talking to Claude Code

What each hook reads, answers, and does when it fails stands in `crates/excerpt-cli/src/hook/AGENTS.md`, with the documentation it rests on.

- Exit code 2 means only that `excerpt guard` blocks the call, because Claude Code reads that code from a hook as an order to block. Wrong arguments exit with 64, so a block always comes from a program that meant it.
- The program goes on accepting `excerpt guard` and `excerpt brief`, and what the plugin of the previous release sends them. The two don't arrive on a machine together, and an open session keeps its old plugin.

## Tests

A test is a function named `when_<operation>_then_<result>` in a module named `given_<input>`. It asserts on a returned value, a refusal's reason, or what the program printed. The tests of `report` read messages, because a message is what that module produces. The tests of `item` state a whole outline per case, so an item found or lost by mistake fails the case.

Each module's own tests stand beside it in a `tests.rs`. The rest:

- `crates/excerpt-cli/tests/cli.rs` runs the built program over real files, and `crates/excerpt-measure/tests/cli.rs` runs the measures over a made-up set of transcripts.
- `crates/excerpt-cli/src/tests.rs` checks that an answer that can't be written is never lost in silence.
- `crates/excerpt-cli/tests/plugin.rs` holds the plugin's version and description to the workspace and runs each hook, which has to end within its `timeout`.
- `crates/excerpt-cli/tests/documents.rs` holds the README's exit table equal to the help's, and what the README says of a few commands to the guard's verdicts.
- `crates/excerpt-cli/src/cli/tests/documents.rs` parses every `excerpt` command that opens a line in a code block of the README or the skill, and every one the help, the subagents' briefing, and the guard's refusals show.
- `crates/excerpt-cli/src/cli/tests/measured_uses.rs` gives every list of up to four words to `excerpt uses` and to the measures' reading of it, its words holding each flag the program takes, and wants one answer from both. The program's crate depends on the measures' for this test alone.
- The Rust in `README.md` runs as a test of the library, so a block there that is not Rust names its language.

No test holds the rest of what those documents say, so read them again when what they describe changes.

The guard's verdict was checked against every Bash command in this machine's Claude Code transcripts. When `guard` changes, rerun that check rather than trusting the unit tests alone: feed each command through `excerpt guard` as hook JSON and read what it blocks and what it rewrites. `just measure replay --since <instant>` counts both over the calls since that instant.

The README's measured problem comes from the same transcripts: every Bash call joined to its result, counting `sed -n A,Bp` range reads, `grep -n` calls followed directly by a `sed -n` call, and range reads of a file read within the three calls before. Redo the count when the README's numbers are touched.

## Releases

Raise the version in the root `Cargo.toml` and in `claude-code/excerpt/.claude-plugin/plugin.json` together, and run `just run --version` so that `Cargo.lock` follows. Merging a raised version to `main` releases it, so merge one only once the user has said so.

A release waits for the checks and the `musl` job, then carries a ready-built program for each of the two Linux processors. The archives are named by target alone, which `install.sh` depends on.
