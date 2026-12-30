use alloc::string::String;
use alloc::vec::Vec;

use crate::guard::{Verdict, verdict};

fn rewritten(command: &str) -> Option<String> {
    match verdict(command) {
        Verdict::Rewrite(rewrite) => Some(rewrite.command),
        Verdict::Allow | Verdict::Deny(_) => None,
    }
}

fn assert_rewritten(rows: &[(&str, &str)]) {
    for (command, expected) in rows {
        assert_eq!(rewritten(command).as_deref(), Some(*expected), "{command}");
        assert_eq!(verdict(expected), Verdict::Allow, "{expected}");
    }
}

fn assert_refused(commands: &[&str]) {
    for command in commands {
        let judged = verdict(command);
        assert!(
            matches!(judged, Verdict::Deny(_)),
            "{command} is refused, not {judged:?}"
        );
    }
}

mod given_a_whole_file_read {
    use super::*;

    #[test]
    fn when_judged_then_it_becomes_an_outline() {
        assert_rewritten(&[
            ("cat src/plan.rs", "excerpt outline src/plan.rs"),
            ("cat -n src/plan.rs", "excerpt outline src/plan.rs"),
            ("cat --number a.ts", "excerpt outline a.ts"),
        ]);
    }

    #[test]
    fn when_judged_naming_several_code_files_then_it_becomes_an_outline_of_each() {
        assert_rewritten(&[
            ("cat a.rs b.ts", "excerpt outline a.rs b.ts"),
            ("cat -n a.rs b.ts", "excerpt outline a.rs b.ts"),
        ]);
    }

    #[test]
    fn when_judged_naming_a_file_excerpt_does_not_read_beside_them_then_it_is_refused() {
        assert_refused(&["cat README.md a.rs", "cat a.rs Cargo.toml", "cat a.rs -"]);
    }

    #[test]
    fn when_judged_carrying_another_flag_then_it_is_refused() {
        assert_refused(&["cat -A a.rs", "cat -s a.rs", "cat -- a.rs", "cat a.rs -n"]);
    }
}

mod given_a_sed_line_range {
    use super::*;

    #[test]
    fn when_judged_then_it_becomes_a_show_of_the_range() {
        assert_rewritten(&[
            ("sed -n 10,50p a.ts", "excerpt show a.ts:10-50"),
            ("sed -n '10,50p' a.ts", "excerpt show a.ts:10-50"),
            ("sed -n \"10,50p\" a.ts", "excerpt show a.ts:10-50"),
            ("sed -n 12p a.ts", "excerpt show a.ts:12-12"),
            ("sed -n '5,+10p' a.ts", "excerpt show a.ts:5-15"),
            ("sed -n '100,$p' a.ts", "excerpt show a.ts:100-"),
            ("sed -n '$p' a.ts", "excerpt show a.ts:-1"),
            ("sed --quiet 1,5p a.ts", "excerpt show a.ts:1-5"),
            ("sed --silent 1,5p a.ts", "excerpt show a.ts:1-5"),
            ("gsed -n 1,5p a.ts", "excerpt show a.ts:1-5"),
        ]);
    }

    #[test]
    fn when_judged_quitting_at_or_past_the_range_s_end_then_the_quit_is_dropped() {
        assert_rewritten(&[
            ("sed -n '1,40p;40q' a.ts", "excerpt show a.ts:1-40"),
            ("sed -n '1,40p; 41q' a.ts", "excerpt show a.ts:1-40"),
        ]);
    }

    #[test]
    fn when_judged_running_any_other_script_then_it_is_refused() {
        assert_refused(&[
            "sed -n '/fn plan/,/^}/p' a.rs",
            "sed -n '10,/^}/p' a.rs",
            "sed -n '/fn plan/,$p' a.rs",
            "sed -n '10,20p;40,50p' a.rs",
            "sed -n '1,40p;20q' a.rs",
            "sed -n '40q;1,40p' a.rs",
            "sed -n '1,$p;40q' a.rs",
            "sed -n 50,10p a.rs",
            "sed -n 0,10p a.rs",
            "sed -n '$,10p' a.rs",
            "sed -n 1,99999999999999999999p a.rs",
            "sed -n '9,+18446744073709551615p' a.rs",
        ]);
    }

    #[test]
    fn when_judged_spelling_its_flags_another_way_then_it_is_refused() {
        assert_refused(&[
            "sed -n -e 1,5p a.rs",
            "sed -ne 1,5p a.rs",
            "sed -En 1,5p a.rs",
            "sed -nz 1,5p a.rs",
            "sed -n -s 1,5p a.rs",
            "sed -n --expression=1,5p a.rs",
            "sed -n 1,5p -- a.rs",
        ]);
    }

