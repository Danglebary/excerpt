use super::{Pattern, Program, Scope, Search, search_of};

const fn search(pattern: Pattern, scope: Scope) -> (Pattern, Scope) {
    (pattern, scope)
}

fn kind_of(command: &str) -> Option<(Pattern, Scope)> {
    let search = search_of(command)?;
    Some((search.pattern, search.scope))
}

const fn uses(pattern: Pattern, scope: Scope) -> Search {
    Search {
        program: Program::Uses,
        pattern,
        scope,
    }
}

mod given_a_command_naming_its_paths {
    use super::*;

    #[test]
    fn when_its_search_is_read_then_the_scope_follows_the_paths() {
        let rows = [
            ("rg foo", Scope::Tree),
            ("rg foo src/plan.rs", Scope::CodeFiles),
            ("rg foo src/a.rs src/b.ts src/c.tsx", Scope::CodeFiles),
            ("rg foo src", Scope::Tree),
            ("rg foo src/", Scope::Tree),
            ("rg foo .", Scope::Tree),
            ("rg foo ..", Scope::Tree),
            ("rg foo 'docs/*.md'", Scope::Tree),
            ("rg foo 'src/{a,b}.md'", Scope::Tree),
            ("rg foo \"$DIRECTORY\"", Scope::Tree),
            ("rg foo README.md", Scope::OtherFiles),
            ("rg foo README.md src/plan.rs", Scope::OtherFiles),
            ("rg foo README.md src", Scope::Tree),
            ("grep -rn foo src", Scope::Tree),
            ("rg -A 3 foo src/plan.rs", Scope::CodeFiles),
            ("rg -g '*.rs' foo", Scope::Tree),
            ("rg --type rust foo", Scope::Tree),
            ("grep -c foo - src/plan.rs", Scope::CodeFiles),
            ("rg foo - src", Scope::Tree),
            ("rg foo src/plan.rs -", Scope::CodeFiles),
        ];

        for (command, scope) in rows {
            assert_eq!(
                kind_of(command),
                Some(search(Pattern::Identifier, scope)),
                "{command}"
            );
        }
    }
}

mod given_a_command_naming_its_pattern {
    use super::*;

    #[test]
    fn when_its_search_is_read_then_the_pattern_is_judged_by_its_shape() {
        let rows = [
            ("rg plan src", Pattern::Identifier),
            ("rg '\\bplan\\b' src", Pattern::Identifier),
            ("rg 'plan\\(' src", Pattern::Identifier),
            ("rg 'plan(' src", Pattern::Identifier),
            ("rg '\\<plan\\>' src", Pattern::Identifier),
            ("rg _private src", Pattern::Identifier),
            ("rg fn src", Pattern::Identifier),
            ("rg --regexp=plan src", Pattern::Identifier),
            ("rg 42 src", Pattern::Other),
            ("rg _ src", Pattern::Other),
            ("rg 'fn plan' src", Pattern::Declaration),
            ("rg 'pub fn plan\\(' src", Pattern::Declaration),
            ("rg 'class Service' src", Pattern::Declaration),
            ("rg 'fn\\s+plan' src", Pattern::Declaration),
            ("rg '^\\s*fn plan' src", Pattern::Declaration),
            ("rg 'struct  Plan' src", Pattern::Declaration),
            ("rg 'call plan' src", Pattern::Other),
            ("rg 'Query::parse' src", Pattern::Qualified),
            ("rg 'self\\.name' src", Pattern::Qualified),
            ("rg 'self.name' src", Pattern::Qualified),
            ("rg '\\bitem::Kind::of\\b' src", Pattern::Qualified),
            ("rg 'Query::' src", Pattern::Other),
            ("rg '\\b(foo|bar)\\b' src", Pattern::Alternation),
            ("grep 'foo\\|bar' src", Pattern::Alternation),
            ("rg '(?:foo|bar)' src", Pattern::Alternation),
            ("grep '\\(foo\\|bar\\)' src", Pattern::Alternation),
            ("rg 'foo|bar|baz' src", Pattern::Alternation),
            ("rg -e foo -e bar src", Pattern::Alternation),
            ("rg -e foo -e 'bar baz' src", Pattern::Other),
            ("rg 'foo|' src", Pattern::Other),
            ("rg '(foo|bar' src", Pattern::Other),
            ("rg \"$PATTERN\" src", Pattern::Other),
            ("rg -e foo -e \"$PATTERN\" src", Pattern::Other),
            ("rg -f patterns.txt src", Pattern::Other),
            ("rg 'fn plan.*' src", Pattern::Other),
            ("rg 'TODO:' src", Pattern::Other),
            ("rg -- -foo src", Pattern::Other),
        ];

        for (command, pattern) in rows {
            assert_eq!(
                kind_of(command),
                Some(search(pattern, Scope::Tree)),
                "{command}"
            );
        }
    }
}

