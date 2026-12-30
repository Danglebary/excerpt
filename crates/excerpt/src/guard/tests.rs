use super::*;

/// A denial of `reader` naming `path` as the command wrote it.
fn denied(reader: Reader, path: &str) -> Verdict {
    Verdict::Deny(Denial {
        reader,
        path: path.to_owned(),
    })
}

/// A Read call naming `path`, over `span`, made by `caller`.
fn read_call(path: &str, span: ReadSpan, caller: Caller) -> ReadCall {
    ReadCall {
        path: path.to_owned(),
        span,
        caller,
    }
}

/// Holds each command to its verdict, naming the command that broke.
fn assert_rows(rows: &[(&str, Verdict)]) {
    for (command, expected) in rows {
        assert_eq!(&verdict(command), expected, "{command}");
    }
}

/// Holds each command to being let through.
fn assert_allowed(commands: &[&str]) {
    for command in commands {
        assert_eq!(verdict(command), Verdict::Allow, "{command}");
    }
}

mod given_a_sed_line_range_read {
    use super::*;

    #[test]
    fn when_judged_naming_a_source_file_then_it_is_denied_naming_the_file() {
        assert_rows(&[
            ("sed -n 1,5p a.txt b.rs", denied(Reader::SedRange, "b.rs")),
            (
                "sed -n '1,5p;9p' src/plan.rs",
                denied(Reader::SedRange, "src/plan.rs"),
            ),
            (
                "sed -n '1,5p;9p' 'my file.rs'",
                denied(Reader::SedRange, "'my file.rs'"),
            ),
            (
                "/usr/bin/sed -n 1,5p a.rs",
                denied(Reader::SedRange, "a.rs"),
            ),
            ("gsed -n '1,5p;9p' a.rs", denied(Reader::SedRange, "a.rs")),
            ("sed -n 1,5p src/*.rs", denied(Reader::SedRange, "src/*.rs")),
        ]);
    }

    #[test]
    fn when_judged_spelling_its_flags_another_way_then_it_is_denied() {
        assert_rows(&[
            (
                "sed -n -e 1,5p -e 9p a.rs",
                denied(Reader::SedRange, "a.rs"),
            ),
            ("sed -ne 1,5p a.rs", denied(Reader::SedRange, "a.rs")),
            ("sed -En 1,5p a.rs", denied(Reader::SedRange, "a.rs")),
            ("sed --quiet -e 1,5p a.rs", denied(Reader::SedRange, "a.rs")),
            (
                "sed --silent -e 1,5p a.rs",
                denied(Reader::SedRange, "a.rs"),
            ),
            (
                "sed -n --expression=1,5p a.rs",
                denied(Reader::SedRange, "a.rs"),
            ),
            ("sed -n 1,5p -- a.rs", denied(Reader::SedRange, "a.rs")),
        ]);
    }

    #[test]
    fn when_judged_printing_a_range_a_pattern_bounds_then_it_is_denied() {
        assert_rows(&[
            (
                "sed -n '/fn plan/,/^}/p' a.rs",
                denied(Reader::SedRange, "a.rs"),
            ),
            (
                "sed -n '/^struct Cursor/,/^}/p' src/main.rs",
                denied(Reader::SedRange, "src/main.rs"),
            ),
            (
                "sed -n '/match shape.kind {/,/^        }$/p' a.rs",
                denied(Reader::SedRange, "a.rs"),
            ),
            (
                "sed -n '/let total/,+2p' a.rs",
                denied(Reader::SedRange, "a.rs"),
            ),
            (
                "sed -n '/fn plan/,$p' a.ts",
                denied(Reader::SedRange, "a.ts"),
            ),
            ("sed -n '10,/^}/p' a.rs", denied(Reader::SedRange, "a.rs")),
            (
                "sed -n '/a,b/,/c\\/d/p' a.rs",
                denied(Reader::SedRange, "a.rs"),
            ),
        ]);
    }

    #[test]
    fn when_judged_reading_a_source_file_through_a_redirect_then_it_is_denied() {
        assert_rows(&[("sed -n 1,5p < a.rs", denied(Reader::SedRange, "a.rs"))]);
    }

    #[test]
    fn when_judged_reading_no_source_file_then_it_is_allowed() {
        assert_allowed(&[
            "rg -n plan src | sed -n 1,40p",
            "git show HEAD:src/plan.rs | sed -n 1,40p",
            "sed -n 1,5p Cargo.toml",
            "sed -n 1,5p \"$F\"",
            "sed -n 1,5p $file",
            "sed -n 1,5p",
        ]);
    }

    #[test]
    fn when_judged_printing_other_than_a_line_range_then_it_is_allowed() {
        assert_allowed(&[
            "sed -n '/^use /p' a.rs",
            "sed -n '/fn plan/p' a.rs",
            "sed -n '/unterminated,5p' a.rs",
            "sed -n '/fn plan/,p' a.rs",
            "sed -n p a.rs",
            "sed 's/a/b/' a.rs",
            "sed '1,5p' a.rs",
            "sed -i 's/a/b/' a.rs",
            "sed -n -i 1,5p a.rs",
            "sed -n -f lines.sed a.rs",
            "sed -n \"$range\" a.rs",
        ]);
    }