    #[test]
    fn when_judged_reading_several_files_then_it_is_refused() {
        assert_refused(&["sed -n 1,5p a.rs b.rs", "sed -n 1,5p a.txt b.rs"]);
    }
}

mod given_a_head_or_a_tail {
    use super::*;

    #[test]
    fn when_judged_then_it_becomes_a_show_of_its_lines() {
        assert_rewritten(&[
            ("head a.ts", "excerpt show a.ts:1-10"),
            ("head -40 a.ts", "excerpt show a.ts:1-40"),
            ("head -n 40 a.ts", "excerpt show a.ts:1-40"),
            ("head -n40 a.ts", "excerpt show a.ts:1-40"),
            ("head --lines=40 a.ts", "excerpt show a.ts:1-40"),
            ("head --lines 40 a.ts", "excerpt show a.ts:1-40"),
            ("tail a.ts", "excerpt show a.ts:-10"),
            ("tail -20 a.ts", "excerpt show a.ts:-20"),
            ("tail -n 20 a.ts", "excerpt show a.ts:-20"),
            ("tail -n20 a.ts", "excerpt show a.ts:-20"),
            ("tail --lines=20 a.ts", "excerpt show a.ts:-20"),
            ("tail -n +20 a.ts", "excerpt show a.ts:20-"),
            ("tail -n+20 a.ts", "excerpt show a.ts:20-"),
        ]);
    }

    #[test]
    fn when_judged_counting_other_than_lines_from_one_end_then_it_is_refused() {
        assert_refused(&[
            "head -c 100 a.rs",
            "tail -c 100 a.rs",
            "head -n -5 a.rs",
            "head -n +5 a.rs",
            "head -n 5k a.rs",
            "head -n 0 a.rs",
            "tail -n 0 a.rs",
            "tail -n +0 a.rs",
            "tail -n -5 a.rs",
            "tail +5 a.rs",
            "head -q -n 5 a.rs",
            "head a.rs -n 5",
            "head -n 99999999999999999999 a.rs",
        ]);
    }

    #[test]
    fn when_judged_reading_several_files_then_it_is_refused() {
        assert_refused(&["head -5 a.rs b.rs", "tail -n 5 a.rs README.md"]);
    }
}

mod given_an_awk_line_number_read {
    use super::*;

    #[test]
    fn when_judged_selecting_one_range_then_it_becomes_a_show_of_it() {
        assert_rewritten(&[
            ("awk 'NR>=10 && NR<=40' a.ts", "excerpt show a.ts:10-40"),
            ("awk 'NR>=10&&NR<=40' a.ts", "excerpt show a.ts:10-40"),
            ("awk 'NR>10 && NR<40' a.ts", "excerpt show a.ts:11-39"),
            ("awk '10<=NR && 40>=FNR' a.ts", "excerpt show a.ts:10-40"),
            ("awk 'NR==5' a.ts", "excerpt show a.ts:5-5"),
            ("awk 'NR==5 {print; exit}' a.ts", "excerpt show a.ts:5-5"),
            ("awk 'NR<=20' a.ts", "excerpt show a.ts:1-20"),
            ("awk 'FNR<=20' a.mts", "excerpt show a.mts:1-20"),
            ("awk 'NR>1' a.cts", "excerpt show a.cts:2-"),
            ("awk 'NR<=9 {print $0}' a.tsx", "excerpt show a.tsx:1-9"),
            ("awk 'NR>=20' a.ts", "excerpt show a.ts:20-"),
            (
                "awk 'NR>=10 && NR<=16 {print NR\": \"$0}' a.ts",
                "excerpt show a.ts:10-16",
            ),
            ("gawk 'NR<=20' a.ts", "excerpt show a.ts:1-20"),
        ]);
    }

    #[test]
    fn when_judged_selecting_any_other_lines_then_it_is_refused() {
        assert_refused(&[
            "awk 'NR < 5 || NR > 90' a.rs",
            "awk 'NR!=5' a.rs",
            "awk 'NR<1' a.rs",
            "awk 'NR>=40 && NR<=10' a.rs",
            "awk 'NR>=10 {print; exit}' a.rs",
            "awk 'NR==5 {exit; print}' a.rs",
            "awk 'NR>18446744073709551615' a.rs",
        ]);
    }

    #[test]
    fn when_judged_carrying_a_flag_or_another_operand_then_it_is_refused() {
        assert_refused(&[
            "awk -F: 'NR<=20' a.rs",
            "awk 'NR<=20' n=1 a.rs",
            "awk 'NR<=20' a.rs b.rs",
            "awk -- 'NR<=20' a.rs",
        ]);
    }
}

mod given_a_read_mixed_with_other_work {
    use super::*;

