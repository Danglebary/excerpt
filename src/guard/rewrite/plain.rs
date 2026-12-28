//! The commands a rewrite accepts, read from the text by a scanner that takes nothing from
//! the grammar: listed programs and their words, each word bare or in quotes that hold no
//! expansion, joined by `&&`, `||`, `;`, `|`, or a newline, each with redirects of one word
//! after it. The one expansion accepted is `*` in an argument, which stands for file names
//! and adds only words to its own command. Bash and zsh split such a text into the same
//! commands. Every other text is refused, so a construct this file does not name is never
//! rewritten.

use std::ops::Range;

use tree_sitter::Node;

use super::super::{BARE_WORD_PUNCTUATION, Document, NULL_DEVICE, advance, words};

/// The programs a rewritten command runs. A name is listed where bash and zsh each run it
/// as a program of its own or as a builtin that, whatever its words are, sets no variable
/// but `PWD` and `OLDPWD`, leaves the output of the commands after it alone, and runs no
/// text as shell. `printf` is listed for the formats `prints_its_words` accepts. `cd` is
/// listed because the read after it and the command replacing that read start in the same
/// directory, wherever `CDPATH` led.
const PROGRAMS: [&str; 73] = [
    "awk", "basename", "cargo", "cat", "cd", "cmp", "column", "comm", "cp", "curl", "cut", "date",
    "df", "diff", "dirname", "docker", "du", "echo", "excerpt", "false", "fd", "file", "find",
    "gawk", "gh", "git", "go", "grep", "gsed", "head", "jq", "just", "ln", "ls", "make", "mawk",
    "mkdir", "mv", "nawk", "nl", "node", "npm", "npx", "od", "paste", "pnpm", "printf", "ps",
    "pwd", "python3", "readlink", "realpath", "rev", "rg", "rm", "rustc", "sed", "seq", "sleep",
    "sort", "tac", "tail", "tee", "touch", "tr", "tree", "true", "uname", "uniq", "wc", "which",
    "xargs", "yq",
];

/// The nodes the grammar gives a command of the accepted form.
const PLAIN_KINDS: [&str; 14] = [
    "command",
    "command_name",
    "concatenation",
    "file_descriptor",
    "file_redirect",
    "list",
    "number",
    "pipeline",
    "program",
    "raw_string",
    "redirected_statement",
    "string",
    "string_content",
    "word",
];

/// A heredoc's operator, refused wherever it stands, quotes included.
const HEREDOC_OPERATOR: &str = "<<";
/// The characters that part two words on one line.
const BLANKS: [char; 2] = [' ', '\t'];
/// The characters that end a word.
const WORD_ENDS: [char; 6] = [' ', '\t', '\n', ';', '&', '|'];
/// The characters that begin an expansion inside double quotes.
const EXPANSION_MARKS: [char; 3] = ['$', '`', '!'];
/// The character that stands for any run of a file name's own.
const GLOB: char = '*';
/// What joins two commands, each ahead of any that begins it.
const JOINTS: [(&str, Joint); 5] = [
    ("&&", Joint::Condition),
    ("||", Joint::Condition),
    ("|", Joint::Pipe),
    (";", Joint::End),
    ("\n", Joint::End),
];
/// The operator that copies a descriptor.
const COPY_OPERATOR: &str = ">&";
const OVERWRITE_OPERATOR: &str = ">";
/// The redirect operators, each ahead of any that begins it.
const REDIRECT_OPERATORS: [&str; 4] = [">>", COPY_OPERATOR, OVERWRITE_OPERATOR, "<"];
/// The descriptor of standard error, written before a redirect.
const STANDARD_ERROR: &str = "2";

/// How a command is joined to the one after it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Joint {
    /// Nothing need follow.
    End,
    /// `&&` or `||`.
    Condition,
    Pipe,
}

/// One command: where its words stand in the text, their values, whether none is left for
/// the shell to expand, and whether its standard output is the shell's own.
pub(super) struct PlainCommand {
    pub(super) span: Range<usize>,
    pub(super) words: Vec<String>,
    pub(super) is_spelled_out: bool,
    pub(super) prints_to_the_terminal: bool,
    pub(super) overwrites_a_file: bool,
}