    #[test]
    fn when_judged_writing_its_output_to_a_file_then_it_is_allowed() {
        assert_allowed(&[
            "sed -n 1,40p a.rs > slice.rs",
            "sed -n 1,40p a.rs >> slice.rs",
            "sed -n 1,40p a.rs 1> slice.rs",
            "sed -n 1,40p a.rs &> slice.rs",
        ]);
    }
}

mod given_an_awk_line_number_read {
    use super::*;

    #[test]
    fn when_judged_naming_a_source_file_then_it_is_denied_naming_the_file() {
        assert_rows(&[
            (
                "awk 'NR>=30 && NR<=42' src/plan/tests.rs | head",
                denied(Reader::AwkRange, "src/plan/tests.rs"),
            ),
            (
                "awk 'NR < 5 || NR > 90' a.rs",
                denied(Reader::AwkRange, "a.rs"),
            ),
            (
                "awk 'NR>=10 || NR==5 {print NR\": \"$0}' a.rs",
                denied(Reader::AwkRange, "a.rs"),
            ),
            (
                "awk 'NR>=5 { print; exit }' a.rs",
                denied(Reader::AwkRange, "a.rs"),
            ),
            (
                "awk 'NR!=9 {print $0}' a.rs",
                denied(Reader::AwkRange, "a.rs"),
            ),
            ("gawk 'NR!=20' a.rs", denied(Reader::AwkRange, "a.rs")),
            ("awk -F: 'NR<=20' a.rs", denied(Reader::AwkRange, "a.rs")),
            (
                "awk -v total=0 'NR<=20' n=1 a.rs",
                denied(Reader::AwkRange, "a.rs"),
            ),
            ("awk -- 'NR<=20' a.rs", denied(Reader::AwkRange, "a.rs")),
        ]);
    }

    #[test]
    fn when_judged_reading_a_source_file_through_a_redirect_then_it_is_denied() {
        assert_rows(&[("awk 'NR<=20' < a.rs", denied(Reader::AwkRange, "a.rs"))]);
    }

    #[test]
    fn when_judged_reading_no_source_file_then_it_is_allowed() {
        assert_allowed(&[
            "cargo test 2>&1 | awk 'NR<=20'",
            "awk 'NR<=20' Cargo.toml",
            "awk 'NR<=20' \"$F\"",
            "awk 'NR<=20'",
        ]);
    }

    #[test]
    fn when_judged_selecting_other_than_by_line_number_then_it_is_allowed() {
        assert_allowed(&[
            "awk '/fn plan/' a.rs",
            "awk '{print $1}' a.rs",
            "awk 'NR<=n' a.rs",
            "awk 'NR>=10 {sum += $1} END {print sum}' a.rs",
            "awk 'NR<=20 {print $2}' a.rs",
            "awk 'NR<=20 {print NR}' a.rs",
            "awk 'NR<=20 {}' a.rs",
            "awk '{sub(/pub /, \"pub(crate) \"); print}' a.rs",
            "awk -f lines.awk a.rs",
            "awk \"$program\" a.rs",
        ]);
    }

    #[test]
    fn when_judged_writing_its_output_to_a_file_then_it_is_allowed() {
        assert_allowed(&["awk 'NR<63' a.rs > head.rs", "awk 'NR<=20' a.rs >> part.rs"]);
    }
}

mod given_head_tail_or_cat {
    use super::*;

    #[test]
    fn when_judged_naming_a_source_file_then_it_is_denied_as_that_reader() {
        assert_rows(&[
            (
                "head -40 src/main.rs | sort",
                denied(Reader::Head, "src/main.rs"),
            ),
            ("head -c 100 a.ts", denied(Reader::Head, "a.ts")),
            (
                "tail -n 20 src/lib.rs | sort",
                denied(Reader::Tail, "src/lib.rs"),
            ),
            ("tail -c 100 a.rs", denied(Reader::Tail, "a.rs")),
            ("cat a.rs b.rs | sort", denied(Reader::Cat, "a.rs")),
            ("cat README.md src/*.rs", denied(Reader::Cat, "src/*.rs")),
            ("cat < a.rs", denied(Reader::Cat, "a.rs")),
            (
                "cat src/'plan'.rs | sort",
                denied(Reader::Cat, "src/'plan'.rs"),
            ),
        ]);
    }

    #[test]
    fn when_judged_following_a_file_then_it_is_allowed() {
        assert_allowed(&[
            "tail -f a.rs",
            "tail -F a.rs",
            "tail -fn 20 a.rs",
            "tail --follow=name a.rs",
        ]);
    }

    #[test]
    fn when_judged_reading_no_source_file_then_it_is_allowed() {
        assert_allowed(&[
            "head -5 README.md",
            "cat flake.nix Cargo.toml",
            "cargo test 2>&1 | tail -20",
            "cat",
            "cat -",
            "cat \"$S/plan.rs\"",
            "cat $k/mod.rs",
            "cat ${k}/mod.rs",
            "tail -5 $b/$k/events/mod.rs",
        ]);
    }

