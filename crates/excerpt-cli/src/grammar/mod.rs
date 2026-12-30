#[cfg(test)]
mod tests;

use excerpt::place::PlaceFault;

pub const GRAMMAR: &str = "\
Command forms:
  excerpt outline [PATH...]
      List every item in each file, or in each source file under each directory, with
      the lines it spans: `src/plan.rs` then `  104-180 fn plan`. Nested items are
      indented under their container. PATH defaults to the working directory.
  excerpt show [--all] NAME [PATH...]
      Print the item NAME names, whole, its doc comments and attributes included, each
      line numbered. Refused when no item answers NAME, or when several do and --all is
      absent; the refusal lists them. --all prints every match, up to 20.
  excerpt show PATH:LINE
  excerpt show PATH:LINE:COLUMN
      Print the innermost item holding the line, whole, the way show NAME prints it: the
      place a compiler error or a stack trace names. A column is ignored. Refused when no
      item holds the line, such as an import, or when the line is past the file's end.
  excerpt show PATH:FIRST-LAST
  excerpt show PATH:FIRST-
  excerpt show PATH:-COUNT
      Print the items holding the lines from FIRST to LAST, from FIRST to the file's end,
      or the file's last COUNT, each whole, up to 20 items and 1,000 lines. An item with
      members, such as a class, is printed whole where the range covers it, and by the
      members the range reaches where it does not. What is not printed is named after the
      items: such a class where the range holds lines of its own, outside its members, the
      items past the bounds, and the lines no item holds, such as imports.
  excerpt uses NAME [PATH...] [--after PATH:LINE]
      Print each line that uses NAME, numbered, beneath the innermost item holding it,
      or beneath the file's path where no item does. A use is NAME as code, matched
      against the syntax tree; the uses of a qualified name's last segment that are not
      tied to it, and NAME's text in comments and strings, are counted after the lines.
      A page holds up to 100 lines and ends with the command that prints the next one,
      which resumes --after the last line printed; a line held by more items than that
      prints 100 of them and counts the rest. NAME takes no kind. Refused when no line
      uses NAME. PATH defaults to the working directory.
  excerpt guard
      The Claude Code hook the plugin runs before each Bash, Monitor, and Read call.
      Reads the hook's input on stdin. Where a Bash command prints lines of a file
      excerpt reads through a `sed -n` line range, `awk` line numbers, `head`, `tail`,
      or `cat`, it prints the JSON that runs the command with each such read replaced by
      show or outline, or blocks the command where one of them has no exact replacement
      or the command holds more than common programs and plain or quoted arguments, or
      where a step after the first read can delete or overwrite files.
      It blocks a Monitor's command holding one, and a subagent's whole-file Read of a
      long file.
  excerpt brief
      The Claude Code hook the plugin runs as each subagent starts. Prints the JSON that
      adds the rule on reading code by item to the subagent's context.

NAME is an item's name, optionally qualified by the items it sits in and led by its
kind, exactly as an outline prints it after the line numbers:
  plan                       any item named plan
  Cursor::new  Service.run   the method new of Cursor, the method run of Service
  impl Cursor                the impl block, not the struct of the same name
  impl Display for Cursor    a trait impl

Reads .rs, .ts, .mts, .cts, and .tsx. A directory is walked as git sees it: ignored
and hidden files are skipped, and a file two paths share is read once.

Exit status:
  0   printed; for a range, also where no item holds its lines
  1   refused: no item answers, several do, one is too long to print, no item holds the
      line, no line uses the name or none past the --after line, the walk does not reach
      the --after file, or a named file is in a language excerpt does not read
  2   `excerpt guard` blocks the call
  3   reading a path failed, so what was printed may be incomplete, or the answer could
      not be printed
  64  the arguments are malformed
guard exits 0 when it lets the call run, as it stands or as the JSON it prints rewrites
it, and 1 when it cannot read the hook's input, after which Claude Code runs the call as
it stands. brief exits 0 once its JSON is printed.
";

#[derive(Debug, PartialEq, Eq)]
pub enum UsageFault {
    Place(PlaceFault),
    PlaceAndPath(String),
    PlaceAndAll,
}

pub fn operand_tip(word: &str) -> String {
    assert!(!word.is_empty(), "a word taken for a flag holds its hyphen");
    format!("to pass '{word}' as a value, use '-- {word}' after every option")
}

pub fn usage_fault(fault: &UsageFault) -> String {
    let problem = match fault {
        UsageFault::Place(PlaceFault::NoLine(word)) => {
            format!("`{word}` names no line of a file; lines are numbered from 1")
        }
        UsageFault::Place(PlaceFault::BackwardRange(word)) => {
            format!("`{word}` names a range that ends before it starts")
        }
        UsageFault::Place(PlaceFault::NotAPlace(word)) => {
            format!("`{word}` is not a place written PATH:LINE, its line numbered from 1")
        }
        UsageFault::PlaceAndPath(word) => {
            format!(
                "a place names its own file, so show takes no path after it, and `{word}` is one"
            )
        }
        UsageFault::PlaceAndAll => {
            "a place names one item, so show takes no --all with it".to_owned()
        }
    };
    format!("excerpt: {problem}\nRun `excerpt --help` for the grammar.\n")
}