    #[test]
    fn when_judged_then_only_the_read_is_replaced() {
        assert_rewritten(&[
            (
                "cd x && grep -n 'a  b' c.md ; sed -n 10,50p a.ts; cat b.ts",
                "cd x && grep -n 'a  b' c.md ; excerpt show a.ts:10-50; excerpt outline b.ts",
            ),
            (
                "cd x && grep -n foo b.ts; sed -n 10,20p a.ts",
                "cd x && grep -n foo b.ts; excerpt show a.ts:10-20",
            ),
            (
                "echo \"é ---\"\nhead -30 a.ts\n\nls",
                "echo \"é ---\"\nexcerpt show a.ts:1-30\n\nls",
            ),
            (
                "rg -n plan src | head -5; cat a.ts",
                "rg -n plan src | head -5; excerpt outline a.ts",
            ),
            (
                "cargo test > log 2>&1 && sed -n 1,10p x.rs && pwd",
                "cargo test > log 2>&1 && excerpt show x.rs:1-10 && pwd",
            ),
        ]);
    }

    #[test]
    fn when_judged_beside_ordinary_commands_then_it_is_replaced() {
        assert_rewritten(&[
            (
                "rg source . ; echo exec eval PATH=x; cat a.ts",
                "rg source . ; echo exec eval PATH=x; excerpt outline a.ts",
            ),
            (
                "printf '%s %b 100%%\\n' x path; cat a.ts",
                "printf '%s %b 100%%\\n' x path; excerpt outline a.ts",
            ),
            (
                "grep -rn \"a\\|b\\.c\" src/*.md '*' ; cat a.ts",
                "grep -rn \"a\\|b\\.c\" src/*.md '*' ; excerpt outline a.ts",
            ),
            (
                "grep -c x < b.md >> log 2>>'my log'; cat a.ts;",
                "grep -c x < b.md >> log 2>>'my log'; excerpt outline a.ts;",
            ),
            (
                "git log --format=%h |\n\twc -l ||\nls >&2; cat a.ts",
                "git log --format=%h |\n\twc -l ||\nls >&2; excerpt outline a.ts",
            ),
        ]);
    }

    #[test]
    fn when_judged_after_a_directory_change_then_its_relative_path_stays_relative() {
        assert_rewritten(&[
            (
                "cat plan.rs; cd src; cat plan.rs",
                "excerpt outline plan.rs; cd src; excerpt outline plan.rs",
            ),
            (
                "cd 'my src' && cat ./plan.rs && cd - && cat ../b.rs",
                "cd 'my src' && excerpt outline ./plan.rs && cd - && excerpt outline ../b.rs",
            ),
        ]);
    }

    #[test]
    fn when_judged_ahead_of_a_list_operator_then_the_operator_stays() {
        assert_rewritten(&[
            (
                "cat a.ts || echo missing",
                "excerpt outline a.ts || echo missing",
            ),
            (
                "sed -n 1,5p a.ts && echo done",
                "excerpt show a.ts:1-5 && echo done",
            ),
            ("ls > out && cat a.rs", "ls > out && excerpt outline a.rs"),
        ]);
    }

    #[test]
    fn when_judged_redirecting_standard_error_alone_then_the_redirect_stays() {
        assert_rewritten(&[
            ("cat a.ts 2>/dev/null", "excerpt outline a.ts 2>/dev/null"),
            ("cat a.ts 2>&1", "excerpt outline a.ts 2>&1"),
            ("cat a.ts 2>> log", "excerpt outline a.ts 2>> log"),
            (
                "cat a.ts 2>/dev/null 2>&1 && ls",
                "excerpt outline a.ts 2>/dev/null 2>&1 && ls",
            ),
        ]);
    }

    #[test]
    fn when_one_read_cannot_be_replaced_then_the_whole_command_is_refused() {
        assert_refused(&[
            "cat a.ts; sed -n '/x/,/y/p' b.ts",
            "sed -n '/x/,/y/p' b.ts; cat a.ts",
            "cat a.ts; cat b.ts | wc -l",
        ]);
    }

    #[test]
    fn when_replaced_then_each_replacement_is_named_beside_its_read() {
        let Verdict::Rewrite(rewrite) = verdict("ls; sed -n 1,5p a.ts 2>&1; cat 'b c.ts'") else {
            panic!("both reads are replaced");
        };

        let named: Vec<(&str, &str)> = rewrite
            .replacements
            .iter()
            .map(|replacement| (replacement.read.as_str(), replacement.excerpt.as_str()))
            .collect();
        assert_eq!(
            named,
            [
                ("sed -n 1,5p a.ts", "excerpt show a.ts:1-5"),
                ("cat 'b c.ts'", "excerpt outline 'b c.ts'"),
            ]
        );
    }
}

mod given_a_read_whose_output_leaves_the_terminal {
    use super::*;

