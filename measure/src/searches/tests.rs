use claude_code_transcript::store::{AgentType, Thread};

use super::Searches;
use crate::Full;
use crate::facts::{Facts, Next, SearchCall};
use crate::search::{Pattern, Program, Scope, Search};
use crate::tally::GROUPS_MAX;

const THREAD_HEADER: &str = "thread\tprogram\tpattern\tscope\tsearches\n";
const NEXT_HEADER: &str = "program\tpattern\tscope\tnext\tsearches\n";

fn subagent(agent_type: &str) -> Thread {
    Thread::Subagent {
        agent_id: "a1".to_owned(),
        agent_type: AgentType::Named(agent_type.to_owned()),
    }
}

fn searches(calls: &[(Program, Pattern, Scope, Next)]) -> Facts {
    let searches = calls
        .iter()
        .map(|(program, pattern, scope, next)| SearchCall {
            search: Search {
                program: *program,
                pattern: *pattern,
                scope: *scope,
            },
            next: *next,
        })
        .collect();
    Facts {
        searches,
        ..Facts::default()
    }
}

mod given_transcripts {
    use super::*;

    #[test]
    fn when_tabled_then_each_thread_and_each_next_call_counts_its_searches() {
        let mut tally = Searches::new();
        let main = searches(&[
            (Program::Rg, Pattern::Other, Scope::Tree, Next::NoCall),
            (
                Program::Rg,
                Pattern::Identifier,
                Scope::CodeFiles,
                Next::Show,
            ),
            (
                Program::Rg,
                Pattern::Identifier,
                Scope::CodeFiles,
                Next::ShellRead,
            ),
        ]);
        let explore = searches(&[
            (
                Program::Rg,
                Pattern::Declaration,
                Scope::OtherFiles,
                Next::ReadWhole,
            ),
            (
                Program::Rg,
                Pattern::Identifier,
                Scope::CodeFiles,
                Next::Show,
            ),
        ]);
        tally.take(&subagent("Explore"), &explore).unwrap();
        tally.take(&Thread::Main, &main).unwrap();

        assert_eq!(
            tally.tables(),
            "thread\tprogram\tpattern\tscope\tsearches\n\
             main\trg\tidentifier\tcode files\t2\n\
             main\trg\tother\ttree\t1\n\
             Explore\trg\tidentifier\tcode files\t1\n\
             Explore\trg\tdeclaration\tother files\t1\n\
             \n\
             program\tpattern\tscope\tnext\tsearches\n\
             rg\tidentifier\tcode files\texcerpt show\t2\n\
             rg\tidentifier\tcode files\tshell read\t1\n\
             rg\tdeclaration\tother files\tRead whole\t1\n\
             rg\tother\ttree\tnone\t1\n"
        );
    }

    #[test]
    fn when_programs_search_alike_then_each_program_is_its_own_row() {
        let mut tally = Searches::new();
        let main = searches(&[
            (Program::Uses, Pattern::Identifier, Scope::Tree, Next::Show),
            (Program::Grep, Pattern::Identifier, Scope::Tree, Next::Uses),
            (Program::Rg, Pattern::Identifier, Scope::Tree, Next::Uses),
            (Program::Uses, Pattern::Identifier, Scope::Tree, Next::Show),
        ]);
        tally.take(&Thread::Main, &main).unwrap();

        assert_eq!(
            tally.tables(),
            "thread\tprogram\tpattern\tscope\tsearches\n\
             main\trg\tidentifier\ttree\t1\n\
             main\tgrep\tidentifier\ttree\t1\n\
             main\texcerpt uses\tidentifier\ttree\t2\n\
             \n\
             program\tpattern\tscope\tnext\tsearches\n\
             rg\tidentifier\ttree\texcerpt uses\t1\n\
             grep\tidentifier\ttree\texcerpt uses\t1\n\
             excerpt uses\tidentifier\ttree\texcerpt show\t2\n"
        );
    }

    #[test]
    fn when_none_made_a_search_then_the_tables_are_their_headers() {
        let mut tally = Searches::new();
        tally.take(&Thread::Main, &Facts::default()).unwrap();

        let headers = format!("{THREAD_HEADER}\n{NEXT_HEADER}");
        assert_eq!(tally.tables(), headers);
    }
}

mod given_every_name {
    use super::*;