    #[test]
    fn when_judged_writing_its_output_to_a_file_then_it_is_allowed() {
        assert_allowed(&[
            "cat a.rs > b.rs",
            "cat a.rs >> b.rs",
            "cat a.rs > /dev/null",
            "{ head -n 3 $f; cat parts.rs; tail -n +9 $f; } > $f.new",
            "for f in a; do cat a.rs; done > out",
            "cat a.rs | sort > out",
            "{ a && cat b.rs; } > out",
            "b && cat a.rs > out",
            "cat > a.rs <<'EOF'\nfn main() {}\nEOF",
            "cat >> a.rs <<'EOF'\nfn main() {}\nEOF",
        ]);
    }
}

mod given_a_reader_inside_a_larger_command {
    use super::*;

    #[test]
    fn when_judged_then_it_is_denied_wherever_it_stands() {
        assert_rows(&[
            (
                "cd ~/projects/excerpt && sed -n 1,5p src/main.rs | head -3",
                denied(Reader::SedRange, "src/main.rs"),
            ),
            (
                "for f in x; do head -3 a.rs; done | sort",
                denied(Reader::Head, "a.rs"),
            ),
            (
                "case x in x) cat a.ts 2>/dev/null;; esac",
                denied(Reader::Cat, "a.ts"),
            ),
            ("echo $(cat a.rs)", denied(Reader::Cat, "a.rs")),
            ("cat <<EOF\n$(head a.rs)\nEOF", denied(Reader::Head, "a.rs")),
            ("cat a.rs | sort && b > out", denied(Reader::Cat, "a.rs")),
        ]);
    }

    #[test]
    fn when_only_a_later_read_has_no_replacement_then_the_first_read_is_named() {
        assert_rows(&[(
            "cat a.ts; sed -n '/x/,/y/p' b.rs",
            denied(Reader::Cat, "a.ts"),
        )]);
    }

    #[test]
    fn when_judged_behind_a_prefix_then_the_program_after_it_is_judged() {
        assert_rows(&[
            (
                "LC_ALL=C sed -n 1,5p a.rs",
                denied(Reader::SedRange, "a.rs"),
            ),
            ("sudo head -n 5 a.rs", denied(Reader::Head, "a.rs")),
            ("env LC_ALL=C cat a.rs", denied(Reader::Cat, "a.rs")),
            ("timeout 5 cat a.rs", denied(Reader::Cat, "a.rs")),
            ("command cat a.rs", denied(Reader::Cat, "a.rs")),
        ]);
    }
}

mod given_text_that_only_mentions_a_reader {
    use super::*;

    #[test]
    fn when_judged_then_it_is_allowed() {
        assert_allowed(&[
            "echo 'sed -n 1,5p a.rs'",
            "echo \"cat a.rs\"",
            "# head a.rs\nls",
            "git commit -m \"Stop running head a.rs\"",
            "cat > notes.md <<'EOF'\nsed -n 1,5p a.rs\nEOF",
            "git commit -F - <<'EOF'\nRead cat a.rs no more\nEOF",
            "rg 'sed -n 1,5p a.rs' tests",
        ]);
    }
}

mod given_a_heredoc_whose_opening_line_goes_on {
    use super::*;

    #[test]
    fn when_only_its_text_names_a_source_file_then_it_is_allowed() {
        assert_allowed(&[
            "splice <<'EOF' && ls | rg b | tail -5; ls\n=== a.rs\nEOF",
            "splice <<'EOF' && ls | rg b | tail -5 & wait\n=== a.rs\nEOF",
            "splice <<'EOF' && ls | rg b | cat; ls\n=== a.rs\nEOF",
            "splice <<'EOF' || ls | rg b | tail -5; echo $?\n=== a.rs\nEOF",
            "splice <<'EOF' && ls 2>&1 | rg b | tail -5; ls | rg c | head -5; ls\n=== a.rs\nEOF",
        ]);
    }

    #[test]
    fn when_a_reader_ends_the_opening_line_then_the_text_below_is_none_of_its_words() {
        assert_allowed(&[
            "splice <<'EOF' && ls | rg b | tail -5; ls | head -5\n=== a.rs\nEOF",
            "splice <<'EOF' && ls | rg b | tail -5; ls; ls | rg c | cat\n=== a.rs\nEOF",
            "splice <<'A' && splice <<'B' && ls 2>&1 | rg b | head -5; ls\n=== a.rs\nA\n=== b.rs\nB",
        ]);
    }

    #[test]
    fn when_its_text_spells_a_read_then_the_text_is_no_command() {
        assert_allowed(&[
            "cat > notes.md <<'EOF' && ls | rg b | wc; ls\ncat a.rs\nEOF",
            "git commit --file - <<'EOF' && ls | rg b | tail -5\nsed -n 1,5p a.rs\nEOF",
            "cat > notes.md <<'EOF'; ls | rg b | wc\ncat a.rs\nEOF",
            "cat > notes.md <<'EOF'; ls | rg b | wc\n$(cat a.rs)\nEOF",
            "cat > notes.md <<-'EOF' && ls | rg b | wc; ls\n\tcat a.rs\n\tEOF",
            "cat <<'EOF' | sort | uniq | wc -l\ncat a.rs\nEOF\nls 2>&1\ngit commit -F - <<'EOF'\nx\nEOF",
            "cat > b.sh <<'EOF'\n EOF\ncat a.ts\nEOF",
            "cat > b.sh <<'EOF'\nEOF \ncat a.ts\nEOF",
            "cat > b.sh <<'EOF'\nEOF;\ncat a.ts\nEOF",
            "cat > notes.md <<'EOF'; git commit -m \"one\n\ntwo\" | rg b | wc; ls\ncat a.rs\nEOF",
        ]);
    }