mod given_a_command_holding_several_programs {
    use super::*;

    #[test]
    fn when_its_search_is_read_then_the_first_search_reading_files_is_judged() {
        let rows = [
            ("cargo test | rg FAILED", None),
            ("cat src/plan.rs | grep -n plan", None),
            (
                "cd src && rg plan plan.rs",
                Some(search(Pattern::Identifier, Scope::CodeFiles)),
            ),
            (
                "rg plan src | head -20",
                Some(search(Pattern::Identifier, Scope::Tree)),
            ),
            (
                "git log | grep fix; rg plan src/plan.rs",
                Some(search(Pattern::Identifier, Scope::CodeFiles)),
            ),
            ("ls -la", None),
            ("echo grep", None),
            ("grep_tool plan src", None),
            ("", None),
        ];

        for (command, expected) in rows {
            assert_eq!(kind_of(command), expected, "{command}");
        }
    }
}

mod given_a_command_whose_searcher_reads_no_files {
    use super::*;

    #[test]
    fn when_its_search_is_read_then_none_is_found() {
        let rows = [
            "rg --files | rg plan",
            "rg --files src",
            "rg --type-list",
            "rg --version",
            "grep --help",
            "grep -q plan <<< \"$x\"",
            "grep plan < src/a.rs",
            "grep plan <<'EOF'\nfoo\nEOF",
            "rg plan <<< \"$x\"",
            "grep plan",
            "grep -n plan",
            "ls -l | grep \"-rw-r--r--\"",
            "grep -1-",
            "grep -rn \"-Wl,-rpath\" .",
            "rg -n- foo src",
            "grep -c foo -",
            "grep -r foo -",
            "rg foo - -",
            "rg foo < list.txt",
            "rg foo 0< list.txt",
            "cat f | rg foo",
            "python3 - <<'EOF' | rg error\nprint(1)\nEOF",
            "cat <<'EOF' | rg -n 'fn \\w+'\nx\nEOF",
            "cat <<'EOF' | sort | rg foo\nx\nEOF",
            "cat f | (rg foo)",
            "{ rg foo; } < list.txt",
            "cat f | while read l; do rg plan; done",
            "while read l; do rg plan; done < f",
            "cat f | { ! rg plan; }",
            "grep -d skip foo",
        ];

        for command in rows {
            assert_eq!(kind_of(command), None, "{command}");
        }
    }
}

mod given_a_command_running_a_searcher {
    use super::*;

    #[test]
    fn when_its_search_is_read_then_the_program_is_the_searcher() {
        let rows = [
            ("rg plan src", Program::Rg),
            ("grep -rn plan src", Program::Grep),
            ("egrep -rn plan src", Program::Grep),
            ("fgrep -rn plan src", Program::Grep),
            ("excerpt uses plan src", Program::Uses),
            ("just excerpt uses plan src", Program::Uses),
            ("just run uses plan src", Program::Uses),
            ("cargo test | rg FAILED; excerpt uses plan", Program::Uses),
        ];

        for (command, program) in rows {
            let found = search_of(command).map(|search| search.program);
            assert_eq!(found, Some(program), "{command}");
        }
    }
}

mod given_an_excerpt_uses_command {
    use super::*;

    #[test]
    fn when_its_search_is_read_then_the_name_is_the_pattern_and_the_paths_the_scope() {
        let rows = [
            ("excerpt uses plan", uses(Pattern::Identifier, Scope::Tree)),
            (
                "just excerpt uses plan",
                uses(Pattern::Identifier, Scope::Tree),
            ),
            ("just run uses plan", uses(Pattern::Identifier, Scope::Tree)),
            (
                "excerpt uses plan src/plan.rs",
                uses(Pattern::Identifier, Scope::CodeFiles),
            ),
            (
                "just excerpt uses plan src/a.rs src/b.ts",
                uses(Pattern::Identifier, Scope::CodeFiles),
            ),
            (
                "excerpt uses plan src",
                uses(Pattern::Identifier, Scope::Tree),
            ),
            (
                "excerpt uses plan README.md",
                uses(Pattern::Identifier, Scope::OtherFiles),
            ),
            (
                "excerpt uses Query::parse src",
                uses(Pattern::Qualified, Scope::Tree),
            ),
            (
                "excerpt uses \"$NAME\" src/plan.rs",
                uses(Pattern::Other, Scope::CodeFiles),
            ),
            (
                "excerpt uses plan src/plan.rs | head -20",
                uses(Pattern::Identifier, Scope::CodeFiles),
            ),
        ];

        for (command, expected) in rows {
            assert_eq!(search_of(command), Some(expected), "{command}");
        }
    }

