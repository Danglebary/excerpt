#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Searcher {
    Rg,
    Grep,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchArguments {
    pub patterns: Vec<Option<String>>,
    pub paths: Vec<Option<String>>,
    pub recursive: bool,
}

const PATTERN_SHORT: [char; 2] = ['e', 'f'];
const PATTERN_LONG: [&str; 2] = ["--regexp", "--file"];
const REGEXP_SHORT: char = 'e';
const REGEXP_LONG: &str = "--regexp";
const RG_VALUED_SHORT: [char; 14] = [
    'A', 'B', 'C', 'd', 'E', 'e', 'f', 'g', 'j', 'M', 'm', 'r', 'T', 't',
];
const RG_VALUED_LONG: [&str; 36] = [
    "--after-context",
    "--before-context",
    "--color",
    "--colors",
    "--context",
    "--context-separator",
    "--dfa-size-limit",
    "--encoding",
    "--engine",
    "--field-context-separator",
    "--field-match-separator",
    "--file",
    "--generate",
    "--glob",
    "--hostname-bin",
    "--hyperlink-format",
    "--iglob",
    "--ignore-file",
    "--max-columns",
    "--max-count",
    "--max-depth",
    "--max-filesize",
    "--maxdepth",
    "--path-separator",
    "--pre",
    "--pre-glob",
    "--regex-size-limit",
    "--regexp",
    "--replace",
    "--sort",
    "--sortr",
    "--threads",
    "--type",
    "--type-add",
    "--type-clear",
    "--type-not",
];
const GREP_VALUED_SHORT: [char; 8] = ['A', 'B', 'C', 'D', 'd', 'e', 'f', 'm'];
const GREP_VALUED_LONG: [&str; 15] = [
    "--after-context",
    "--before-context",
    "--binary-files",
    "--context",
    "--devices",
    "--directories",
    "--exclude",
    "--exclude-dir",
    "--exclude-from",
    "--file",
    "--group-separator",
    "--include",
    "--label",
    "--max-count",
    "--regexp",
];
const RG_LISTING_SHORT: [char; 2] = ['h', 'V'];
const RG_LISTING_LONG: [&str; 6] = [
    "--files",
    "--generate",
    "--help",
    "--pcre2-version",
    "--type-list",
    "--version",
];
const GREP_LISTING_SHORT: [char; 1] = ['V'];
const GREP_LISTING_LONG: [&str; 2] = ["--help", "--version"];
const GREP_RECURSIVE_SHORT: [char; 2] = ['r', 'R'];
const GREP_RECURSIVE_LONG: [&str; 2] = ["--recursive", "--dereference-recursive"];
const GREP_DIRECTORIES_SHORT: [char; 1] = ['d'];
const GREP_DIRECTORIES_LONG: [&str; 1] = ["--directories"];
const DIRECTORIES_RECURSE: &str = "recurse";
const OPTIONS_END: &str = "--";
const LONG_OPENING: &str = "--";
const SHORT_OPENING: char = '-';
const VALUE_JOINER: char = '=';

struct Flags {
    valued_short: &'static [char],
    valued_long: &'static [&'static str],
    listing_short: &'static [char],
    listing_long: &'static [&'static str],
    recursive_short: &'static [char],
    recursive_long: &'static [&'static str],
    directories_short: &'static [char],
    directories_long: &'static [&'static str],
}

