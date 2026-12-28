---
name: excerpt
description: Read Rust and TypeScript code by item with `excerpt` instead of `grep -n` followed by `sed -n A,Bp`, `head`, or `cat`. Use whenever you would read a function, method, struct, enum, trait, impl, class, interface, or module from a .rs, .ts, or .tsx file, find which file defines an item, survey what a file or directory declares, read the code at a line a compiler error names, or find where a name is used instead of `grep -n NAME` - `excerpt outline PATH` lists every item with the lines it spans, `excerpt show NAME [PATH]` prints one whole, its doc comments and attributes included, every line numbered, `excerpt show PATH:LINE` prints the item holding that line, `excerpt show PATH:FIRST-LAST` the items holding those lines, and `excerpt uses NAME [PATH]` prints each line using the name beneath the item holding it.
---

# Reading code with excerpt

`excerpt` parses Rust and TypeScript and answers three questions in one call each: what does this file or directory declare, what does this one item say, and where is this name used. It replaces the two-step read of finding a line with `grep -n` and guessing a range for `sed -n`, which cuts a function off as often as it reads too much.

Reach for it whenever the thing to read is a declaration in a `.rs`, `.ts`, `.mts`, `.cts`, or `.tsx` file, or the uses of a name declared there. Search for other text stays with `rg`, and a file that is not code, such as Markdown, TOML, or JSON, stays with the Read tool.

The plugin's hook acts on a Bash command that prints lines of these files through a `sed -n` line range, `awk` line numbers, `head`, `tail`, or `cat`. Where the read is spelled out and prints to the terminal, in a command of common programs with plain or quoted arguments, the hook replaces it and runs the rest as written: `cat a.ts` runs as `excerpt outline a.ts`, and `sed -n 10,50p a.ts` as `excerpt show a.ts:10-50`, with a note beside the result naming what was replaced. Where it is piped, bounded by a pattern, or names its file through a glob, or where the command also holds anything past plain programs and arguments, such as a variable, an assignment, a substitution, a heredoc, a comment, or a loop, the whole command is blocked. It is blocked too where a step after the read can delete or overwrite files, as `rm`, `npm test`, and `> out.txt` can. A file named through a variable, as in `cat "$f.ts"`, is not judged. A Monitor's command that holds such a read is blocked, never replaced. A subagent's Read of one past 300 lines that names no `offset` or `limit` is blocked too, and either refusal names the `outline` and `show` commands for the file. Write the excerpt command yourself: `show NAME` prints the item you want, where a guessed range prints whichever items it touches.

The line a compiler error names is read with `excerpt show PATH:LINE`, and a line that belongs to no item, such as an import, with the Read tool's offset and limit.

## Survey: outline

```bash
excerpt outline src/plan
```

Prints each source file under the path, in name order, and under it every item with its first and last line, nested items indented beneath their container:

```
src/plan/mod.rs
  94-165 fn plan
  240-300 impl Cursor
    251-260 fn Cursor::new
```

A directory is walked as git sees it, so ignored and hidden files are skipped. An outline stops at 500 items and counts what it left out; outline a narrower path when it does.

## Read one item: show

```bash
excerpt show Cursor::new src/plan
```

Prints the item whole, from the first doc comment or attribute above it to its last line, each line numbered the way the Read tool numbers them:

```
src/plan/mod.rs:251-260 fn Cursor::new
   251	    /// Makes a cursor at the start of the text.
   252	    pub fn new(text: &'t str) -> Self {
```

The path defaults to the working directory, so `excerpt show plan` searches the whole tree; naming a narrower path is faster and finds fewer namesakes.

## Read the item at a line: show PATH:LINE

```bash
excerpt show src/plan/mod.rs:252
excerpt show src/plan/mod.rs:252:17
```

Prints the innermost item holding the line, whole, the way `show NAME` prints it. Pass the place a compiler error, a stack trace, or a test failure names, as it names it: a column is ignored. Neither a path after the place nor `--all` is taken.

## Read the items in a range: show PATH:FIRST-LAST

```bash
excerpt show src/plan/mod.rs:240-300
excerpt show src/plan/mod.rs:240-
excerpt show src/plan/mod.rs:-20
```

Prints each item holding a line of the range, whole, up to 20 items and 1,000 lines. `240-` runs to the file's end, and `-20` is its last 20 lines. An item with members, such as a class or an impl, is printed whole where the range covers it; elsewhere the members the range reaches are printed instead. After the items it names what it left out: such a class where the range holds lines of its own, outside its members, the items past the bounds, and the lines no item holds, such as imports. A range that reaches no item prints that and exits 0.

## Find uses: uses

```bash
excerpt uses Cursor::new src
```

Prints every line that uses the name, numbered, beneath the innermost item holding it, or beneath the file's path where no item does:

```
src/plan/mod.rs:94-165 fn plan
   120	    let cursor = Cursor::new(text);
src/plan/mod.rs:400-412 fn given_text::when_read_then_the_cursor_starts_at_line_1
   402	        let cursor = Cursor::new("a");
(3 uses of `new` not tied to `Cursor::new`, and 1 text match of `new` in comments, strings, and the like)
```

Reach for it in place of `grep -n NAME` followed by a read near each hit: each hit arrives with the item it sits in, so a second read is needed only where that item is the one to read whole. A use is the name as code, matched against the syntax tree. A qualified name prints only the uses tied to it, and counts the other uses of its last segment; the name's text in comments and strings is counted, not printed. The name takes no kind, so `uses plan` rather than `uses 'fn plan'`.

A page holds up to 100 lines. Past that, its last line is the command that prints the next page, which resumes after the last line printed:

```bash
excerpt uses new src --after src/plan/mod.rs:402
```

A line held by more items than that prints 100 of them and counts the rest.

## Names

A name is what an outline prints after the line numbers, and any trailing part of it:

```bash
excerpt show plan
excerpt show Cursor::new
excerpt show Service.run web
excerpt show 'impl Cursor'
excerpt show 'impl Display for Cursor'
excerpt show 'fn given_input::when_run_then_ok' src/cli
```

Lead with the kind (`fn`, `struct`, `impl`, `class`, `method`, …) to pick one of several items sharing a name, such as a struct and its impl. Quote a name holding spaces.

## When it refuses

A refusal exits 1, prints nothing on stdout, and says on stderr what to do next:

- **Several items answer.** It lists each with its file, lines, and kind. Qualify the name (`Cursor::new` rather than `new`) or lead with its kind, or pass `--all` to print every match, up to 20.
- **No item answers.** Outline the path to see what is there; the name is matched exactly, segment by segment.
- **The item spans more than 1,000 lines.** It lists the item's members; show one of them instead.
- **No item holds the line.** The line is an import or another line outside every item; outline the file, or read the line with the Read tool's offset and limit.
- **No line uses the name.** It counts the text matches it found in comments and strings; check the name's spelling, or search for the text with `rg`.

A path that does not exist exits 3, and arguments it cannot parse exit 2, a `uses` name led by a kind included.

## Editing what you read

The numbered lines feed `splice` directly: a line number becomes `@@ line N`, and a line's text after the tab is a context line once it carries splice's leading space.

```bash
excerpt show Cursor::new src/plan
splice <<'EOF' && cargo test
=== src/plan/mod.rs
@@ line 252
     pub fn new(text: &'t str) -> Self {
-        Self { text, position: 0 }
+        Self { text, position: 0, line: 1 }
EOF
```