    #[test]
    fn when_tabled_then_each_pattern_scope_and_next_is_named() {
        let rows = [
            (
                Pattern::Identifier,
                Scope::CodeFiles,
                Next::Uses,
                "identifier\tcode files\texcerpt uses",
            ),
            (
                Pattern::Identifier,
                Scope::CodeFiles,
                Next::Show,
                "identifier\tcode files\texcerpt show",
            ),
            (
                Pattern::Alternation,
                Scope::Tree,
                Next::Outline,
                "alternation\ttree\texcerpt outline",
            ),
            (
                Pattern::Qualified,
                Scope::OtherFiles,
                Next::ShellRead,
                "qualified\tother files\tshell read",
            ),
            (
                Pattern::Declaration,
                Scope::CodeFiles,
                Next::Search,
                "declaration\tcode files\tsearch",
            ),
            (
                Pattern::Other,
                Scope::CodeFiles,
                Next::ReadRanged,
                "other\tcode files\tRead range",
            ),
            (
                Pattern::Other,
                Scope::CodeFiles,
                Next::ReadWhole,
                "other\tcode files\tRead whole",
            ),
            (
                Pattern::Other,
                Scope::CodeFiles,
                Next::Edit,
                "other\tcode files\tedit",
            ),
            (
                Pattern::Other,
                Scope::CodeFiles,
                Next::Other,
                "other\tcode files\tother",
            ),
            (
                Pattern::Other,
                Scope::CodeFiles,
                Next::NoCall,
                "other\tcode files\tnone",
            ),
        ];
        for (pattern, scope, next, named) in rows {
            let mut tally = Searches::new();
            let one = searches(&[(Program::Rg, pattern, scope, next)]);
            tally.take(&Thread::Main, &one).unwrap();

            let expected = format!("{NEXT_HEADER}rg\t{named}\t1\n");
            assert!(tally.tables().ends_with(&expected), "{named}");
        }
    }

    #[test]
    fn when_tabled_then_each_program_is_named() {
        let rows = [
            (Program::Rg, "rg"),
            (Program::Grep, "grep"),
            (Program::Uses, "excerpt uses"),
        ];
        for (program, named) in rows {
            let mut tally = Searches::new();
            let one = searches(&[(program, Pattern::Other, Scope::Tree, Next::Other)]);
            tally.take(&Thread::Main, &one).unwrap();

            let expected = format!("{NEXT_HEADER}{named}\tother\ttree\tother\t1\n");
            assert!(tally.tables().ends_with(&expected), "{named}");
        }
    }
}

mod given_more_groups_than_the_bound {
    use super::*;

    #[test]
    fn when_the_group_past_it_is_counted_then_the_tally_is_full() {
        let one = searches(&[(Program::Rg, Pattern::Identifier, Scope::Tree, Next::Show)]);
        let mut tally = Searches::new();
        for index in 0..GROUPS_MAX {
            let thread = subagent(&format!("type-{index}"));
            tally.take(&thread, &one).unwrap();
        }

        let past = tally.take(&subagent("one-more"), &one);

        assert_eq!(past, Err(Full::Groups));
    }
}

mod given_threads_searching_every_pattern_and_scope {
    use super::*;

    const PATTERNS: [Pattern; 5] = [
        Pattern::Identifier,
        Pattern::Alternation,
        Pattern::Qualified,
        Pattern::Declaration,
        Pattern::Other,
    ];
    const SCOPES: [Scope; 3] = [Scope::CodeFiles, Scope::Tree, Scope::OtherFiles];
    const THREAD_COUNT: usize = 8;
    const THREAD_TABLE_LINES: usize = 121;

    #[test]
    fn when_their_rows_pass_the_group_bound_then_every_search_is_counted() {
        let mut made = Vec::new();
        for pattern in PATTERNS {
            for scope in SCOPES {
                made.push((Program::Rg, pattern, scope, Next::Show));
            }
        }
        let every = searches(&made);
        let mut tally = Searches::new();
        for index in 0..THREAD_COUNT {
            let thread = subagent(&format!("type-{index}"));
            let taken = tally.take(&thread, &every);
            assert_eq!(taken, Ok(()), "thread {index}");
        }

        let tables = tally.tables();

        let Some((thread_table, _)) = tables.split_once("\n\n") else {
            unreachable!("the two tables are parted by a blank line");
        };
        let thread_lines = thread_table.lines();
        let thread_line_count = thread_lines.count();
        assert_eq!(thread_line_count, THREAD_TABLE_LINES);
    }
}
