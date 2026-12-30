# excerpt

Prints Rust and TypeScript code by item: a file's outline, one item whole, or each use of a name.

Coding agents read code from Bash in two steps: `grep -n` to find the line a function starts on, then `sed -n 330,478p` to print a range they guess. The guess misses both ways. A range that stops short cuts the function off and costs another read, and a range that runs long fills the context with code nobody asked for. In my personal homelab server's Claude Code sessions through 2026-10-10, agents printed 2,846 line ranges with `sed -n`, 1,108 of them from Rust files; 1,170 times a `grep -n` call was followed directly by a `sed -n` call, and 200 range reads re-read a file within three calls of the last, starting inside or just past the range before.

excerpt reads by item instead. It parses the code with [tree-sitter](https://tree-sitter.github.io) and answers in one call what a file or directory declares, what one item says, from the first doc comment above it to its last line, or where a name is used. A Claude Code plugin in this repository adds a skill that teaches agents the commands, a hook that replaces or blocks reads by line range, a hook that tells each subagent how to read code by item, and a check that the program is there.

## Use

`outline` lists every item in a file, or in each source file under a directory, with the lines it spans:

```bash
excerpt outline src/plan
```

```text
src/plan/mod.rs
  94-165 fn plan
  240-300 impl Cursor
    251-260 fn Cursor::new
```

`show` prints one item whole, by its name:

```bash
excerpt show Cursor::new src/plan
```

```text
src/plan/mod.rs:251-260 fn Cursor::new
   251	    /// Makes a cursor at the start of the text.
   252	    pub fn new(text: &'t str) -> Self {
   ...
```

A compiler error or a stack trace names a line rather than an item. `show` takes that place where a name goes and prints the innermost item holding the line, so no read guesses at the lines around it:

```bash
excerpt show src/plan/mod.rs:252
```

`PATH:LINE:COLUMN` is taken as well, the column ignored. A line no item holds, such as an import, is refused.

A range of lines, what a `sed -n` read asks for, prints each item holding one of them:

```bash
excerpt show src/plan/mod.rs:240-300
```

`PATH:FIRST-` runs to the file's end, and `PATH:-COUNT` takes its last lines. Each item is printed whole, so a range cuts no function off, up to 20 items and 1,000 lines. An item with members, such as a class or an impl, is printed whole where the range covers it; elsewhere the members the range reaches are printed instead. After the items, `show` names what it left out: such a class where the range holds lines of its own, outside its members, the items past the bounds, and the lines no item holds, such as imports.

`uses` replaces `grep -n NAME` followed by a read near each hit. It prints every line that uses the name, numbered, beneath the innermost item holding it, so each hit arrives with the item it sits in:

```bash
excerpt uses Cursor::new src
```

```text
src/plan/mod.rs:94-165 fn plan
   120	    let cursor = Cursor::new(text);
src/plan/mod.rs:400-412 fn given_text::when_read_then_the_cursor_starts_at_line_1
   402	        let cursor = Cursor::new("a");
(3 uses of `new` not tied to `Cursor::new`, and 1 text match of `new` in comments, strings, and the like)
```

A use is the name as code, matched against the syntax tree, so a comment or a string holding it is counted after the lines and not printed. A page holds up to 100 lines and ends with the command that prints the next one, which resumes past the last line printed with `--after PATH:LINE` (or `--after=PATH:LINE`). A line held by more items than that prints 100 of them and counts the rest. `uses` takes a name without its kind.

A name is what an outline prints after the line numbers, or any trailing part of it, optionally led by its kind for `show`:

| Name | Answered by |
| --- | --- |
| `plan` | every item named `plan` |
| `Cursor::new`, `Service.run` | the method `new` of `Cursor`, the method `run` of `Service` |
| `impl Cursor` | the impl block, not the struct it shares a name with |
| `impl Display for Cursor` | a trait impl |

When several items answer a name, `show` lists them and exits with 1 rather than choosing one; `--all` prints every match, up to 20. An item longer than 1,000 lines is refused with a list of its members. A directory is walked as git sees it, skipping ignored and hidden files, and an outline stops at 500 items, counting the items left in the file it stops in and the files after it. Put `--` before a path that starts with a hyphen. `excerpt --help` prints the whole grammar.

excerpt reads `.rs`, `.ts`, `.mts`, `.cts`, and `.tsx`. A grammar is compiled into the program, so a language joins when transcripts show agents reading it by range.

## Install

The program, from the latest release (Linux, x86_64 and aarch64):

```sh
curl --proto '=https' --tlsv1.2 -sSf https://raw.githubusercontent.com/Danglebary/excerpt/main/install.sh | sh
```

It installs to `~/.local/bin`, or to `$EXCERPT_INSTALL_DIR`. A Mac with an Apple processor has no ready-built program and installs with Nix or with cargo, as Linux can too. cargo needs a C compiler, since the grammars are written in C:

```sh
nix profile install github:Danglebary/excerpt
cargo install --locked --git https://github.com/Danglebary/excerpt excerpt-cli
```

The Claude Code plugin, which needs the program on the `PATH`:

```text
/plugin marketplace add Danglebary/excerpt
/plugin install excerpt@excerpt
```

### What the plugin's hooks do

As a session starts, the first hook compares the program with the plugin. Where the program is missing or older, a message says which version to install.

The second hook runs `excerpt guard` before every Bash, Monitor, and Read call. It looks for a Bash command that prints lines of a file excerpt reads through a `sed -n` line range, `awk` line numbers, `head`, `tail`, or `cat`, and replaces each such read with the excerpt command that answers it, leaving the rest of the command as written:

| Written | Run |
| --- | --- |
| `cat a.ts b.ts` | `excerpt outline a.ts b.ts` |
| `sed -n 10,50p a.ts` or `awk 'NR>=10 && NR<=50' a.ts` | `excerpt show a.ts:10-50` |
| `head -n 40 a.ts` | `excerpt show a.ts:1-40` |
| `tail -n 20 a.ts` | `excerpt show a.ts:-20` |
| `cd web && rg -n plan; cat a.ts` | `cd web && rg -n plan; excerpt outline a.ts` |

The agent is told what was replaced beside the command's result. The hook approves nothing: Claude Code checks its permission rules against the rewritten command. A replacement succeeds where the read of a file would and fails where it would, so an `&&` or `||` after it takes the same branch; the failing code itself is excerpt's. A directory with a code file's name is the exception: in `cat dir.ts || echo fallback`, `cat` fails on the directory, where `excerpt outline dir.ts` succeeds if it holds code files, and lists them.

A read is replaced only where the command spells it out: plain or quoted arguments, one range of lines given by number, one file (for `cat`, any number of code files), and output that reaches the terminal. A `sed -n` range bounded by a pattern, `/fn plan/,/^}/p`, several ranges in one script, a glob such as `cat src/*.rs`, any other flag, or a pipe blocks the whole command instead, and the refusal hands the agent the `outline` and `show` commands for that file. The rest of the command must be as plain: programs from a fixed list, such as `cd`, `echo`, `git`, and `rg`, with plain or quoted arguments, joined by `&&`, `||`, `;`, `|`, or a newline, and redirects to one file each. A step after the read must leave files as they are, since the replacement may not have shown what a later step deletes: `cat a.ts && rm a.ts` blocks, and so does any later step the hook cannot tell only reads, such as `npm test` or output sent over a file. A read beside anything else blocks: a variable, an assignment, a substitution, a heredoc, a comment, a loop or a branch, a background job, a prefix such as `sudo` or `time`, or a program off the list. A file named through a variable passes, as in `cat "$f.ts"`, because its name is unknown before the command runs; a variable beside a file spelled out, as in `cat a.ts "$f"`, blocks. Standard input, the lines a single pattern matches, output redirected to a file, and every other kind of file pass.

A Monitor's command that holds such a read is always blocked, never rewritten. The hook also blocks a subagent's Read of such a file past 300 lines that names no `offset` or `limit`, pointing it at the same commands; the main thread's Reads, and a subagent's Reads of shorter files or of a range, pass. Where the program is missing, fails, or takes longer than 10 seconds, the call runs as written.

The third hook runs `excerpt brief` as each subagent starts. It adds the `outline`, `show`, and `uses` commands and the reads the second hook replaces or refuses to the subagent's context, before its first prompt, so a subagent meets the rule before its first read.

## Use it from Rust

The program is a thin layer over a library, and another program can call the library the same way. The library takes a file's text as a value, returns its answers as values, and does no input or output, so it works on text from anywhere.

Depend on it at the tag of the release you want. Building it needs a C compiler:

```toml
[dependencies.excerpt]
git = "https://github.com/Danglebary/excerpt"
tag = "v…"
```

```rust
use excerpt::language::Language;
use excerpt::{item, query, report};

let path = "src/cursor.rs";
let text = "struct Cursor;

impl Cursor {
    /// Makes a cursor at the start of the text.
    fn new() -> Self {
        Self
    }
}
";

let outline = item::outline(Language::Rust, text);
let headers: Vec<String> = outline
    .items
    .iter()
    .map(|item| report::header(path, Language::Rust, item))
    .collect();
assert_eq!(
    headers,
    [
        "src/cursor.rs:1-1 struct Cursor",
        "src/cursor.rs:3-8 impl Cursor",
        "src/cursor.rs:4-7 fn Cursor::new",
    ]
);

let name = query::parse("Cursor::new").unwrap();
let found = outline.items.iter().find(|item| name.answers(item)).unwrap();
let printed = report::item_text(path, Language::Rust, found, text);
assert!(printed.starts_with("src/cursor.rs:4-7 fn Cursor::new\n"));
assert!(printed.ends_with("     7\t    }\n"));
```

`Language::of_path` picks the language from a file's path, and answers `None` for a file excerpt doesn't read.

## Exit status

| Code | Meaning |
| --- | --- |
| 0 | printed; for a range, also where no item holds its lines |
| 1 | refused: no item answers, several do, one is too long to print, no item holds the line, no line uses the name or none past the --after line, the walk does not reach the --after file, or a named file is in a language excerpt does not read |
| 2 | `excerpt guard` blocks the call |
| 3 | reading a path failed, so what was printed may be incomplete, or the answer could not be printed |
| 64 | the arguments are malformed |

`excerpt guard` exits with 0 when it lets the call run, as written or as the JSON on standard output rewrites it, and with 1 when it can't read what the hook sent, after which Claude Code runs the call as written. `excerpt brief` exits with 0 once its JSON is printed.

## Development

`just check` runs every check: the format, the lints, the tests, Claude Code's plugin validator, and a build of the package. It needs `just`, Nix with flakes turned on, and `claude` on the `PATH`. Everything else comes from the flake, whose shell the recipes enter themselves where they need it. `just run <arguments>` runs the program from the tree.

## License

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT), at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