    #[test]
    fn when_its_text_runs_a_read_then_it_is_denied() {
        assert_rows(&[(
            "cat > notes.md <<EOF && ls | rg b | wc; ls\n$(cat a.rs)\nEOF",
            denied(Reader::Cat, "a.rs"),
        )]);
    }

    #[test]
    fn when_a_read_follows_its_text_then_it_is_denied() {
        assert_rows(&[
            (
                "splice <<'EOF' && ls | rg b | tail -5; ls\n=== b.rs\nEOF\ncat a.rs",
                denied(Reader::Cat, "a.rs"),
            ),
            (
                "splice <<'EOF' && ls | rg b | tail -5; ls\n EOF\n\tEOF\ncat b.rs\nEOF\ncat a.rs",
                denied(Reader::Cat, "a.rs"),
            ),
            (
                "cat > c.md <<-'EOF' && ls | rg b | wc; ls\n\tcat b.rs\n\tEOF\ncat a.rs",
                denied(Reader::Cat, "a.rs"),
            ),
            (
                "cat > c.md <<'A' && cat > d.md <<'B' && ls | rg b | wc; ls\nB\nA\ncat b.rs\nB\ncat a.rs",
                denied(Reader::Cat, "a.rs"),
            ),
            (
                "cat > c.md <<'A'; ls | rg b | wc\ncat <<'B'\ncat b.rs\nB\nA\ncat a.rs",
                denied(Reader::Cat, "a.rs"),
            ),
            (
                "tee n.md <<EOF; ls n.md &\nnote\nEOF\nsed -n 1,20p a.rs",
                denied(Reader::SedRange, "a.rs"),
            ),
            (
                "cat > c.md <<'EOF'; ls | rg b | wc # it's one\ncat b.rs\nEOF\ncat a.rs",
                denied(Reader::Cat, "a.rs"),
            ),
            (
                "cat > c.md <<'EOF'; ls | rg 'b\\' | wc\ncat b.rs\nEOF\ncat a.rs",
                denied(Reader::Cat, "a.rs"),
            ),
            (
                "cat > c.md <<E\"O\"F && ls | rg b | wc; ls\ncat b.rs\nEOF\ncat a.rs",
                denied(Reader::Cat, "a.rs"),
            ),
            (
                "splice <<'EOF' && git commit -m \"$(cat <<'EOF'\ncat c.rs\nEOF\n)\"\n=== b.rs\nEOF\nsed -n 1,5p a.rs",
                denied(Reader::SedRange, "a.rs"),
            ),
            (
                "git commit -m \"$(cat <<'EOF'\nmsg\nEOF)\" && cat a.rs",
                denied(Reader::Cat, "a.rs"),
            ),
        ]);
    }

    #[test]
    fn when_a_quoted_line_break_stands_in_its_opening_line_then_the_line_goes_on_past_it() {
        assert_rows(&[
            (
                "splice <<'EOF'; git commit -m \"one\n\ntwo\"; sed -n 1,20p a.rs\n=== b.rs\nEOF",
                denied(Reader::SedRange, "a.rs"),
            ),
            (
                "splice <<'EOF'; git commit -m 'one \"\n\ntwo'; sed -n 1,20p a.rs\n=== b.rs\nEOF",
                denied(Reader::SedRange, "a.rs"),
            ),
            (
                "splice <<'EOF'; git commit -m x#'one\n\ntwo'; sed -n 1,20p a.rs\n=== b.rs\nEOF",
                denied(Reader::SedRange, "a.rs"),
            ),
        ]);
    }

    #[test]
    fn when_a_redirect_follows_a_separator_then_it_is_read_by_the_command_it_stands_in() {
        assert_allowed(&["sort <<'EOF' | cat;wc -l < a.rs\nx\nEOF"]);
        assert_rows(&[(
            "sort <<'EOF' | wc;cat < a.rs\nx\nEOF",
            denied(Reader::Cat, "a.rs"),
        )]);
    }

    #[test]
    fn when_no_blank_follows_a_separator_then_the_words_past_it_are_a_command_of_their_own() {
        assert_allowed(&[
            "splice <<'EOF' && ls | rg b | tail -5;git add a.rs\n=== b.rs\nEOF",
            "splice <<'EOF' && ls | rg b | tail -5&wc -l a.rs\n=== b.rs\nEOF",
            "splice <<'EOF' && ls | rg b | cat;wc -l a.rs\n=== b.rs\nEOF",
        ]);
        assert_rows(&[
            (
                "splice <<'EOF' && ls | rg b | rg y;cat a.rs\n=== b.rs\nEOF",
                denied(Reader::Cat, "a.rs"),
            ),
            (
                "splice <<'EOF' && ls | rg b | tail -5 a.rs;ls\n=== b.rs\nEOF",
                denied(Reader::Tail, "a.rs"),
            ),
        ]);
    }

