use claude_code_transcript::store::{AgentType, Thread};

use super::Searches;
use crate::Full;
use crate::facts::{Facts, Next, SearchCall};
use crate::search::{Pattern, Scope, Search};
use crate::tally::GROUPS_MAX;

const THREAD_HEADER: &str = "thread\tpattern\tscope\tsearches\n";
const NEXT_HEADER: &str = "pattern\tscope\tnext\tsearches\n";

fn subagent(agent_type: &str) -> Thread {
    Thread::Subagent {
        agent_id: "a1".to_owned(),
        agent_type: AgentType::Named(agent_type.to_owned()),
    }
}

fn searches(calls: &[(Pattern, Scope, Next)]) -> Facts {
    let searches = calls
        .iter()
        .map(|(pattern, scope, next)| SearchCall {
            search: Search {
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
            (Pattern::Other, Scope::Tree, Next::NoCall),
            (Pattern::Identifier, Scope::CodeFiles, Next::Show),
            (Pattern::Identifier, Scope::CodeFiles, Next::RangeRead),
        ]);
        let explore = searches(&[
            (Pattern::Declaration, Scope::OtherFiles, Next::ReadWhole),
            (Pattern::Identifier, Scope::CodeFiles, Next::Show),
        ]);
        tally.take(&subagent("Explore"), &explore).unwrap();
        tally.take(&Thread::Main, &main).unwrap();

        assert_eq!(
            tally.tables(),
            "thread\tpattern\tscope\tsearches\n\
             main\tidentifier\tcode files\t2\n\
             main\tother\ttree\t1\n\
             Explore\tidentifier\tcode files\t1\n\
             Explore\tdeclaration\tother files\t1\n\
             \n\
             pattern\tscope\tnext\tsearches\n\
             identifier\tcode files\texcerpt show\t2\n\
             identifier\tcode files\trange read\t1\n\
             declaration\tother files\tRead whole\t1\n\
             other\ttree\tnone\t1\n"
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
                Next::RangeRead,
                "qualified\tother files\trange read",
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
            tally
                .take(&Thread::Main, &searches(&[(pattern, scope, next)]))
                .unwrap();

            let expected = format!("{NEXT_HEADER}{named}\t1\n");
            assert!(tally.tables().ends_with(&expected), "{named}");
        }
    }
}

mod given_more_groups_than_the_bound {
    use super::*;

    #[test]
    fn when_the_group_past_it_is_counted_then_the_tally_is_full() {
        let one = searches(&[(Pattern::Identifier, Scope::Tree, Next::Show)]);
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
                made.push((pattern, scope, Next::Show));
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