/// The document's commands in order, or none where any of it is outside the accepted form
/// or the grammar reads a command, a word, or a byte range of it differently.
pub(super) fn plain_commands(document: &Document<'_>, root: Node<'_>) -> Option<Vec<PlainCommand>> {
    if document.text.contains(HEREDOC_OPERATOR) {
        return None;
    }
    let mut scanner = Scanner {
        text: document.text,
        rest: document.text,
    };
    let commands = scanner.commands()?;
    is_read_alike(document, root, &commands).then_some(commands)
}

/// Whether the tree holds the scanned commands, each at its byte range with its words, and
/// nothing outside the accepted form.
fn is_read_alike(document: &Document<'_>, root: Node<'_>, commands: &[PlainCommand]) -> bool {
    let mut scanned = commands.iter();
    let mut cursor = root.walk();
    for _ in 0..=document.node_count {
        let node = cursor.node();
        if node.is_named() && !PLAIN_KINDS.contains(&node.kind()) {
            return false;
        }
        if node.kind() == "command" {
            let is_scanned = scanned
                .next()
                .is_some_and(|command| command.is_node(node, document.text));
            if !is_scanned {
                return false;
            }
        }
        if !advance(&mut cursor, document.node_count) {
            return scanned.next().is_none();
        }
    }
    unreachable!("the walk visits each of the tree's nodes once and then leaves the root");
}

impl PlainCommand {
    fn is_node(&self, node: Node<'_>, source: &str) -> bool {
        let Some(parsed) = words(node, source) else {
            return false;
        };
        let values = parsed.iter().map(|word| word.value.as_deref());
        let scanned = self.words.iter().map(|word| Some(word.as_str()));
        node.byte_range() == self.span && values.eq(scanned)
    }
}

struct Redirect {
    is_of_standard_error: bool,
    overwrites_a_file: bool,
}

/// A word's value, its quotes removed, and whether it holds a glob outside them.
struct PlainWord {
    value: String,
    is_glob: bool,
}

struct Scanner<'t> {
    text: &'t str,
    /// The text not yet read.
    rest: &'t str,
}

impl<'t> Scanner<'t> {
    fn commands(&mut self) -> Option<Vec<PlainCommand>> {
        let mut commands = Vec::new();
        let mut previous = Joint::End;
        for _ in 0..=self.text.len() {
            self.rest = self.rest.trim_start_matches([' ', '\t', '\n']);
            if self.rest.is_empty() {
                return (previous == Joint::End).then_some(commands);
            }
            let mut command = self.command()?;
            let joint = self.joint()?;
            if [previous, joint].contains(&Joint::Pipe) {
                command.prints_to_the_terminal = false;
            }
            commands.push(command);
            previous = joint;
        }
        unreachable!("each command takes at least one byte of the text");
    }

    fn joint(&mut self) -> Option<Joint> {
        if self.rest.is_empty() {
            return Some(Joint::End);
        }
        JOINTS
            .iter()
            .find_map(|(operator, joint)| self.takes(operator).then_some(*joint))
    }

    fn command(&mut self) -> Option<PlainCommand> {
        let start = self.position();
        let program = self.take_while(is_plain);
        if !PROGRAMS.contains(&program) {
            return None;
        }
        let mut command = PlainCommand {
            span: start..self.position(),
            words: vec![program.to_owned()],
            is_spelled_out: true,
            prints_to_the_terminal: true,
            overwrites_a_file: false,
        };
        let mut is_redirected = false;
        while self.is_at_a_word_s_end() {
            self.take_while(|character| BLANKS.contains(&character));
            if self.is_at_a_word_s_end() {
                return prints_its_words(&command).then_some(command);
            }
            if self.is_at_a_redirect() {
                let redirect = self.redirect()?;
                command.prints_to_the_terminal &= redirect.is_of_standard_error;
                command.overwrites_a_file |= redirect.overwrites_a_file;
                is_redirected = true;
                continue;
            }
            if is_redirected {
                return None;
            }
            let word = self.word()?;
            command.words.push(word.value);
            command.is_spelled_out &= !word.is_glob;
            command.span.end = self.position();
        }
        None
    }

    fn is_at_a_redirect(&self) -> bool {
        let digits = |character: char| character.is_ascii_digit();
        self.rest
            .strip_prefix(digits)
            .unwrap_or(self.rest)
            .starts_with(['<', '>'])
    }