    #[test]
    fn when_a_command_after_a_separator_names_a_source_file_then_it_is_denied() {
        assert_rows(&[
            (
                "splice <<'EOF' && ls | rg b | tail -5; head -8 a.rs\n=== b.rs\nEOF",
                denied(Reader::Head, "a.rs"),
            ),
            (
                "splice <<'EOF' && ls | rg b | wc; cat a.rs\n=== b.rs\nEOF",
                denied(Reader::Cat, "a.rs"),
            ),
        ]);
    }

    #[test]
    fn when_a_reader_s_words_go_on_past_an_escaped_line_break_then_it_is_denied() {
        assert_rows(&[(
            "splice <<'EOF' && ls | rg b | tail -5; ls | head -5 \\\n  a.rs\n=== b.rs\nEOF",
            denied(Reader::Head, "a.rs"),
        )]);
    }

    #[test]
    fn when_the_command_after_a_reader_reads_a_source_file_by_a_redirect_then_it_is_allowed() {
        assert_allowed(&["splice <<'EOF' && ls | rg b | tail -5; wc -l < a.rs\nx\nEOF"]);
    }

    #[test]
    fn when_a_reader_names_a_source_file_ahead_of_a_separator_then_it_is_denied() {
        assert_rows(&[
            (
                "splice <<'EOF' && ls | rg b | tail -5 a.rs; ls\n=== b.rs\nEOF",
                denied(Reader::Tail, "a.rs"),
            ),
            (
                "splice <<'EOF' && ls | rg b | cat a.rs & wait\n=== b.rs\nEOF",
                denied(Reader::Cat, "a.rs"),
            ),
        ]);
    }
}

mod given_a_line_after_a_pipeline {
    use super::*;

    #[test]
    fn when_it_reads_no_source_file_by_line_then_the_reader_above_it_is_allowed() {
        assert_allowed(&[
            "ls | tr a b | head -30\nexcerpt outline a.rs 2>&1 | wc",
            "ls | tr a b | tail -30\nrg foo a.rs 2>/dev/null",
            "ls | tr a b | cat\nls\nrustfmt a.rs 2>&1",
        ]);
    }

    #[test]
    fn when_it_reads_a_source_file_then_it_is_denied_as_its_own_reader() {
        assert_rows(&[
            (
                "ls | tr a b | head -30\ncat a.rs 2>/dev/null",
                denied(Reader::Cat, "a.rs"),
            ),
            (
                "ls | tr a b | rg c\nsed -n 1,5p a.rs 2>&1 | wc",
                denied(Reader::SedRange, "a.rs"),
            ),
            (
                "rg x <<< y\nls | tr a b | head -30\ncat a.rs 2>/dev/null",
                denied(Reader::Cat, "a.rs"),
            ),
            (
                "rg \"<<\" notes.md\nls | tr a b | head -30\ncat a.rs 2>/dev/null",
                denied(Reader::Cat, "a.rs"),
            ),
            (
                "cat > notes.md <<'EOF'\nx\nEOF\nls | rg x | tail -5\nsed -n 1,20p a.rs 2>/dev/null",
                denied(Reader::SedRange, "a.rs"),
            ),
        ]);
    }
}

mod given_other_programs {
    use super::*;

    #[test]
    fn when_judged_naming_a_source_file_then_it_is_allowed() {
        assert_allowed(&[
            "excerpt show plan src/plan.rs",
            "excerpt outline src/plan.rs",
            "wc -l src/plan.rs",
            "rg -n plan src/plan.rs",
            "git diff src/plan.rs",
            "rustfmt src/plan.rs",
            "ls src/*.rs | xargs head -5",
        ]);
    }

    #[test]
    fn when_judged_unparseable_then_it_is_allowed() {
        assert_allowed(&["", "   ", "((", "echo 'unterminated"]);
    }
}

mod given_a_read_call {
    use super::*;

    #[test]
    fn when_screened_then_only_a_subagents_whole_read_of_a_code_file_waits_on_its_line_count() {
        let rows = [
            (
                read_call("/p/a.rs", ReadSpan::Whole, Caller::Subagent),
                ReadScreen::LineCountDecides,
            ),
            (
                read_call("/p/a.tsx", ReadSpan::Whole, Caller::Subagent),
                ReadScreen::LineCountDecides,
            ),
            (
                read_call("/p/a.rs", ReadSpan::Whole, Caller::MainThread),
                ReadScreen::Allowed,
            ),
            (
                read_call("/p/a.rs", ReadSpan::Ranged, Caller::Subagent),
                ReadScreen::Allowed,
            ),
            (
                read_call("/p/README.md", ReadSpan::Whole, Caller::Subagent),
                ReadScreen::Allowed,
            ),
        ];
        for (call, screen) in rows {
            assert_eq!(read_screen(&call), screen, "{call:?}");
        }
    }

    #[test]
    fn when_judged_past_the_bound_then_it_is_denied_naming_the_file_as_one_shell_word() {
        let past_bound = SUBAGENT_READ_LINES_MAX + 1;
        let rows = [
            ("/p/a.rs", "/p/a.rs"),
            ("/p/my plan.rs", "'/p/my plan.rs'"),
            ("/p/it's.rs", "'/p/it'\\''s.rs'"),
            ("/p/$HOME.rs", "'/p/$HOME.rs'"),
        ];
        for (path, word) in rows {
            let call = read_call(path, ReadSpan::Whole, Caller::Subagent);

            let judged = read_verdict(&call, past_bound);

            assert_eq!(judged, denied(Reader::WholeFileRead, word), "{path}");
        }
    }