    #[test]
    fn when_it_resumes_after_a_place_then_the_place_is_neither_name_nor_path() {
        let rows = [
            (
                "excerpt uses plan --after src/a.rs:12",
                uses(Pattern::Identifier, Scope::Tree),
            ),
            (
                "excerpt uses plan src/plan.rs --after src/plan.rs:12",
                uses(Pattern::Identifier, Scope::CodeFiles),
            ),
            (
                "just excerpt uses --after src/a.rs:12 plan src/plan.rs",
                uses(Pattern::Identifier, Scope::CodeFiles),
            ),
            (
                "just run uses --after src/a.rs:12 plan src/plan.rs",
                uses(Pattern::Identifier, Scope::CodeFiles),
            ),
            (
                "excerpt uses plan src --after \"$PLACE\"",
                uses(Pattern::Identifier, Scope::Tree),
            ),
            (
                "excerpt uses --after=src/a.rs:12 plan",
                uses(Pattern::Identifier, Scope::Tree),
            ),
            (
                "excerpt uses plan --after src/a.rs:12 -- src/plan.rs",
                uses(Pattern::Identifier, Scope::CodeFiles),
            ),
        ];

        for (command, expected) in rows {
            assert_eq!(search_of(command), Some(expected), "{command}");
        }
    }

    #[test]
    fn when_the_grammar_refuses_it_then_none_is_found() {
        let rows = [
            "excerpt uses",
            "just excerpt uses",
            "just run uses",
            "excerpt uses --after src/a.rs:12",
            "excerpt uses plan --after",
            "excerpt uses --bogus plan",
            "excerpt uses plan --after src/a.rs",
            "excerpt uses plan --after a.rs:0",
            "excerpt uses plan --after a.rs:1 --after a.rs:2",
            "excerpt uses 'fn plan'",
        ];

        for command in rows {
            assert_eq!(search_of(command), None, "{command}");
        }
    }

    #[test]
    fn when_it_runs_another_subcommand_then_none_is_found() {
        let rows = [
            "excerpt show plan src/uses.rs",
            "excerpt outline src/uses.rs",
            "just run show plan src/uses.rs",
            "just run",
            "just uses plan",
            "just check run uses plan",
            "echo run uses plan",
            "echo uses plan",
            "cat src/uses.rs",
        ];

        for command in rows {
            assert_eq!(search_of(command), None, "{command}");
        }
    }
}

mod given_a_command_whose_searcher_reads_the_tree_unnamed {
    use super::*;

    #[test]
    fn when_its_search_is_read_then_the_tree_is_its_scope() {
        let rows = [
            ("rg plan", Pattern::Identifier),
            ("rg plan > out.txt", Pattern::Identifier),
            ("grep -r plan", Pattern::Identifier),
            ("grep -R plan", Pattern::Identifier),
            ("grep --recursive plan", Pattern::Identifier),
            ("grep -rn plan | head", Pattern::Identifier),
            ("grep plan src < a.txt", Pattern::Identifier),
            ("cat f | grep -r plan", Pattern::Identifier),
            ("grep -r plan < /dev/null", Pattern::Identifier),
            ("grep -r plan <<< \"$x\"", Pattern::Identifier),
            ("rg plan < /dev/null", Pattern::Identifier),
            ("rg plan 0</dev/null", Pattern::Identifier),
            ("grep -d recurse plan", Pattern::Identifier),
            ("grep --directories=recurse plan", Pattern::Identifier),
            ("(cd x && rg plan) | head", Pattern::Identifier),
            ("a && rg plan", Pattern::Identifier),
            (
                "cat > f <<'EOF' && rg plan | head\nx\nEOF",
                Pattern::Identifier,
            ),
        ];

        for (command, pattern) in rows {
            assert_eq!(
                kind_of(command),
                Some(search(pattern, Scope::Tree)),
                "{command}"
            );
        }
    }
}