    #[test]
    fn when_judged_then_it_is_refused() {
        assert_refused(&[
            "sed -n 1,5p a.rs | head -3",
            "cat a.rs | sort",
            "true | cat a.rs",
            "{ cat a.rs; echo; } | wc -l",
            "(cat a.rs) | wc -l",
            "for f in x; do cat a.rs; done | sort",
            "echo $(cat a.rs)",
            "x=$(cat a.rs)",
            "echo \"`cat a.rs`\"",
            "diff <(cat a.rs) b",
            "cat a.rs >&2",
            "(cat a.rs) >&2",
            "cat <<EOF\n$(head a.rs)\nEOF",
        ]);
    }

    #[test]
    fn when_judged_ahead_of_words_after_a_redirect_then_it_is_refused() {
        assert_refused(&[
            "cat a.ts 2>/dev/null n.txt && echo ok",
            "cat a.ts 2>/dev/null b.ts",
            "sed -n 1,2p a.ts 2>/dev/null b.ts",
            "tail a.ts 2>/dev/null -n 1",
            "cat a.ts 2>&1 n.txt",
            "cat a.ts 2>x 2>y n.txt",
            "ls && cat a.ts 2>/dev/null n.txt",
            "cat a.ts 2>\"$log\"n.txt b.ts",
        ]);
    }

    #[test]
    fn when_judged_ahead_of_a_redirect_touching_its_last_word_then_it_is_refused() {
        assert_refused(&["(cat a.ts)2>x", "{ cat a.ts; }2>x"]);
    }
}

mod given_a_line_continued_past_a_backslash {
    use super::*;

    #[test]
    fn when_the_break_stands_between_words_then_it_is_refused() {
        assert_refused(&[
            "ls \\\n  -l && \\\ncat a.ts",
            "cat \\\n  a.ts",
            "cat a.ts \\\n  2>/dev/null",
        ]);
    }

    #[test]
    fn when_the_break_joins_two_words_then_it_is_refused() {
        assert_refused(&[
            "cat a.ts\\\nx.ts",
            "head -1\\\n0 a.ts",
            "cat a.ts 2>/dev/null\\\nx",
            "ca\\\nt b.md; cat a.ts",
        ]);
    }
}

mod given_whitespace_the_shell_reads_as_part_of_a_word {
    use super::*;

    #[test]
    fn when_judged_then_it_is_refused() {
        assert_refused(&[
            "cat a.ts\r\nls",
            "cat \r a.ts",
            "cat a.ts \u{b}b.ts",
            "cat a.ts \u{c}b.ts",
            "cat a.ts \u{3000}b.ts",
            "cat \\ a.ts",
            "cat 'a.ts'\\ x.ts",
            "\\ cat a.ts",
        ]);
    }
}

mod given_a_read_in_a_shell_the_command_changes {
    use super::*;

    #[test]
    fn when_judged_beside_an_exec_that_redirects_the_shell_then_it_is_refused() {
        assert_refused(&[
            "exec > log; cat a.rs",
            "exec 2>&1; cat a.rs",
            "command exec > log; cat a.rs",
            "command -p exec > log; cat a.rs",
            "builtin exec > log; cat a.rs",
            "builtin command exec > log; cat a.rs",
            "time exec > log; cat a.rs",
            "noglob exec > log; cat a.rs",
            "X=1 exec > log; cat a.rs",
            "\\exec > log; cat a.rs",
            "'exec' > log; cat a.rs",
            "\"exec\" > log; cat a.rs",
            "ex''ec > log; cat a.rs",
            "ex\\\nec > log; cat a.rs",
            "$'exec' > log; cat a.rs",
            "e{xec,} > log; cat a.rs",
            "if true; then exec > log; fi; cat a.rs",
            "> log exec; cat a.rs",
            "ls; 2>&1 > log exec; cat a.rs",
            "time ! exec > log; cat a.rs",
            "repeat 1 exec > log; cat a.rs",
        ]);
    }

    #[test]
    fn when_judged_beside_a_program_named_at_run_time_then_it_is_refused() {
        assert_refused(&[
            "$run > log; cat a.rs",
            "\"$run\" > log; cat a.rs",
            "command $run > log; cat a.rs",
            "$(echo exec) > log; cat a.rs",
        ]);
    }

    #[test]
    fn when_judged_beside_text_run_as_shell_then_it_is_refused() {
        assert_refused(&[
            "eval 'exec > log'; cat a.rs",
            "builtin eval \"$x\"; cat a.rs",
            "source env.sh; cat a.rs",
            ". ./env.sh && cat a.rs",
            "command . ./env.sh; cat a.rs",
            "trap 'exec > log' DEBUG; cat a.rs",
            "mapfile -c 1 -C 'exec > log' x < b.md; cat a.rs",
            "fc -s; cat a.rs",
        ]);
    }