    /// Reads one redirect, its operator and one word, and whether it is of standard error.
    /// Its descriptor is a single digit, since zsh reads two as a word.
    fn redirect(&mut self) -> Option<Redirect> {
        let descriptor = self.take_while(|character| character.is_ascii_digit());
        let operator = REDIRECT_OPERATORS
            .into_iter()
            .find(|operator| self.takes(operator))?;
        let mut overwrites_a_file = false;
        if operator == COPY_OPERATOR {
            let copied = self.take_while(|character| character.is_ascii_digit());
            if copied.len() != 1 {
                return None;
            }
        } else {
            self.take_while(|character| BLANKS.contains(&character));
            let target = self.word()?;
            if target.is_glob {
                return None;
            }
            if operator == OVERWRITE_OPERATOR {
                overwrites_a_file = target.value != NULL_DEVICE;
            }
        }
        Some(Redirect {
            is_of_standard_error: descriptor == STANDARD_ERROR,
            overwrites_a_file,
        })
    }

    /// Reads one word. A word led by `=` is refused, since zsh reads it as a program to
    /// look up.
    fn word(&mut self) -> Option<PlainWord> {
        if self.rest.starts_with('=') {
            return None;
        }
        let mut value = String::new();
        let mut is_glob = false;
        let before = self.rest;
        while !self.is_at_a_word_s_end() {
            if self.takes("'") {
                value.push_str(self.take_through('\'')?);
            } else if self.takes("\"") {
                let quoted = self.take_through('"')?;
                if !is_taken_as_written(quoted) {
                    return None;
                }
                value.push_str(quoted);
            } else {
                let bare = self.take_while(|character| is_plain(character) || character == GLOB);
                if bare.is_empty() {
                    return None;
                }
                value.push_str(bare);
                is_glob |= bare.contains(GLOB);
            }
        }
        (self.rest != before).then_some(PlainWord { value, is_glob })
    }

    fn is_at_a_word_s_end(&self) -> bool {
        self.rest.is_empty() || self.rest.starts_with(WORD_ENDS)
    }

    fn position(&self) -> usize {
        let Some(position) = self.text.len().checked_sub(self.rest.len()) else {
            unreachable!("the text not yet read is part of the whole");
        };
        position
    }

    fn takes(&mut self, expected: &str) -> bool {
        let Some(rest) = self.rest.strip_prefix(expected) else {
            return false;
        };
        self.rest = rest;
        true
    }

    fn take_while(&mut self, is_taken: impl Fn(char) -> bool) -> &'t str {
        let rest = self.rest.trim_start_matches(is_taken);
        let Some(taken) = self.rest.strip_suffix(rest) else {
            unreachable!("trimming the start leaves the end");
        };
        self.rest = rest;
        taken
    }

    /// Reads past the next `quote` and gives the text ahead of it.
    fn take_through(&mut self, quote: char) -> Option<&'t str> {
        let (quoted, rest) = self.rest.split_once(quote)?;
        self.rest = rest;
        Some(quoted)
    }
}

/// Whether both shells take a character outside quotes as it is written.
fn is_plain(character: char) -> bool {
    character.is_ascii_alphanumeric() || BARE_WORD_PUNCTUATION.contains(character)
}

/// Whether both shells take the text between two double quotes as it is written. A
/// backslash is one of its characters except ahead of `$`, a backtick, `"`, another
/// backslash, or a line's end; a text cut at a quote a backslash escapes ends in it.
fn is_taken_as_written(quoted: &str) -> bool {
    let stays = |after: &str| !after.is_empty() && !after.starts_with('\n');
    !quoted.contains(EXPANSION_MARKS) && quoted.split('\\').skip(1).all(stays)
}

/// Whether a command is no `printf`, or one whose format is no flag and converts by `%s`,
/// `%b`, and `%%` alone: `-v` and `%n` name a variable to set, and zsh evaluates the word a
/// number is taken from as arithmetic, which can hold an assignment.
fn prints_its_words(command: &PlainCommand) -> bool {
    let mut words = command.words.iter();
    if words.next().is_none_or(|program| program != "printf") {
        return true;
    }
    let Some(format) = words.next().filter(|_| command.is_spelled_out) else {
        return false;
    };
    let conversions = format.replace("%%", "");
    let mut conversions = conversions.split('%');
    let is_flag = conversions.next().is_some_and(|text| text.starts_with('-'));
    !is_flag && conversions.all(|conversion| conversion.starts_with(['s', 'b']))
}
