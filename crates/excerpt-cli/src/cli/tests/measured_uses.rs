use std::collections::BTreeSet;
use std::ffi::OsString;
use std::thread;

use clap::CommandFactory;
use excerpt_measure::uses_arguments::{UsesArguments, uses_arguments};

use super::super::{Answer, Arguments, Command, TOOL, answer};

const USES: &str = "uses";
const PLACE: &str = "a.rs:1";
const WORDS_MAX: usize = 4;
const FIXED_WORDS: [&str; 8] = ["", "-", "--", "--after=a.rs", "--all", "-x", "12", PLACE];

fn flags_of_uses() -> Vec<String> {
    let mut program = Arguments::command();
    program.build();
    let uses = program.find_subcommand(USES).unwrap();
    let mut flags = Vec::new();
    for argument in uses.get_arguments() {
        if let Some(long) = argument.get_long() {
            flags.push(format!("--{long}"));
            if argument.get_action().takes_values() {
                flags.push(format!("--{long}={PLACE}"));
            }
        }
        if let Some(short) = argument.get_short() {
            flags.push(format!("-{short}"));
        }
    }
    flags
}

fn alphabet() -> Vec<String> {
    let mut words: BTreeSet<String> = FIXED_WORDS.map(str::to_owned).into();
    words.extend(flags_of_uses());
    words.into_iter().collect()
}

fn read_by_the_program(words: &[String]) -> Option<UsesArguments> {
    let mut arguments = vec![OsString::from(TOOL), OsString::from(USES)];
    arguments.extend(words.iter().map(OsString::from));
    match answer(&arguments) {
        Answer::Run {
            command: Command::Uses { name, paths, .. },
        } => Some(UsesArguments {
            name: Some(name),
            paths: paths.into_iter().map(Some).collect(),
        }),
        Answer::Run { command } => panic!("{words:?} runs {command:?}"),
        Answer::Display { .. } | Answer::Usage { .. } => None,
    }
}

fn read_by_the_measure(words: &[String]) -> Option<UsesArguments> {
    let words: Vec<Option<String>> = words.iter().cloned().map(Some).collect();
    uses_arguments(&words)
}

fn compare_every_list_opening_with(first: &str, alphabet: &[String]) -> usize {
    let mut taken = 0_usize;
    let mut lists = vec![vec![first.to_owned()]];
    for word_count in 1..=WORDS_MAX {
        let mut longer = Vec::new();
        for list in &lists {
            let expected = read_by_the_program(list);
            assert_eq!(read_by_the_measure(list), expected, "{list:?}");
            if expected.is_some() {
                taken = taken.checked_add(1).unwrap();
            }
            if word_count < WORDS_MAX {
                for word in alphabet {
                    let mut extended = list.clone();
                    extended.push(word.clone());
                    longer.push(extended);
                }
            }
        }
        lists = longer;
    }
    taken
}

mod given_every_list_of_a_few_words {
    use super::*;

    #[test]
    fn when_read_after_uses_then_the_measure_reads_what_the_program_reads() {
        let alphabet = alphabet();
        assert_eq!(read_by_the_measure(&[]), read_by_the_program(&[]));

        let taken: usize = thread::scope(|scope| {
            let mut comparisons = Vec::new();
            for first in &alphabet {
                let compare = || compare_every_list_opening_with(first, &alphabet);
                comparisons.push(scope.spawn(compare));
            }
            comparisons
                .into_iter()
                .map(|comparison| comparison.join().unwrap())
                .sum()
        });

        assert!(taken > 0, "the program takes some of the lists");
    }
}