    #[test]
    fn when_judged_beside_a_function_the_command_defines_then_it_is_refused() {
        assert_refused(&["f() { cat a.rs; }; f | wc -l", "cat() { ls; }; cat a.rs"]);
    }

    #[test]
    fn when_judged_beside_a_change_to_what_a_name_runs_then_it_is_refused() {
        assert_refused(&[
            "alias cat=ls; cat a.rs",
            "hash -p /bin/ls cat; cat a.rs",
            "enable -f x.so cat; cat a.rs",
            "autoload cat; cat a.rs",
            "functions[cat]=ls; cat a.rs",
            "ulimit -v 1000; cat a.rs",
            "limit addressspace 1000; cat a.rs",
            "BASH_CMDS[cat]=/bin/ls; cat a.rs",
            "BASH_ALIASES[cat]=ls; cat a.rs",
            "galiases[a.rs]=x; cat a.rs",
        ]);
    }

    #[test]
    fn when_judged_beside_a_change_to_the_search_path_then_it_is_refused() {
        assert_refused(&[
            "PATH=/usr/bin:/bin; cat a.ts",
            "PATH+=:/x; cat a.ts",
            "export PATH=/usr/bin; cat a.ts",
            "export \"PATH=/usr/bin\"; cat a.ts",
            "export P\"ATH\"=/usr/bin; cat a.ts",
            "builtin export PATH=/usr/bin; cat a.ts",
            "builtin export 'PATH=/usr/bin'; cat a.ts",
            "declare -x PATH=/usr/bin; cat a.ts",
            "unset PATH; cat a.ts",
            "for PATH in /usr/bin; do cat a.ts; done",
            "echo ${PATH:=/usr/bin}; cat a.ts",
            "((PATH=1)); cat a.ts",
            "let PATH=1; cat a.ts",
            "read -r PATH; cat a.ts",
            "printf -v PATH %s /usr/bin; cat a.ts",
            "path=(/usr/bin); cat a.ts",
            "2>log PATH=/usr/bin; cat a.ts",
            "2>&- PATH=/usr/bin; cat a.ts",
            "x=1 2>&! log PATH=/usr/bin; cat a.ts",
            "printf -vPATH /usr/bin; cat a.ts",
            "print -rv PATH /usr/bin; cat a.ts",
            "set -A path /usr/bin; cat a.ts",
            "private PATH=/usr/bin; cat a.ts",
            "wait -n -p PATH; cat a.ts",
            "declare -n name=PATH; name=/usr/bin; cat a.ts",
            "declare -n name='PATH'; name=/usr/bin; cat a.ts",
        ]);
    }

    #[test]
    fn when_judged_beside_a_variable_named_at_run_time_then_it_is_refused() {
        assert_refused(&[
            "export $(cat .env); cat a.ts",
            "export \"$name=/usr/bin\"; cat a.ts",
            "unset $name; cat a.ts",
            "read -r \"$name\"; cat a.ts",
            "printf -v \"$name\" %s x; cat a.ts",
        ]);
    }
}

mod given_a_command_outside_the_forms_a_rewrite_accepts {
    use super::*;

    #[test]
    fn when_a_quoted_string_ends_elsewhere_than_the_grammar_says_then_it_is_refused() {
        assert_refused(&[
            "IFS=$'\\\\'; printf '%s\\n' '#!/bin/bash\ncat a.ts\n# done' > b.sh",
            "echo $'\\\\' '\ncat a.ts\n'",
            "echo \"a\\\" \"\ncat a.ts\n\"\"; cat a.ts",
            "echo \"\\\\\"; cat a.ts",
            "echo \"a\\\nb\"; cat a.ts",
        ]);
    }

    #[test]
    fn when_a_word_ahead_of_the_program_sets_a_variable_or_runs_the_rest_then_it_is_refused() {
        assert_refused(&[
            "time A=1 exec >log; cat a.ts",
            "time PATH=/usr/bin:/bin; cat a.ts",
            "export {PATH,FOO}=/usr/bin:/bin; cat a.ts",
            "declare -n r; r=PATH; r=/usr/bin; cat a.ts",
            "time ls; cat a.ts",
            "env ls; cat a.ts",
            "command -v node; cat a.ts",
            "FOO=1; cat a.ts",
            "FOO=1 ls; cat a.ts",
            "set -e; cat a.ts",
            "export NODE_ENV=test; cat a.ts",
        ]);
    }

    #[test]
    fn when_a_program_is_unlisted_or_its_name_is_quoted_then_it_is_refused() {
        assert_refused(&[
            "unheard-of; cat a.ts",
            "./ls; cat a.ts",
            "'ls'; cat a.ts",
            "l's'; cat a.ts",
            "[ -n x ]; cat a.ts",
            "test -v 'a[PATH=1]'; cat a.ts",
        ]);
    }