    #[test]
    fn when_judged_at_or_under_the_bound_then_it_is_allowed() {
        let call = read_call("/p/a.rs", ReadSpan::Whole, Caller::Subagent);
        for line_count in [0, 1, SUBAGENT_READ_LINES_MAX] {
            assert_eq!(
                read_verdict(&call, line_count),
                Verdict::Allow,
                "{line_count}"
            );
        }
    }

    #[test]
    fn when_its_span_is_read_then_a_named_offset_or_limit_ranges_it_and_a_null_names_none() {
        let rows = [
            (
                serde_json::json!({ "file_path": "/p/a.rs" }),
                ReadSpan::Whole,
            ),
            (
                serde_json::json!({ "file_path": "/p/a.rs", "offset": 10 }),
                ReadSpan::Ranged,
            ),
            (
                serde_json::json!({ "file_path": "/p/a.rs", "limit": 5 }),
                ReadSpan::Ranged,
            ),
            (
                serde_json::json!({ "file_path": "/p/a.rs", "offset": null, "limit": null }),
                ReadSpan::Whole,
            ),
        ];
        for (tool_input, span) in rows {
            assert_eq!(read_span(&tool_input), span, "{tool_input}");
        }
    }
}

mod given_file_bytes {
    use super::*;

    #[test]
    fn when_counted_then_a_last_line_without_a_newline_counts() {
        let rows: [(&[u8], usize); 6] = [
            (b"", 0),
            (b"a", 1),
            (b"a\n", 1),
            (b"a\nb", 2),
            (b"a\nb\n", 2),
            (b"\n\n", 2),
        ];
        for (bytes, count) in rows {
            assert_eq!(
                line_count(bytes),
                count,
                "{}",
                String::from_utf8_lossy(bytes)
            );
        }
    }
}

mod given_a_command_line {
    use super::*;

    fn inherited(program: &str, arguments: &[Option<&str>]) -> SimpleCommand {
        SimpleCommand {
            program: program.to_owned(),
            arguments: owned(arguments),
            standard_input: StandardInput::Inherited,
        }
    }

    fn piped(program: &str, arguments: &[Option<&str>]) -> SimpleCommand {
        SimpleCommand {
            program: program.to_owned(),
            arguments: owned(arguments),
            standard_input: StandardInput::Piped,
        }
    }

    fn redirected(program: &str, arguments: &[Option<&str>]) -> SimpleCommand {
        SimpleCommand {
            program: program.to_owned(),
            arguments: owned(arguments),
            standard_input: StandardInput::Redirected,
        }
    }

    fn null_device(program: &str, arguments: &[Option<&str>]) -> SimpleCommand {
        SimpleCommand {
            program: program.to_owned(),
            arguments: owned(arguments),
            standard_input: StandardInput::NullDevice,
        }
    }

    fn owned(arguments: &[Option<&str>]) -> Vec<Option<String>> {
        arguments
            .iter()
            .map(|argument| argument.map(str::to_owned))
            .collect()
    }

    fn assert_split(rows: &[(&str, Vec<SimpleCommand>)]) {
        for (command, expected) in rows {
            assert_eq!(&simple_commands(command), expected, "{command}");
        }
    }

    #[test]
    fn when_split_then_each_program_comes_with_its_argument_values() {
        assert_split(&[
            (
                "rg -n foo src",
                vec![inherited("rg", &[Some("-n"), Some("foo"), Some("src")])],
            ),
            (
                "rg 'fn plan' src/",
                vec![inherited("rg", &[Some("fn plan"), Some("src/")])],
            ),
            (
                "rg \"$name\" src",
                vec![inherited("rg", &[None, Some("src")])],
            ),
            ("/usr/bin/rg foo", vec![inherited("rg", &[Some("foo")])]),
        ]);
    }

    #[test]
    fn when_split_behind_a_prefix_then_the_program_after_it_is_returned() {
        assert_split(&[
            ("timeout 5 rg foo", vec![inherited("rg", &[Some("foo")])]),
            (
                "env A=1 grep -rn x .",
                vec![inherited("grep", &[Some("-rn"), Some("x"), Some(".")])],
            ),
        ]);
    }

    #[test]
    fn when_split_inside_a_pipeline_then_each_stage_after_the_first_is_piped() {
        assert_split(&[
            (
                "cargo test 2>&1 | rg FAILED",
                vec![
                    inherited("cargo", &[Some("test")]),
                    piped("rg", &[Some("FAILED")]),
                ],
            ),
            (
                "rg foo src | head -5",
                vec![
                    inherited("rg", &[Some("foo"), Some("src")]),
                    piped("head", &[Some("-5")]),
                ],
            ),
        ]);
    }

    #[test]
    fn when_split_outside_a_pipeline_then_commands_come_in_document_order_inherited() {
        assert_split(&[
            (
                "a && b; c",
                vec![
                    inherited("a", &[]),
                    inherited("b", &[]),
                    inherited("c", &[]),
                ],
            ),
            (
                "echo $(rg foo)",
                vec![inherited("echo", &[None]), inherited("rg", &[Some("foo")])],
            ),
        ]);
    }