const RG: Flags = Flags {
    valued_short: &RG_VALUED_SHORT,
    valued_long: &RG_VALUED_LONG,
    listing_short: &RG_LISTING_SHORT,
    listing_long: &RG_LISTING_LONG,
    recursive_short: &[],
    recursive_long: &[],
    directories_short: &[],
    directories_long: &[],
};
const GREP: Flags = Flags {
    valued_short: &GREP_VALUED_SHORT,
    valued_long: &GREP_VALUED_LONG,
    listing_short: &GREP_LISTING_SHORT,
    listing_long: &GREP_LISTING_LONG,
    recursive_short: &GREP_RECURSIVE_SHORT,
    recursive_long: &GREP_RECURSIVE_LONG,
    directories_short: &GREP_DIRECTORIES_SHORT,
    directories_long: &GREP_DIRECTORIES_LONG,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Value {
    Pattern,
    PatternFile,
    Directories,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NextWord {
    Own,
    ValueOf(Value),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Word {
    OptionsEnd,
    Operand,
    Flag,
    Awaiting(Value),
    Listing,
    Invalid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Taken {
    Pattern(Option<String>),
    Recursion,
    Nothing,
}

struct Reading {
    word: Word,
    taken: Taken,
    recursive: bool,
}

#[must_use]
pub fn searcher_of(program: &str) -> Option<Searcher> {
    match program {
        "rg" => Some(Searcher::Rg),
        "grep" | "egrep" | "fgrep" => Some(Searcher::Grep),
        _ => None,
    }
}

/// # Panics
///
/// When a flag naming a pattern is missing from the program's table of valued flags, which
/// the tables compiled in rule out.
#[must_use]
pub fn read(searcher: Searcher, arguments: &[Option<String>]) -> Option<SearchArguments> {
    let flags = match searcher {
        Searcher::Rg => &RG,
        Searcher::Grep => &GREP,
    };
    let mut patterns: Vec<Option<String>> = Vec::new();
    let mut operands: Vec<Option<String>> = Vec::new();
    let mut recursive = false;
    let mut next = NextWord::Own;
    let mut options_done = false;
    for argument in arguments {
        let text = argument.as_deref();
        match (next, text) {
            (NextWord::ValueOf(value), _) => {
                next = NextWord::Own;
                match taken(value, text) {
                    Taken::Pattern(pattern) => patterns.push(pattern),
                    Taken::Recursion => recursive = true,
                    Taken::Nothing => {}
                }
            }
            (NextWord::Own, None) => operands.push(None),
            (NextWord::Own, Some(text)) => {
                if options_done {
                    operands.push(Some(text.to_owned()));
                } else {
                    let reading = word_of(text, flags);
                    recursive = recursive || reading.recursive;
                    match reading.taken {
                        Taken::Pattern(pattern) => patterns.push(pattern),
                        Taken::Recursion => recursive = true,
                        Taken::Nothing => {}
                    }
                    match reading.word {
                        Word::OptionsEnd => options_done = true,
                        Word::Operand => operands.push(Some(text.to_owned())),
                        Word::Flag => {}
                        Word::Awaiting(value) => next = NextWord::ValueOf(value),
                        Word::Listing | Word::Invalid => return None,
                    }
                }
            }
        }
    }
    let operand_count = operands.len();
    let mut remaining = operands.into_iter();
    if patterns.is_empty() {
        if let Some(first) = remaining.next() {
            patterns.push(first);
        }
    }
    let paths: Vec<Option<String>> = remaining.collect();
    assert!(paths.len() <= operand_count, "a path is an operand");
    assert!(
        patterns.len() <= arguments.len(),
        "each pattern is named by an argument"
    );
    Some(SearchArguments {
        patterns,
        paths,
        recursive,
    })
}

fn word_of(text: &str, flags: &Flags) -> Reading {
    let reading = if text == OPTIONS_END {
        Reading {
            word: Word::OptionsEnd,
            taken: Taken::Nothing,
            recursive: false,
        }
    } else if text.starts_with(LONG_OPENING) {
        long_flag_of(text, flags)
    } else if let Some(run) = text
        .strip_prefix(SHORT_OPENING)
        .filter(|run| !run.is_empty())
    {
        cluster_of(run, flags)
    } else {
        Reading {
            word: Word::Operand,
            taken: Taken::Nothing,
            recursive: false,
        }
    };
    match reading.word {
        Word::Flag => {}
        Word::OptionsEnd | Word::Operand | Word::Awaiting(_) | Word::Listing | Word::Invalid => {
            assert_eq!(
                reading.taken,
                Taken::Nothing,
                "only a flag holding its value names a pattern or recursion"
            );
        }
    }
    if reading.recursive {
        assert_ne!(reading.word, Word::Operand, "only a flag names recursion");
    }
    reading
}

fn long_flag_of(text: &str, flags: &Flags) -> Reading {
    let (flag, joined) = match text.split_once(VALUE_JOINER) {
        Some((flag, joined)) => (flag, Some(joined)),
        None => (text, None),
    };
    assert!(flag.len() <= text.len(), "the flag stands in its word");
    if flags.listing_long.contains(&flag) {
        return Reading {
            word: Word::Listing,
            taken: Taken::Nothing,
            recursive: false,
        };
    }
    let recursive = flags.recursive_long.contains(&flag);
    let (word, taken) = match (value_of_long(flag, flags), joined) {
        (None, _) => (Word::Flag, Taken::Nothing),
        (Some(value), Some(joined)) => (Word::Flag, taken(value, Some(joined))),
        (Some(value), None) => (Word::Awaiting(value), Taken::Nothing),
    };
    if recursive {
        assert_eq!(word, Word::Flag, "a recursive flag takes no value");
    }
    Reading {
        word,
        taken,
        recursive,
    }
}

fn value_of_long(flag: &str, flags: &Flags) -> Option<Value> {
    assert!(
        flag.starts_with(LONG_OPENING),
        "a long flag opens with two dashes"
    );
    let valued = flags.valued_long.contains(&flag);
    if flags.directories_long.contains(&flag) {
        assert!(valued, "the directories flag takes a value");
        Some(Value::Directories)
    } else if PATTERN_LONG.contains(&flag) {
        assert!(valued, "a flag naming a pattern takes a value");
        if flag == REGEXP_LONG {
            Some(Value::Pattern)
        } else {
            Some(Value::PatternFile)
        }
    } else if valued {
        Some(Value::Other)
    } else {
        None
    }
}

fn value_of_short(flag: char, flags: &Flags) -> Option<Value> {
    let valued = flags.valued_short.contains(&flag);
    if valued {
        assert!(
            !flags.listing_short.contains(&flag),
            "a listing flag takes no value"
        );
    }
    if flags.directories_short.contains(&flag) {
        assert!(valued, "the directories flag takes a value");
        Some(Value::Directories)
    } else if PATTERN_SHORT.contains(&flag) {
        assert!(valued, "a flag naming a pattern takes a value");
        if flag == REGEXP_SHORT {
            Some(Value::Pattern)
        } else {
            Some(Value::PatternFile)
        }
    } else if valued {
        Some(Value::Other)
    } else {
        None
    }
}

fn cluster_of(run: &str, flags: &Flags) -> Reading {
    assert!(!run.is_empty(), "a run of short flags holds one");
    assert!(!run.starts_with(SHORT_OPENING), "a long flag is read apart");
    let mut recursive = false;
    for (offset, flag) in run.char_indices() {
        if flag == SHORT_OPENING {
            assert!(offset > 0, "a run's first dash opens a long flag");
            return Reading {
                word: Word::Invalid,
                taken: Taken::Nothing,
                recursive,
            };
        }
        if flags.listing_short.contains(&flag) {
            return Reading {
                word: Word::Listing,
                taken: Taken::Nothing,
                recursive,
            };
        }
        if flags.recursive_short.contains(&flag) {
            recursive = true;
        }
        if let Some(value) = value_of_short(flag, flags) {
            let Some(after) = offset.checked_add(flag.len_utf8()) else {
                unreachable!("an offset within a word stays below usize::MAX")
            };
            let Some(text) = run.get(after..) else {
                unreachable!("a character boundary follows each character")
            };
            let (word, taken) = if text.is_empty() {
                (Word::Awaiting(value), Taken::Nothing)
            } else {
                (Word::Flag, taken(value, Some(text)))
            };
            return Reading {
                word,
                taken,
                recursive,
            };
        }
    }
    Reading {
        word: Word::Flag,
        taken: Taken::Nothing,
        recursive,
    }
}

fn taken(value: Value, text: Option<&str>) -> Taken {
    let taken = match value {
        Value::Pattern => Taken::Pattern(text.map(str::to_owned)),
        Value::PatternFile => Taken::Pattern(None),
        Value::Directories => {
            if text == Some(DIRECTORIES_RECURSE) {
                Taken::Recursion
            } else {
                Taken::Nothing
            }
        }
        Value::Other => Taken::Nothing,
    };
    match &taken {
        Taken::Pattern(pattern) => {
            assert!(
                pattern.is_none() || pattern.as_deref() == text,
                "a pattern taken is the value's text or unknown"
            );
        }
        Taken::Recursion => {
            assert_eq!(
                value,
                Value::Directories,
                "only a directories action recurses"
            );
        }
        Taken::Nothing => assert!(
            matches!(value, Value::Other | Value::Directories),
            "a pattern's value is taken"
        ),
    }
    taken
}

#[cfg(test)]
mod tests;