    #[test]
    fn when_printf_can_set_a_variable_then_it_is_refused() {
        assert_refused(&[
            "printf '-v' PATH x; cat a.ts",
            "printf \"-vPATH\" x; cat a.ts",
            "printf x%n PATH; cat a.ts",
            "printf '%d' PATH=1; cat a.ts",
            "printf '%*s' PATH=1 x; cat a.ts",
            "printf '%s%'; cat a.ts",
            "printf * x; cat a.ts",
            "printf %s *; cat a.ts",
            "printf; cat a.ts",
        ]);
    }

    #[test]
    fn when_it_holds_more_than_simple_commands_then_it_is_refused() {
        assert_refused(&[
            "(cd src && cat plan.rs)",
            "(cat a.ts) 2> log",
            "{ cat a.rs; echo; }",
            "for f in x; do head -3 a.rs; done",
            "if true; then cat a.ts 2>/dev/null; else cat b.ts; fi",
            "while read -r line; do echo x; done; cat a.ts",
            "! ls; cat a.ts",
            "ls & cat a.ts",
            "cat a.ts &",
            "ls |& wc -l; cat a.ts",
            "[[ -n x ]]; cat a.ts",
        ]);
    }

    #[test]
    fn when_a_character_is_special_to_a_shell_then_it_is_refused() {
        assert_refused(&[
            "ls # note\ncat a.ts",
            "echo a#b; cat a.ts",
            "ls a?; cat a.ts",
            "ls [ab].md; cat a.ts",
            "ls **(N); cat a.ts",
            "echo {a,b}; cat a.ts",
            "ls ~; cat a.ts",
            "echo =ls; cat a.ts",
            "echo ''=ls; cat a.ts",
            "echo \"\"=ls; cat a.ts",
            "git show HEAD^; cat a.ts",
            "echo hi!; cat a.ts",
            "echo é; cat a.ts",
            "echo \"$PATH\"; cat a.ts",
            "echo ${PATH%%:*}; cat a.ts",
            "echo \"`ls`\"; cat a.ts",
            "echo a\\ b; cat a.ts",
        ]);
    }

    #[test]
    fn when_a_redirect_is_more_than_an_operator_and_one_word_then_it_is_refused() {
        assert_refused(&[
            "ls >| log; cat a.ts",
            "ls >! log; cat a.ts",
            "ls >&log; cat a.ts",
            "ls >&-; cat a.ts",
            "ls <> log; cat a.ts",
            "ls 12> log; cat a.ts",
            "ls 2>&12; cat a.ts",
            "ls>log; cat a.ts",
            "ls >log -l; cat a.ts",
            "ls >a>b; cat a.ts",
            ">log; cat a.ts",
            "ls >$log; cat a.ts",
            "ls >*.log; cat a.ts",
        ]);
    }
}

mod given_a_command_holding_a_heredoc {
    use super::*;

    #[test]
    fn when_a_body_line_only_resembles_the_delimiter_then_it_is_refused() {
        assert_refused(&[
            "cat > b.sh <<'EOF'\n EOF\ncat a.ts\nEOF",
            "cat > b.sh <<'EOF'\nEOF \ncat a.ts\nEOF",
            "cat > b.sh <<'EOF'\nEOF;\ncat a.ts\nEOF",
            "cat > b.sh <<EOF\nx \\\nEOF\ncat a.ts\nEOF",
        ]);
    }

    #[test]
    fn when_a_read_stands_outside_the_heredoc_then_it_is_refused() {
        assert_refused(&[
            "cat > n.md <<'EOF'\ncat a.ts\nEOF\ncat a.ts",
            "cat a.ts; cat > n.md <<EOF\nx\nEOF",
            "cat a.ts; cat > n.md <<-\"EOF\"\n\tx\n\tEOF",
            "cat a.ts; cat > n.md <<\\EOF\nx\nEOF",
            "cat a.ts; cat > n.md <\\\n<EOF\nx\nEOF",
        ]);
    }

    #[test]
    fn when_the_command_only_resembles_one_holding_a_heredoc_then_it_is_refused() {
        assert_refused(&["wc -l <<<x; cat a.ts", "rg '<<' n.md; cat a.ts"]);
    }
}

mod given_a_read_the_shell_decides {
    use super::*;

    #[test]
    fn when_judged_naming_a_file_the_shell_expands_then_it_is_refused() {
        assert_refused(&[
            "cat src/*.rs",
            "cat a?.rs",
            "cat app/[id]/page.tsx",
            "cat {a,b}.rs",
            "cat ~/a.rs",
            "cat a\\ b.rs",
            "cat a.rs \"$F\"",
            "cat \"a\\\nb.rs\"",
        ]);
    }