    #[test]
    fn when_split_naming_no_program_then_no_command_is_returned() {
        assert_split(&[("$tool foo", vec![]), ("", vec![])]);
    }

    #[test]
    fn when_split_reading_a_redirect_then_its_standard_input_is_redirected() {
        assert_split(&[
            (
                "grep -q plan <<< \"$x\"",
                vec![redirected("grep", &[Some("-q"), Some("plan")])],
            ),
            (
                "grep plan < src/a.rs",
                vec![redirected("grep", &[Some("plan")])],
            ),
            (
                "grep plan <<'EOF'\nfoo\nEOF",
                vec![redirected("grep", &[Some("plan")])],
            ),
        ]);
    }

    #[test]
    fn when_split_redirecting_only_output_then_its_standard_input_is_inherited() {
        assert_split(&[
            (
                "rg plan src > out.txt",
                vec![inherited("rg", &[Some("plan"), Some("src")])],
            ),
            (
                "rg plan src 2> errors.txt",
                vec![inherited("rg", &[Some("plan"), Some("src")])],
            ),
        ]);
    }

    #[test]
    fn when_split_reading_the_null_device_then_its_standard_input_is_the_null_device() {
        assert_split(&[
            (
                "rg foo < /dev/null",
                vec![null_device("rg", &[Some("foo")])],
            ),
            (
                "grep -r foo 0</dev/null",
                vec![null_device("grep", &[Some("-r"), Some("foo")])],
            ),
            (
                "rg foo < /dev/null < list.txt",
                vec![redirected("rg", &[Some("foo")])],
            ),
            (
                "rg foo < list.txt < /dev/null",
                vec![null_device("rg", &[Some("foo")])],
            ),
        ]);
    }

    #[test]
    fn when_split_after_a_heredoc_leading_a_pipeline_then_each_later_stage_is_piped() {
        assert_split(&[
            (
                "python3 - <<'EOF' | rg error\nprint(1)\nEOF",
                vec![redirected("python3", &[]), piped("rg", &[Some("error")])],
            ),
            (
                "cat <<'EOF' | rg -n 'fn \\w+'\nx\nEOF",
                vec![
                    redirected("cat", &[]),
                    piped("rg", &[Some("-n"), Some("fn \\w+")]),
                ],
            ),
            (
                "cat <<'EOF' | sort | rg foo\nx\nEOF",
                vec![
                    redirected("cat", &[]),
                    piped("sort", &[]),
                    piped("rg", &[Some("foo")]),
                ],
            ),
        ]);
    }

    #[test]
    fn when_split_after_a_heredoc_and_a_list_operator_then_the_later_command_is_inherited() {
        assert_split(&[
            (
                "cat <<'EOF' && rg foo\nx\nEOF",
                vec![redirected("cat", &[]), inherited("rg", &[Some("foo")])],
            ),
            (
                "cat <<'EOF' | rg a && rg b\nx\nEOF",
                vec![
                    redirected("cat", &[]),
                    piped("rg", &[Some("a")]),
                    inherited("rg", &[Some("b")]),
                ],
            ),
        ]);
    }

    #[test]
    fn when_split_after_a_heredoc_and_a_list_operator_leading_a_pipeline_then_only_its_later_stages_are_piped()
     {
        assert_split(&[
            (
                "cat > f <<'EOF' && rg foo | head\nx\nEOF",
                vec![
                    redirected("cat", &[]),
                    inherited("rg", &[Some("foo")]),
                    piped("head", &[]),
                ],
            ),
            (
                "cat > f <<'EOF' || rg foo | head\nx\nEOF",
                vec![
                    redirected("cat", &[]),
                    inherited("rg", &[Some("foo")]),
                    piped("head", &[]),
                ],
            ),
            (
                "cat <<'EOF' && rg a | head && rg b | wc\nx\nEOF",
                vec![
                    redirected("cat", &[]),
                    inherited("rg", &[Some("a")]),
                    piped("head", &[]),
                    inherited("rg", &[Some("b")]),
                    piped("wc", &[]),
                ],
            ),
        ]);
    }

    #[test]
    fn when_split_after_a_heredoc_and_a_pipeline_a_separator_ends_then_no_word_past_it_is_an_argument()
     {
        for separator in [";", " &"] {
            let command = format!("cat <<'EOF' && rg a | rg b | head -5{separator} ls\nx y\nEOF");
            let commands = simple_commands(&command);
            let last = commands
                .last()
                .map(|last| (last.program.as_str(), &last.arguments));
            assert_eq!(last, Some(("head", &owned(&[Some("-5")]))), "{command}");
        }
    }

    #[test]
    fn when_split_inside_a_group_then_the_groups_pipe_or_redirect_reaches_it() {
        assert_split(&[
            (
                "cat f | (rg foo)",
                vec![inherited("cat", &[Some("f")]), piped("rg", &[Some("foo")])],
            ),
            (
                "{ rg foo; } < list.txt",
                vec![redirected("rg", &[Some("foo")])],
            ),
            (
                "cat f | (a && rg foo)",
                vec![
                    inherited("cat", &[Some("f")]),
                    piped("a", &[]),
                    piped("rg", &[Some("foo")]),
                ],
            ),
            (
                "{ a | b; } < f",
                vec![redirected("a", &[]), piped("b", &[])],
            ),
        ]);
    }