    #[test]
    fn when_judged_taking_an_argument_from_a_variable_then_it_is_refused() {
        assert_refused(&[
            "head -n $N a.rs",
            "head -n \"$N\" a.rs",
            "tail -n \"${N}\" a.rs",
        ]);
    }

    #[test]
    fn when_judged_behind_a_prefix_or_a_path_then_it_is_refused() {
        assert_refused(&[
            "LC_ALL=C cat a.rs",
            "sudo cat a.rs",
            "env cat a.rs",
            "timeout 5 cat a.rs",
            "command cat a.rs",
            "/bin/cat a.rs",
            "\\cat a.rs",
        ]);
    }

    #[test]
    fn when_judged_reading_through_a_redirect_then_it_is_refused() {
        assert_refused(&[
            "cat < a.rs",
            "sed -n 1,5p < a.rs",
            "cat a.rs < b.rs",
            "< a.rs cat",
        ]);
    }

    #[test]
    fn when_judged_inside_a_command_the_grammar_cannot_parse_then_it_is_refused() {
        assert_refused(&["cat a.rs; if then"]);
    }
}

mod given_a_path_the_shell_reads_specially {
    use super::*;

    #[test]
    fn when_judged_quoted_then_the_replacement_quotes_it() {
        assert_rewritten(&[
            ("cat 'my file.ts'", "excerpt outline 'my file.ts'"),
            ("cat \"my file.ts\"", "excerpt outline 'my file.ts'"),
            ("cat src/'plan'.rs", "excerpt outline src/plan.rs"),
            (
                "cat 'app/[id]/page.tsx'",
                "excerpt outline 'app/[id]/page.tsx'",
            ),
            (
                "sed -n 1,5p \"app/(auth)/it's.tsx\"",
                "excerpt show 'app/(auth)/it'\\''s.tsx:1-5'",
            ),
            ("head -5 '$HOME/`x`.ts'", "excerpt show '$HOME/`x`.ts:1-5'"),
            ("cat '~/a.ts'", "excerpt outline '~/a.ts'"),
        ]);
    }

    #[test]
    fn when_judged_naming_a_file_excerpt_or_zsh_would_read_as_another_thing_then_it_is_refused() {
        assert_refused(&[
            "cat -- -a.rs",
            "sed -n 1,5p -- -a.rs",
            "cat '=a.rs'",
            "head -5 '=a.rs'",
        ]);
    }
}

mod given_a_step_after_a_read {
    use super::*;

    #[test]
    fn when_the_step_runs_a_program_that_can_change_files_then_the_command_is_refused() {
        assert_refused(&[
            "cat a.ts && rm a.ts",
            "cat a.ts; mv b.ts a.ts",
            "cat a.ts; cp b.ts a.ts",
            "cat a.ts; ln -sf b.ts a.ts",
            "cat a.ts; ls | tee a.ts",
            "cat a.ts; curl -o a.ts example.com",
            "cat a.ts; npm test",
            "cat a.ts; cargo fmt",
            "cat a.ts; just check",
            "cat a.ts; node b.js",
            "cat a.ts; rg -l plan | xargs rm",
            "cat a.ts; sort -o a.ts b.md",
        ]);
    }

    #[test]
    fn when_a_later_step_can_change_files_past_one_that_reads_then_the_command_is_refused() {
        assert_refused(&[
            "cat a.ts; ls; rm a.ts",
            "cat a.ts; cat b.ts; rm a.ts",
            "ls; cat a.ts; rm a.ts",
        ]);
    }

    #[test]
    fn when_the_step_sends_its_output_over_a_file_then_the_command_is_refused() {
        assert_refused(&[
            "cat a.rs && ls > out",
            "cat a.rs && ls >out",
            "cat a.rs; echo x 1> a.rs",
            "cat a.rs; ls 2>a.rs",
            "cat a.rs; ls 3> a.rs",
            "cat a.rs 2>a.rs",
            "cat a.rs; ls >/dev/null 2>a.rs",
        ]);
    }

    #[test]
    fn when_the_step_leaves_every_file_as_it_was_then_the_read_is_replaced() {
        assert_rewritten(&[
            (
                "cat a.ts; ls >/dev/null",
                "excerpt outline a.ts; ls >/dev/null",
            ),
            (
                "cat a.ts; ls 2>'/dev/null' >&2",
                "excerpt outline a.ts; ls 2>'/dev/null' >&2",
            ),
            ("cat a.ts; ls >> log", "excerpt outline a.ts; ls >> log"),
            (
                "cat a.ts; wc -l < b.md",
                "excerpt outline a.ts; wc -l < b.md",
            ),
            (
                "cat a.ts; rg -n plan src | head -5 | cut -c1-80",
                "excerpt outline a.ts; rg -n plan src | head -5 | cut -c1-80",
            ),
        ]);
    }

    #[test]
    fn when_the_step_can_change_files_ahead_of_the_read_then_the_read_is_replaced() {
        assert_rewritten(&[
            (
                "mv b.ts a.ts; cat a.ts",
                "mv b.ts a.ts; excerpt outline a.ts",
            ),
            ("cargo fmt && cat a.rs", "cargo fmt && excerpt outline a.rs"),
        ]);
    }

    #[test]
    fn when_git_is_given_words_that_read_then_the_read_is_replaced() {
        assert_rewritten(&[
            ("cat a.ts; git status", "excerpt outline a.ts; git status"),
            (
                "cat a.ts; git log --oneline -5",
                "excerpt outline a.ts; git log --oneline -5",
            ),
            (
                "cat a.ts; git -C web diff --stat",
                "excerpt outline a.ts; git -C web diff --stat",
            ),
            (
                "cat a.ts; git --no-pager show main:b.md",
                "excerpt outline a.ts; git --no-pager show main:b.md",
            ),
            (
                "cat a.ts; git rev-parse main",
                "excerpt outline a.ts; git rev-parse main",
            ),
        ]);
    }

    #[test]
    fn when_git_is_given_words_that_can_change_files_then_the_command_is_refused() {
        assert_refused(&[
            "cat a.ts; git checkout -- a.ts",
            "cat a.ts; git reset --hard",
            "cat a.ts; git stash",
            "cat a.ts; git -C web clean -f",
            "cat a.ts; git -C web -C src restore a.ts",
            "cat a.ts; git -c alias.log=x log",
            "cat a.ts; git diff --output=a.ts",
            "cat a.ts; git log --output a.ts",
            "cat a.ts; git show --outp=a.ts",
            "cat a.ts; git",
            "cat a.ts; git -C web",
        ]);
    }

    #[test]
    fn when_a_search_can_run_another_program_or_delete_then_the_command_is_refused() {
        assert_refused(&[
            "cat a.ts; find . -name b.ts -delete",
            "cat a.ts; find . -exec rm b.ts +",
            "cat a.ts; find . -execdir rm b.ts +",
            "cat a.ts; find . -ok rm b.ts +",
            "cat a.ts; find . -fprint a.ts",
            "cat a.ts; find . -fprintf a.ts x",
            "cat a.ts; find . -fls a.ts",
            "cat a.ts; rg --pre x plan",
            "cat a.ts; rg --pre=x plan",
            "cat a.ts; rg --hostname-bin=x plan",
        ]);
    }

    #[test]
    fn when_a_glob_can_expand_to_an_option_that_changes_files_then_the_command_is_refused() {
        assert_refused(&[
            "cat a.ts; sed -n 1,5p *",
            "cat a.ts; sed -n 1,5p ''*",
            "cat a.ts; find *",
            "cat a.ts; find . -d*",
            "cat a.ts; rg plan *",
            "cat a.ts; git log *",
        ]);
    }

    #[test]
    fn when_a_glob_can_only_expand_to_files_then_the_read_is_replaced() {
        assert_rewritten(&[
            (
                "cat a.ts; rg plan docs/*.md",
                "excerpt outline a.ts; rg plan docs/*.md",
            ),
            ("cat a.ts; wc -l *", "excerpt outline a.ts; wc -l *"),
        ]);
    }

    #[test]
    fn when_a_search_only_lists_files_then_the_read_is_replaced() {
        assert_rewritten(&[(
            "cat a.ts; find src -name '*.md' -type f",
            "excerpt outline a.ts; find src -name '*.md' -type f",
        )]);
    }

    #[test]
    fn when_a_script_prints_lines_by_number_then_the_read_is_replaced() {
        assert_rewritten(&[
            (
                "cat a.ts; sed -n 1,5p b.md",
                "excerpt outline a.ts; sed -n 1,5p b.md",
            ),
            (
                "cat a.ts; awk 'NR<=5' b.md",
                "excerpt outline a.ts; awk 'NR<=5' b.md",
            ),
        ]);
    }

    #[test]
    fn when_a_script_can_write_then_the_command_is_refused() {
        assert_refused(&[
            "cat a.ts; sed -i s/a/b/ a.ts",
            "cat a.ts; sed -n 'w a.ts' b.md",
            "cat a.ts; sed -n 1,5p b.md -i",
            "cat a.ts; sed s/a/b/ b.md",
            "cat a.ts; sed",
            "cat a.ts; awk '{print > \"a.ts\"}' b.md",
            "cat a.ts; awk -i inplace 1 a.ts",
            "cat a.ts; awk",
        ]);
    }
}