    #[test]
    fn when_split_first_in_a_group_leading_a_pipeline_then_it_is_inherited() {
        assert_split(&[(
            "(cd x && rg foo) | head",
            vec![
                inherited("cd", &[Some("x")]),
                inherited("rg", &[Some("foo")]),
                piped("head", &[]),
            ],
        )]);
    }

    #[test]
    fn when_split_inside_a_loop_a_condition_or_a_negation_then_its_pipe_or_redirect_reaches_it() {
        assert_split(&[
            (
                "cat f | while read l; do rg \"$l\"; done",
                vec![
                    inherited("cat", &[Some("f")]),
                    piped("read", &[Some("l")]),
                    piped("rg", &[None]),
                ],
            ),
            (
                "while read l; do rg \"$l\"; done < f",
                vec![redirected("read", &[Some("l")]), redirected("rg", &[None])],
            ),
            (
                "cat f | until rg a; do rg b; done",
                vec![
                    inherited("cat", &[Some("f")]),
                    piped("rg", &[Some("a")]),
                    piped("rg", &[Some("b")]),
                ],
            ),
            (
                "cat f | for x in a; do rg x; done",
                vec![inherited("cat", &[Some("f")]), piped("rg", &[Some("x")])],
            ),
            (
                "cat f | for ((i=0;i<3;i++)); do rg x; done",
                vec![inherited("cat", &[Some("f")]), piped("rg", &[Some("x")])],
            ),
            (
                "cat f | if a; then rg b; elif c; then rg d; else rg e; fi",
                vec![
                    inherited("cat", &[Some("f")]),
                    piped("a", &[]),
                    piped("rg", &[Some("b")]),
                    piped("c", &[]),
                    piped("rg", &[Some("d")]),
                    piped("rg", &[Some("e")]),
                ],
            ),
            (
                "case x in a) rg a;; esac < f",
                vec![redirected("rg", &[Some("a")])],
            ),
            (
                "cat f | { ! rg a; }",
                vec![inherited("cat", &[Some("f")]), piped("rg", &[Some("a")])],
            ),
            ("! rg a < f", vec![redirected("rg", &[Some("a")])]),
            (
                "while read l; do a | rg x; done < f",
                vec![
                    redirected("read", &[Some("l")]),
                    redirected("a", &[]),
                    piped("rg", &[Some("x")]),
                ],
            ),
        ]);
    }

    #[test]
    fn when_split_first_in_a_loop_leading_a_pipeline_then_it_is_inherited() {
        assert_split(&[(
            "while read l; do rg x; done | head",
            vec![
                inherited("read", &[Some("l")]),
                inherited("rg", &[Some("x")]),
                piped("head", &[]),
            ],
        )]);
    }

    #[test]
    fn when_split_inside_a_substitution_inside_a_loop_then_it_is_inherited() {
        assert_split(&[
            (
                "cat f | while read l; do echo $(rg x); done",
                vec![
                    inherited("cat", &[Some("f")]),
                    piped("read", &[Some("l")]),
                    piped("echo", &[None]),
                    inherited("rg", &[Some("x")]),
                ],
            ),
            (
                "while read l; do diff <(rg x) b; done < f",
                vec![
                    redirected("read", &[Some("l")]),
                    redirected("diff", &[None, Some("b")]),
                    inherited("rg", &[Some("x")]),
                ],
            ),
        ]);
    }

    #[test]
    fn when_split_under_a_redirect_hung_on_a_list_or_a_pipeline_then_only_its_last_command_reads_it()
     {
        assert_split(&[
            (
                "a && rg foo < f",
                vec![inherited("a", &[]), redirected("rg", &[Some("foo")])],
            ),
            (
                "a | rg foo < f",
                vec![inherited("a", &[]), redirected("rg", &[Some("foo")])],
            ),
        ]);
    }

    #[test]
    fn when_split_with_a_descriptor_against_its_redirect_then_the_descriptor_is_no_argument() {
        assert_split(&[
            ("rg foo 0< list.txt", vec![redirected("rg", &[Some("foo")])]),
            ("rg foo 0<<< x", vec![redirected("rg", &[Some("foo")])]),
            (
                "rg foo 0< list.txt > out.txt",
                vec![redirected("rg", &[Some("foo")])],
            ),
            ("rg foo 2<<< x", vec![inherited("rg", &[Some("foo")])]),
            (
                "rg foo 0 < list.txt",
                vec![redirected("rg", &[Some("foo"), Some("0")])],
            ),
        ]);
    }
}

mod given_a_command_line_the_shell_grammar_cannot_parse {
    use super::*;

    const UNPARSABLE: [&str; 1] = [";;"];

    #[test]
    fn when_judged_then_it_is_allowed() {
        assert_allowed(&UNPARSABLE);
    }

    #[test]
    fn when_split_then_no_command_is_returned() {
        for command in UNPARSABLE {
            assert_eq!(simple_commands(command), Vec::new(), "{command}");
        }
    }
}
