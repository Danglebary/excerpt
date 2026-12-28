use super::*;
use crate::cli::Place;
use crate::item::{Item, Kind, Lines};

fn item(kind: Kind, path: &[&str], first: usize, last: usize) -> Item {
    let path = path.iter().map(|segment| (*segment).to_owned()).collect();
    Item::unspanned(kind, path, Lines::new(first, last))
}

fn outlined(items: Vec<Item>, first_error_line: Option<usize>) -> Outline {
    Outline {
        items,
        first_error_line,
    }
}

/// `outline` whole, with no item left out.
fn whole(outline: Outline) -> Abridgment {
    Abridgment {
        outline,
        left_out: 0,
    }
}

/// A Rust file of the outline listing reads.
fn rust_file<'file>(path: &'file str, abridgment: &'file Abridgment) -> File<'file> {
    File {
        path,
        entry: Entry::Outlined {
            language: Language::Rust,
            abridgment,
        },
    }
}

/// The outline of `files` as the shell lists it: each file in order until the listing
/// breaks, then the count of the files left.
fn listed(files: &[File<'_>], items_max: usize) -> String {
    let mut listing = Listing::new(items_max);
    let mut taken: usize = 0;
    for file in files {
        taken = taken.checked_add(1).unwrap();
        if listing.push(file).is_break() {
            break;
        }
    }
    listing.text(files.len().checked_sub(taken).unwrap())
}

mod given_an_item {
    use super::*;

    #[test]
    fn when_headed_then_its_path_lines_kind_and_qualified_name_are_one_line() {
        let method = item(Kind::Fn, &["Cursor", "new"], 251, 260);

        assert_eq!(
            header("src/plan/mod.rs", Language::Rust, &method),
            "src/plan/mod.rs:251-260 fn Cursor::new"
        );
    }

    #[test]
    fn when_printed_then_its_lines_follow_its_header_numbered_as_the_read_tool_numbers_them() {
        let text = "fn a() {}\nfn b() {\n    1\n}\nfn c() {}\n";
        let middle = item(Kind::Fn, &["b"], 2, 4);

        assert_eq!(
            item_text("src/lib.rs", Language::Rust, &middle, text),
            "src/lib.rs:2-4 fn b\n     2\tfn b() {\n     3\t    1\n     4\t}\n"
        );
    }
}

mod given_outlines {
    use super::*;

    #[test]
    fn when_rendered_then_each_file_lists_its_items_indented_by_nesting() {
        let rust = whole(outlined(
            vec![
                item(Kind::Impl, &["Cursor"], 3, 9),
                item(Kind::Fn, &["Cursor", "new"], 4, 6),
                item(Kind::Fn, &["plan"], 11, 20),
            ],
            None,
        ));
        let typescript = whole(outlined(
            vec![item(Kind::Method, &["Service", "run"], 5, 7)],
            None,
        ));
        let files = [
            rust_file("src/plan.rs", &rust),
            File {
                path: "web/service.ts",
                entry: Entry::Outlined {
                    language: Language::TypeScript,
                    abridgment: &typescript,
                },
            },
        ];

        assert_eq!(
            listed(&files, OUTLINE_ITEMS_MAX),
            "\
src/plan.rs
  3-9 impl Cursor
    4-6 fn Cursor::new
  11-20 fn plan
web/service.ts
    5-7 method Service.run
"
        );
    }

    #[test]
    fn when_rendered_holding_a_syntax_error_then_the_file_says_where() {
        let broken = whole(outlined(vec![item(Kind::Fn, &["ok"], 1, 1)], Some(3)));
        let files = [rust_file("src/lib.rs", &broken)];

        assert_eq!(
            listed(&files, OUTLINE_ITEMS_MAX),
            "src/lib.rs\n  1-1 fn ok\n  (a syntax error at line 3; items past it may be missing)\n"
        );
    }

    #[test]
    fn when_rendered_holding_no_items_then_the_file_says_so() {
        let empty = whole(outlined(Vec::new(), None));
        let files = [rust_file("src/lib.rs", &empty)];

        assert_eq!(
            listed(&files, OUTLINE_ITEMS_MAX),
            "src/lib.rs\n  (no items)\n"
        );
    }

    #[test]
    fn when_the_bound_falls_inside_a_file_then_its_items_past_it_and_the_later_files_are_counted() {
        let first = whole(outlined(
            vec![item(Kind::Fn, &["a"], 1, 1), item(Kind::Fn, &["b"], 2, 2)],
            None,
        ));
        let second = whole(outlined(vec![item(Kind::Fn, &["c"], 1, 1)], None));
        let files = [
            rust_file("a.rs", &first),
            rust_file("b.rs", &second),
            File {
                path: "c.rs",
                entry: Entry::NotText,
            },
        ];

        assert_eq!(
            listed(&files, 1),
            "a.rs\n  1-1 fn a\n  (1 more item left out)\n2 more files left out; outline a narrower path\n"
        );
    }

    #[test]
    fn when_the_bound_falls_on_a_file_s_last_item_then_only_the_later_files_are_counted() {
        let first = whole(outlined(vec![item(Kind::Fn, &["a"], 1, 1)], None));
        let second = whole(outlined(vec![item(Kind::Fn, &["c"], 1, 1)], None));
        let files = [rust_file("a.rs", &first), rust_file("b.rs", &second)];

        assert_eq!(
            listed(&files, 1),
            "a.rs\n  1-1 fn a\n1 more file left out; outline a narrower path\n"
        );
    }

    #[test]
    fn when_the_last_file_reaches_the_bound_then_nothing_is_counted() {
        let only = whole(outlined(vec![item(Kind::Fn, &["a"], 1, 1)], None));
        let files = [rust_file("a.rs", &only)];

        assert_eq!(listed(&files, 1), "a.rs\n  1-1 fn a\n");
    }

    #[test]
    fn when_a_file_s_abridgment_left_items_out_then_its_note_counts_them() {
        let abridged = Abridgment {
            outline: outlined(vec![item(Kind::Fn, &["a"], 1, 1)], Some(9)),
            left_out: 5,
        };
        let files = [rust_file("a.rs", &abridged)];

        assert_eq!(
            listed(&files, OUTLINE_ITEMS_MAX),
            "a.rs\n  1-1 fn a\n  (5 more items left out)\n  (a syntax error at line 9; items past it may be missing)\n"
        );
    }

    #[test]
    fn when_files_are_pushed_then_the_listing_breaks_on_the_one_reaching_the_bound() {
        let pair = whole(outlined(
            vec![item(Kind::Fn, &["a"], 1, 1), item(Kind::Fn, &["b"], 2, 2)],
            None,
        ));
        let file = rust_file("a.rs", &pair);
        let mut listing = Listing::new(3);

        let flows = [listing.push(&file), listing.push(&file)];

        assert_eq!(flows, [ControlFlow::Continue(()), ControlFlow::Break(())]);
    }

    #[test]
    fn when_rendered_holding_a_file_too_large_to_read_then_it_is_named_as_skipped() {
        let files = [File {
            path: "src/generated.rs",
            entry: Entry::TooLarge {
                bytes: 20_000_000,
                bytes_max: 16_777_216,
            },
        }];

        assert_eq!(
            listed(&files, OUTLINE_ITEMS_MAX),
            "src/generated.rs\n  (skipped: 20000000 bytes, more than the 16777216 excerpt reads)\n"
        );
    }
}

mod given_an_outline {
    use super::*;

    #[test]
    fn when_abridged_past_the_bound_then_its_first_items_are_kept_and_the_rest_counted() {
        let items = vec![
            item(Kind::Fn, &["a"], 1, 1),
            item(Kind::Fn, &["b"], 2, 2),
            item(Kind::Fn, &["c"], 3, 3),
        ];

        let abridgment = abridge(outlined(items, Some(7)), 2);

        assert_eq!(
            abridgment,
            Abridgment {
                outline: outlined(
                    vec![item(Kind::Fn, &["a"], 1, 1), item(Kind::Fn, &["b"], 2, 2)],
                    Some(7)
                ),
                left_out: 1,
            }
        );
    }

    #[test]
    fn when_abridged_within_the_bound_then_it_is_kept_whole() {
        let items = vec![item(Kind::Fn, &["a"], 1, 1), item(Kind::Fn, &["b"], 2, 2)];

        let abridgment = abridge(outlined(items.clone(), None), 2);

        assert_eq!(abridgment, whole(outlined(items, None)));
    }
}

mod given_refusals {
    use super::*;

    #[test]
    fn when_several_items_answer_then_each_is_listed_up_to_the_bound() {
        let headers: Vec<String> = (1..=LISTED_MATCHES_MAX + 2)
            .map(|line| format!("src/lib.rs:{line}-{line} fn new"))
            .collect();

        let message = several("new", &headers, headers.len());

        assert!(
            message.starts_with("excerpt: 22 items answer `new`;"),
            "{message}"
        );
        assert!(
            message.contains("\n  src/lib.rs:20-20 fn new\n"),
            "{message}"
        );
        assert!(!message.contains("src/lib.rs:21-21"), "{message}");
        assert!(message.ends_with("  and 2 more\n"), "{message}");
    }

    #[test]
    fn when_more_items_answer_than_were_kept_then_the_unkept_are_counted_among_the_rest() {
        let headers: Vec<String> = (1..=LISTED_MATCHES_MAX)
            .map(|line| format!("src/lib.rs:{line}-{line} fn new"))
            .collect();
        let count = LISTED_MATCHES_MAX + 10;

        let message = several("new", &headers, count);

        assert!(
            message.starts_with("excerpt: 30 items answer `new`;"),
            "{message}"
        );
        assert!(message.ends_with("  and 10 more\n"), "{message}");
    }

    #[test]
    fn when_an_item_is_too_long_then_its_members_are_offered_instead() {
        let members = ["src/lib.rs:2-400 fn tests::a".to_owned()];

        let message = too_long("src/lib.rs:1-1200 mod tests", 1_200, &members);

        assert_eq!(
            message,
            "excerpt: src/lib.rs:1-1200 mod tests spans 1200 lines, more than the 1000 a show prints; show one of its members:\n  src/lib.rs:2-400 fn tests::a\n"
        );
    }

    #[test]
    fn when_an_item_without_members_is_too_long_then_a_range_read_is_offered() {
        let message = too_long("src/lib.rs:1-1200 fn huge", 1_200, &[]);

        assert_eq!(
            message,
            "excerpt: src/lib.rs:1-1200 fn huge spans 1200 lines, more than the 1000 a show prints; read a range of it with the Read tool\n"
        );
    }
}

mod given_a_refusal_after_the_walk_started {
    use super::*;

    const REASON: &str =
        "excerpt: the paths hold more than 20000 source files; name a narrower path\n";

    #[test]
    fn when_no_read_failed_then_it_exits_1_with_the_reason_alone() {
        let refusal = Refusal {
            failures: "",
            reason: REASON,
        };

        let ending = refusal_ending(&refusal);

        assert_eq!(ending, (exit_code::REFUSED, REASON.to_owned()));
    }

    #[test]
    fn when_reads_failed_then_it_exits_3_with_the_failures_ahead_of_the_reason() {
        let failures = "excerpt: could not read .: a: Permission denied\n";
        let refusal = Refusal {
            failures,
            reason: REASON,
        };

        let ending = refusal_ending(&refusal);

        let message = format!("{failures}{REASON}");
        assert_eq!(ending, (exit_code::IO, message));
    }
}

mod given_place_refusals {
    use super::*;

    fn place(line: usize) -> Place {
        Place {
            path: "src/lib.rs".to_owned(),
            line,
        }
    }

    #[test]
    fn when_no_item_holds_the_line_then_the_outline_is_offered() {
        assert_eq!(
            unheld(&place(3)),
            "excerpt: no item holds line 3 of src/lib.rs; `excerpt outline src/lib.rs` lists the items there\n"
        );
    }

    #[test]
    fn when_the_line_is_past_the_file_s_end_then_the_file_s_line_count_is_named() {
        assert_eq!(
            past_end(&place(12), 10),
            "excerpt: line 12 is past the end of src/lib.rs, which holds 10 lines\n"
        );
    }

    #[test]
    fn when_the_line_is_past_the_end_of_a_one_line_file_then_its_line_is_named_singular() {
        assert_eq!(
            past_end(&place(12), 1),
            "excerpt: line 12 is past the end of src/lib.rs, which holds 1 line\n"
        );
    }

    #[test]
    fn when_items_side_by_side_hold_the_line_then_each_is_listed() {
        let headers = [
            "src/lib.rs:3-3 struct A".to_owned(),
            "src/lib.rs:3-3 struct B".to_owned(),
        ];
        let refusal = SideBySide {
            place: &place(3),
            headers: &headers,
            count: 2,
        };

        assert_eq!(
            side_by_side(&refusal),
            "excerpt: 2 items side by side hold line 3 of src/lib.rs; name one by its kind or a qualified name:\n  src/lib.rs:3-3 struct A\n  src/lib.rs:3-3 struct B\n"
        );
    }

    #[test]
    fn when_more_items_side_by_side_hold_the_line_than_are_listed_then_the_rest_are_counted() {
        let headers: Vec<String> = (0..LISTED_MATCHES_MAX)
            .map(|index| format!("src/lib.rs:3-3 struct S{index}"))
            .collect();
        let refusal = SideBySide {
            place: &place(3),
            headers: &headers,
            count: LISTED_MATCHES_MAX + 4,
        };

        let message = side_by_side(&refusal);

        assert!(
            message.starts_with("excerpt: 24 items side by side hold line 3 of src/lib.rs;"),
            "{message}"
        );
        assert!(message.ends_with("  and 4 more\n"), "{message}");
    }

    #[test]
    fn when_the_path_is_not_a_source_file_then_the_extensions_read_are_named() {
        assert_eq!(
            not_a_source_file("src"),
            "excerpt: a place names a line of one .rs, .ts, .mts, .cts, or .tsx file, and src is not one\n"
        );
    }
}

mod given_a_guard_denial {
    use super::*;
    use crate::guard::{Denial, Reader};

    fn denial(reader: Reader, path: &str) -> Denial {
        Denial {
            reader,
            path: path.to_owned(),
        }
    }

    #[test]
    fn when_rendered_then_it_names_the_read_and_offers_each_command_that_replaces_it_on_its_path() {
        let message = guard_denial(&denial(Reader::SedRange, "'my plan.rs'"));

        assert_eq!(
            message,
            "excerpt guard: blocked a `sed -n` line-range read of 'my plan.rs'.\n\
             Read code by item instead:\n\
             \x20 excerpt outline 'my plan.rs'\n\
             \x20 excerpt show NAME 'my plan.rs'\n\
             \x20 excerpt show 'my plan.rs':LINE\n\
             \x20 excerpt show 'my plan.rs':FIRST-LAST\n\
             `outline` lists every item in the file with the lines it spans; `show NAME` \
             prints the one NAME names, whole, NAME written as the outline prints it; `show` \
             at LINE prints the item holding that line, and at FIRST-LAST, such as a blocked \
             range, the items holding those lines. A line no item holds, such as an import, \
             is read with the Read tool's offset and limit.\n"
        );
    }

    #[test]
    fn when_rendered_for_each_reader_then_it_names_that_reader() {
        let rows = [
            (Reader::SedRange, "a `sed -n` line-range read"),
            (Reader::AwkRange, "an `awk` line-number read"),
            (Reader::WholeFileRead, "a subagent's whole-file Read"),
            (Reader::Head, "a `head` read"),
            (Reader::Tail, "a `tail` read"),
            (Reader::Cat, "a `cat` read"),
        ];
        for (reader, read) in rows {
            let message = guard_denial(&denial(reader, "src/plan.rs"));

            let headline = format!("excerpt guard: blocked {read} of src/plan.rs.\n");
            assert!(message.starts_with(&headline), "{message}");
        }
    }
}

mod given_a_guard_denial_naming_no_path {
    use super::*;
    use crate::guard::{Denial, Reader};

    #[test]
    #[should_panic(expected = "a denial names the file it blocked")]
    fn when_rendered_then_it_crashes() {
        let denial = Denial {
            reader: Reader::Cat,
            path: String::new(),
        };
        let _ = guard_denial(&denial);
    }
}

mod given_a_hook_input_it_cannot_use {
    use super::*;
    use crate::guard::HookInputFault;

    #[test]
    fn when_unreadable_then_the_message_says_why() {
        assert_eq!(
            hook_input_unreadable("broken pipe"),
            "excerpt guard: could not read the hook input: broken pipe\n"
        );
    }

    #[test]
    fn when_malformed_then_the_message_names_what_it_lacks() {
        let rows = [
            (
                HookInputFault::NotJson("expected value at line 1 column 1".to_owned()),
                "it is not JSON: expected value at line 1 column 1",
            ),
            (HookInputFault::NoToolName, "it holds no `tool_name`"),
            (
                HookInputFault::NoCommand,
                "a Bash call holds no `tool_input.command`",
            ),
            (
                HookInputFault::NoFilePath,
                "a Read call holds no `tool_input.file_path`",
            ),
        ];
        for (fault, detail) in rows {
            assert_eq!(
                hook_input_fault(&fault),
                format!("excerpt guard: the hook input is not what Claude Code sends: {detail}\n")
            );
        }
    }
}

mod given_a_query_fault {
    use super::*;

    #[test]
    fn when_a_name_leads_with_a_kind_keyword_then_the_message_names_the_name_to_pass() {
        assert_eq!(
            query_fault(&QueryFault::LeadingKind {
                keyword: "fn".to_owned(),
                name: "Fold::new".to_owned(),
            }),
            "excerpt: `uses` takes a name without its kind, and `fn` is one; pass `Fold::new`\n"
        );
    }

    #[test]
    fn when_a_kind_keyword_leads_no_name_then_the_message_names_the_shape_to_pass() {
        assert_eq!(
            query_fault(&QueryFault::LeadingKindBeforeNoName {
                keyword: "impl".to_owned(),
            }),
            "excerpt: `uses` takes a name without its kind, and `impl` is one; `uses` takes a name whose every segment is one identifier, such as `Fold` or `Fold::new`\n"
        );
    }

    #[test]
    fn when_a_segment_is_not_one_identifier_then_the_message_names_the_shape_to_pass() {
        assert_eq!(
            query_fault(&QueryFault::NotOneIdentifier("Display for Fold".to_owned())),
            "excerpt: `Display for Fold` is not one identifier; `uses` takes a name whose every segment is one, such as `Fold` or `Fold::new`\n"
        );
    }
}

mod given_a_usage_fault {
    use super::*;

    #[test]
    fn when_guard_is_given_an_argument_then_the_message_says_it_takes_none() {
        assert_eq!(
            usage_fault(&UsageFault::GuardArgument("--strict".to_owned())),
            "excerpt: guard takes no arguments, and `--strict` is one\nRun `excerpt --help` for the grammar.\n"
        );
    }

    #[test]
    fn when_the_command_is_unknown_then_every_command_is_named() {
        assert_eq!(
            usage_fault(&UsageFault::UnknownCommand("find".to_owned())),
            "excerpt: `find` is not a command; the commands are outline, show, uses, guard, and brief\nRun `excerpt --help` for the grammar.\n"
        );
    }

    #[test]
    fn when_brief_is_given_an_argument_then_the_message_says_it_takes_none() {
        assert_eq!(
            usage_fault(&UsageFault::BriefArgument("Explore".to_owned())),
            "excerpt: brief takes no arguments, and `Explore` is one\nRun `excerpt --help` for the grammar.\n"
        );
    }

    #[test]
    fn when_a_place_is_given_a_path_then_the_message_says_it_takes_none() {
        assert_eq!(
            usage_fault(&UsageFault::PlaceAndPath("src".to_owned())),
            "excerpt: a place names its own file, so show takes no path after it, and `src` is one\nRun `excerpt --help` for the grammar.\n"
        );
    }

    #[test]
    fn when_a_place_is_given_all_then_the_message_says_it_names_one_item() {
        assert_eq!(
            usage_fault(&UsageFault::PlaceAndAll),
            "excerpt: a place names one item, so show takes no --all with it\nRun `excerpt --help` for the grammar.\n"
        );
    }

    #[test]
    fn when_a_place_names_no_line_then_the_message_says_lines_count_from_1() {
        assert_eq!(
            usage_fault(&UsageFault::PlaceLine("src/lib.rs:0".to_owned())),
            "excerpt: `src/lib.rs:0` names no line of a file; lines are numbered from 1\nRun `excerpt --help` for the grammar.\n"
        );
    }

    #[test]
    fn when_a_range_ends_before_it_starts_then_the_message_says_so() {
        let message = usage_fault(&UsageFault::PlaceRange("a.rs:7-5".to_owned()));

        assert!(
            message.contains("`a.rs:7-5` names a range that ends before it starts"),
            "{message}"
        );
    }

    #[test]
    fn when_uses_is_given_no_name_then_the_message_asks_for_one() {
        assert_eq!(
            usage_fault(&UsageFault::MissingUsesName),
            "excerpt: uses needs the name whose uses to find\nRun `excerpt --help` for the grammar.\n"
        );
    }

    #[test]
    fn when_after_is_given_no_value_then_the_message_names_its_shape() {
        assert_eq!(
            usage_fault(&UsageFault::AfterValueMissing),
            "excerpt: --after needs the place a page ended at, written PATH:LINE\nRun `excerpt --help` for the grammar.\n"
        );
    }

    #[test]
    fn when_after_is_given_a_malformed_value_then_the_message_names_it_and_its_shape() {
        assert_eq!(
            usage_fault(&UsageFault::AfterValueMalformed("src/a.rs:0".to_owned())),
            "excerpt: `src/a.rs:0` is not a place written PATH:LINE, its line numbered from 1\nRun `excerpt --help` for the grammar.\n"
        );
    }

    #[test]
    fn when_after_is_given_twice_then_the_message_says_it_takes_one() {
        assert_eq!(
            usage_fault(&UsageFault::AfterRepeated),
            "excerpt: uses takes one --after\nRun `excerpt --help` for the grammar.\n"
        );
    }
}

mod given_a_rewrite {
    use super::*;
    use crate::brief::ADDITIONAL_CONTEXT_CHARACTERS_MAX;
    use crate::guard::Replacement;

    fn rewrite(count: usize) -> Rewrite {
        let replacement = Replacement {
            read: "sed -n 1,5p a.rs".to_owned(),
            excerpt: "excerpt show a.rs:1-5".to_owned(),
        };
        Rewrite {
            command: "ls; excerpt show a.rs:1-5".to_owned(),
            replacements: vec![replacement; count],
        }
    }

    #[test]
    fn when_rendered_then_it_names_each_read_and_what_replaced_it() {
        assert_eq!(
            guard_rewrite(&rewrite(1)),
            "excerpt guard replaced a read in this command:\n\
             \x20 `sed -n 1,5p a.rs` with `excerpt show a.rs:1-5`\n\
             The rest of the command is as it was written. Rust and TypeScript code is read \
             by item: `outline` lists every item in a file with the lines it spans, `show \
             PATH:FIRST-LAST` prints the items holding those lines, and `excerpt show NAME \
             PATH` prints the one NAME names.\n"
        );
    }

    #[test]
    fn when_rendered_naming_more_than_the_context_holds_then_the_rest_are_counted() {
        let count = 1_000;

        let message = guard_rewrite(&rewrite(count));

        assert!(message.chars().count() <= ADDITIONAL_CONTEXT_CHARACTERS_MAX);
        let listed_count = message.matches("  `sed -n").count();
        let unlisted = count.checked_sub(listed_count).unwrap();
        assert!(
            message.contains(&format!("\n  and {unlisted} more\n")),
            "{message}"
        );
    }

    #[test]
    #[should_panic(expected = "a rewritten command had a read replaced")]
    fn when_rendered_naming_no_replacement_then_it_crashes() {
        let _ = guard_rewrite(&rewrite(0));
    }
}

mod given_a_range {
    use super::*;

    const TEXT: &str = "use a;\nuse b;\n\nimpl P {\n    // note\n    fn f() {}\n}\n\nm!();\n";

    fn rendered(reached: &Reached) -> String {
        let outline = crate::item::outline(Language::Rust, TEXT);
        range_text(&RangeView {
            path: "a.rs",
            language: Language::Rust,
            items: &outline.items,
            text: TEXT,
            reached,
        })
    }

    #[test]
    fn when_rendered_then_its_items_come_first_and_then_what_it_leaves_out() {
        let reached = Reached {
            printed: vec![1],
            in_part: vec![0],
            left_out: Vec::new(),
            unheld: vec![Lines::new(1, 2), Lines::new(9, 9)],
        };

        assert_eq!(
            rendered(&reached),
            "a.rs:5-6 fn P::f\n     5\t    // note\n     6\t    fn f() {}\n\n\
             (not printed whole, only the members of it the range reaches; `show` at its first line prints it:\n\
             \x20 a.rs:4-7 impl P)\n\n\
             (no item holds lines 1-2 and 9 of a.rs; the Read tool's offset and limit read them)\n"
        );
    }

    #[test]
    fn when_a_container_s_first_line_does_not_print_it_then_the_note_does_not_say_so() {
        let filler = "    // note\n".repeat(ITEM_LINES_MAX);
        let rows = [
            format!("impl P {{\n{filler}    fn f() {{}}\n}}\n"),
            "impl P { fn f() {} }\n".to_owned(),
        ];
        for text in rows {
            let outline = crate::item::outline(Language::Rust, &text);
            let printed = range_text(&RangeView {
                path: "a.rs",
                language: Language::Rust,
                items: &outline.items,
                text: &text,
                reached: &Reached {
                    in_part: vec![0],
                    ..Reached::default()
                },
            });

            let last = text.lines().count();
            assert_eq!(
                printed,
                format!(
                    "(not printed whole, only the members of it the range reaches:\n  a.rs:1-{last} impl P)\n"
                )
            );
        }
    }

    #[test]
    fn when_items_are_past_its_bounds_then_they_are_listed() {
        let reached = Reached {
            left_out: vec![1],
            ..Reached::default()
        };

        assert_eq!(
            rendered(&reached),
            "(left out past the 20 items and 1000 lines a range prints:\n  a.rs:5-6 fn P::f)\n"
        );
    }

    #[test]
    fn when_it_reaches_nothing_then_it_says_its_lines_are_blank() {
        assert_eq!(
            rendered(&Reached::default()),
            "(the range holds only blank lines of a.rs)\n"
        );
    }

    #[test]
    fn when_it_starts_past_the_file_s_end_then_the_line_count_is_named() {
        assert_eq!(
            range_past_end("a.rs", 9),
            "(the range starts past the end of a.rs, which holds 9 lines)\n"
        );
    }

    #[test]
    fn when_no_item_holds_many_runs_of_lines_then_the_runs_past_the_bound_are_counted() {
        let unheld: Vec<Lines> = (0..LISTED_MATCHES_MAX + 3)
            .map(|run| Lines::new(run * 2 + 1, run * 2 + 1))
            .collect();
        let reached = Reached {
            unheld,
            ..Reached::default()
        };

        let message = rendered(&reached);

        assert!(
            message.starts_with("(no item holds lines 1, 3, 5, "),
            "{message}"
        );
        assert!(
            message.contains(", 39, and 3 more runs of lines of a.rs;"),
            "{message}"
        );
    }
}

mod given_the_subagent_brief {
    use super::*;
    use crate::brief::ADDITIONAL_CONTEXT_CHARACTERS_MAX;

    #[test]
    fn when_rendered_then_it_names_the_reading_commands_and_the_reads_the_guard_refuses() {
        let brief = subagent_brief();

        let expected = format!(
            "Read Rust and TypeScript code (.rs, .ts, .mts, .cts, or .tsx) by item with excerpt:\n\
             \x20 excerpt outline PATH\n\
             \x20 excerpt show NAME [PATH]\n\
             \x20 excerpt show PATH:LINE\n\
             \x20 excerpt show PATH:FIRST-LAST\n\
             \x20 excerpt uses NAME [PATH]\n\
             `outline` lists every item in a file, or in each source file under a directory, \
             with the lines it spans; `show NAME` prints the one NAME names, whole, NAME \
             written as the outline prints it; `show PATH:LINE` prints the item holding the \
             line, such as the line a compiler error names, and `show PATH:FIRST-LAST` the \
             items holding those lines; `uses` prints each line using NAME beneath the item \
             holding it, in place of `grep -n NAME`. The excerpt plugin's hook replaces \
             printing these files' lines from Bash through a `sed -n` line range, `awk` line \
             numbers, `head`, `tail`, or `cat` with the `show` or `outline` that answers it, \
             and refuses the whole command where a pipe, a pattern, a variable, or a heredoc \
             leaves it none, or where a step after the read can delete or overwrite files. It \
             refuses a Read of one past {SUBAGENT_READ_LINES_MAX} lines \
             that names no offset or limit. A line no item holds, such as an import, is read \
             with the Read tool's offset and limit.\n"
        );
        assert_eq!(brief, expected);
    }

    #[test]
    fn when_rendered_then_claude_code_adds_it_to_the_context_whole() {
        let characters = subagent_brief().chars().count();

        assert!(
            characters <= ADDITIONAL_CONTEXT_CHARACTERS_MAX,
            "{characters}"
        );
    }
}

mod given_the_help {
    use super::*;

    #[test]
    fn when_read_then_it_names_every_command_form() {
        let forms = [
            "excerpt outline [PATH...]",
            "excerpt show [--all] NAME [PATH...]",
            "excerpt show PATH:LINE",
            "excerpt show PATH:LINE:COLUMN",
            "excerpt show PATH:FIRST-LAST",
            "excerpt uses NAME [PATH...] [--after PATH:LINE]",
        ];
        for form in forms {
            assert!(HELP.contains(form), "{form}");
        }
    }

    #[test]
    fn when_read_then_exit_1_names_both_ways_a_resumed_uses_call_is_refused() {
        let words: Vec<&str> = HELP.split_whitespace().collect();
        let flowed = words.join(" ");
        let refusals = [
            "no line uses the name or none past the --after line",
            "the walk does not reach the --after file",
        ];
        for refusal in refusals {
            assert!(flowed.contains(refusal), "{refusal}");
        }
    }
}

mod given_a_uses_page {
    use super::*;
    use crate::uses::{Enclosing, Extent, UseLine, Uses};

    const COUNTS_NONE: &str = "(0 text matches of `plan` in comments, strings, and the like)";

    fn use_line(number: usize, enclosing: &Enclosing) -> UseLine {
        UseLine {
            number,
            text: format!("plan({number});"),
            extent: Extent::Whole,
            enclosing: enclosing.clone(),
        }
    }

    fn in_item(header: &str) -> Enclosing {
        Enclosing::Item(header.to_owned())
    }

    fn searched(lines: Vec<UseLine>, text_match_lines: Vec<usize>) -> Uses {
        Uses {
            lines,
            other_use_lines: Vec::new(),
            text_match_lines,
            first_error_line: None,
        }
    }

    fn file_lines(first: usize, last: usize) -> Vec<UseLine> {
        (first..=last)
            .map(|number| use_line(number, &Enclosing::File))
            .collect()
    }

    fn request<'request>(
        paths: &'request [String],
        after: Option<&'request Place>,
    ) -> UsesRequest<'request> {
        UsesRequest {
            name: "plan",
            shape: NameShape::Bare,
            paths,
            after,
        }
    }

    fn paged(request: UsesRequest<'_>, files: &[(&str, Uses)]) -> UsesEnd {
        let mut page = UsesPage::new(request);
        for (path, uses) in files {
            if page.push(path, uses).is_break() {
                break;
            }
        }
        page.finish()
    }

    fn printed(end: UsesEnd) -> String {
        match end {
            UsesEnd::Printed(text) => text,
            UsesEnd::NoUse(message) => panic!("no use printed: {message}"),
        }
    }

    fn numbered(number: usize) -> String {
        format!("{number:>6}\tplan({number});")
    }

    fn src() -> Vec<String> {
        vec!["src".to_owned()]
    }

    #[test]
    fn when_the_innermost_item_changes_then_each_stretch_is_headed_by_its_item_or_its_path() {
        let impl_header = "src/a.rs:3-12 impl Plan";
        let method_header = "src/a.rs:5-8 fn Plan::new";
        let uses = searched(
            vec![
                use_line(1, &Enclosing::File),
                use_line(3, &in_item(impl_header)),
                use_line(6, &in_item(method_header)),
                use_line(7, &in_item(method_header)),
                use_line(10, &in_item(impl_header)),
            ],
            Vec::new(),
        );
        let paths = src();
        let expected = [
            "src/a.rs".to_owned(),
            numbered(1),
            impl_header.to_owned(),
            numbered(3),
            method_header.to_owned(),
            numbered(6),
            numbered(7),
            impl_header.to_owned(),
            numbered(10),
            COUNTS_NONE.to_owned(),
        ];
        assert_eq!(
            printed(paged(request(&paths, None), &[("src/a.rs", uses)])),
            joined(&expected)
        );
    }

    #[test]
    fn when_a_file_holds_a_syntax_error_then_its_note_follows_its_uses() {
        let mut first = searched(file_lines(1, 1), Vec::new());
        first.first_error_line = Some(4);
        let second = searched(file_lines(2, 2), Vec::new());
        let paths = src();
        let expected = [
            "src/a.rs".to_owned(),
            numbered(1),
            "  (a syntax error at line 4; uses past it may be misread)".to_owned(),
            "src/b.rs".to_owned(),
            numbered(2),
            COUNTS_NONE.to_owned(),
        ];
        assert_eq!(
            printed(paged(
                request(&paths, None),
                &[("src/a.rs", first), ("src/b.rs", second)]
            )),
            joined(&expected)
        );
    }

    #[test]
    fn when_a_line_was_cut_then_it_is_marked_with_the_bound() {
        let mut line = use_line(1, &Enclosing::File);
        line.extent = Extent::Cut;
        let paths = src();
        let expected = [
            "src/a.rs".to_owned(),
            format!("{} [cut at 200 bytes]", numbered(1)),
            COUNTS_NONE.to_owned(),
        ];
        assert_eq!(
            printed(paged(
                request(&paths, None),
                &[("src/a.rs", searched(vec![line], Vec::new()))]
            )),
            joined(&expected)
        );
    }

    #[test]
    fn when_one_line_past_the_bound_arrives_then_the_page_breaks_naming_the_next_command() {
        let paths = vec!["src".to_owned(), "my tests".to_owned()];
        let mut page = UsesPage::new(request(&paths, None));
        let first = searched(file_lines(1, 60), Vec::new());
        let second = searched(file_lines(1, 41), Vec::new());

        assert!(page.push("src/a.rs", &first).is_continue());
        assert!(page.push("src/b.rs", &second).is_break());
        let text = printed(page.finish());

        let lines: Vec<&str> = text.lines().collect();
        let use_lines = lines.iter().filter(|line| line.contains('\t')).count();
        assert_eq!(use_lines, USES_LINES_MAX);
        assert_eq!(
            lines.last().copied(),
            Some(
                "more uses stand; the next page is: excerpt uses plan src 'my tests' --after src/b.rs:40"
            )
        );
    }

    #[test]
    fn when_exactly_the_bound_of_lines_arrives_then_nothing_more_is_said_to_stand() {
        let paths = src();
        let mut page = UsesPage::new(request(&paths, None));
        let uses = searched(file_lines(1, USES_LINES_MAX), Vec::new());

        assert!(page.push("src/a.rs", &uses).is_continue());
        let text = printed(page.finish());

        assert_eq!(text.lines().last(), Some(COUNTS_NONE));
        assert!(!text.contains("more uses stand"), "{text}");
    }

    #[test]
    fn when_a_line_under_two_items_would_cross_the_bound_then_both_entries_go_to_the_next_page() {
        let paths = src();
        let mut lines = file_lines(1, 99);
        lines.push(use_line(100, &in_item("src/a.rs:100-100 struct A")));
        lines.push(use_line(100, &in_item("src/a.rs:100-100 struct B")));
        let uses = searched(lines, Vec::new());
        let mut page = UsesPage::new(request(&paths, None));

        assert!(page.push("src/a.rs", &uses).is_break());
        let text = printed(page.finish());

        assert!(!text.contains(&numbered(100)), "{text}");
        assert_eq!(
            text.lines().last(),
            Some("more uses stand; the next page is: excerpt uses plan src --after src/a.rs:99")
        );
    }

    fn crowded_line(number: usize, entry_count: usize) -> Vec<UseLine> {
        (0..entry_count)
            .map(|index| {
                let header = format!("src/a.rs:{number}-{number} fn f{index}");
                use_line(number, &in_item(&header))
            })
            .collect()
    }

    #[test]
    fn when_one_line_holds_more_entries_than_the_bound_then_the_bound_is_printed_and_the_rest_counted()
     {
        let rows = [
            (
                1,
                "  (1 more item holding uses on line 1, left out at the page's bound of 100)",
            ),
            (
                5,
                "  (5 more items holding uses on line 1, left out at the page's bound of 100)",
            ),
        ];
        for (left_out, mark) in rows {
            let paths = src();
            let entry_count = USES_LINES_MAX.checked_add(left_out).unwrap();
            let mut page = UsesPage::new(request(&paths, None));

            let pushed = page.push(
                "src/a.rs",
                &searched(crowded_line(1, entry_count), Vec::new()),
            );
            let text = printed(page.finish());

            assert!(pushed.is_continue(), "{text}");
            let mut expected = Vec::new();
            for index in 0..USES_LINES_MAX {
                expected.push(format!("src/a.rs:1-1 fn f{index}"));
                expected.push(numbered(1));
            }
            expected.push(mark.to_owned());
            expected.push(COUNTS_NONE.to_owned());
            assert_eq!(text, joined(&expected));
        }
    }

    #[test]
    fn when_a_line_holding_more_entries_than_the_bound_has_a_line_after_it_then_the_next_page_resumes_past_it()
     {
        let paths = src();
        let entry_count = USES_LINES_MAX.checked_add(5).unwrap();
        let mut lines = crowded_line(1, entry_count);
        lines.push(use_line(2, &Enclosing::File));
        let mut page = UsesPage::new(request(&paths, None));

        let pushed = page.push("src/a.rs", &searched(lines, Vec::new()));
        let text = printed(page.finish());

        assert!(pushed.is_break(), "{text}");
        let use_lines = text.lines().filter(|line| line.contains('\t')).count();
        assert_eq!(use_lines, USES_LINES_MAX);
        assert_eq!(
            text.lines().last(),
            Some("more uses stand; the next page is: excerpt uses plan src --after src/a.rs:1")
        );
    }

    #[test]
    fn when_the_page_runs_to_the_walk_s_end_then_every_match_of_every_file_is_counted() {
        let paths = src();
        let first = searched(file_lines(2, 2), vec![1, 5]);
        let unused = searched(Vec::new(), vec![3]);
        let text = printed(paged(
            request(&paths, None),
            &[("src/a.rs", first), ("src/b.rs", unused)],
        ));
        assert_eq!(
            text.lines().last(),
            Some("(3 text matches of `plan` in comments, strings, and the like)")
        );
    }

    #[test]
    fn when_the_page_breaks_then_only_matches_up_to_its_last_printed_line_are_counted() {
        let paths = src();
        let first = searched(file_lines(1, USES_LINES_MAX), vec![50, 150]);
        let unused = searched(Vec::new(), vec![3]);
        let last = searched(file_lines(1, 1), vec![1]);
        let text = printed(paged(
            request(&paths, None),
            &[
                ("src/a.rs", first),
                ("src/b.rs", unused),
                ("src/c.rs", last),
            ],
        ));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines.get(lines.len().checked_sub(2).unwrap()).copied(),
            Some("(1 text match of `plan` in comments, strings, and the like)")
        );
    }

    #[test]
    fn when_resumed_then_lines_and_matches_at_or_before_the_resume_line_are_left_out() {
        let paths = src();
        let after = Place {
            path: "src/a.rs".to_owned(),
            line: 3,
        };
        let uses = searched(file_lines(2, 4), vec![1, 3, 5]);
        let expected = [
            "src/a.rs".to_owned(),
            numbered(4),
            "(1 text match of `plan` in comments, strings, and the like)".to_owned(),
        ];
        assert_eq!(
            printed(paged(request(&paths, Some(&after)), &[("src/a.rs", uses)])),
            joined(&expected)
        );
    }

    #[test]
    fn when_a_qualified_name_is_paged_then_its_other_uses_are_counted_beside_its_text_matches() {
        let paths = src();
        let mut uses = searched(file_lines(1, 1), vec![2]);
        uses.other_use_lines = vec![3, 4];
        let request = UsesRequest {
            name: "Plan::new",
            shape: NameShape::Qualified { last: "new" },
            paths: &paths,
            after: None,
        };
        let text = printed(paged(request, &[("src/a.rs", uses)]));
        assert_eq!(
            text.lines().last(),
            Some(
                "(2 uses of `new` not tied to `Plan::new`, and 1 text match of `new` in comments, strings, and the like)"
            )
        );
    }

    #[test]
    fn when_no_use_is_found_then_the_refusal_names_the_name_the_paths_and_the_counts() {
        let paths = vec!["src".to_owned(), "tests".to_owned()];
        assert_eq!(
            paged(
                request(&paths, None),
                &[("src/a.rs", searched(Vec::new(), vec![1, 2]))]
            ),
            UsesEnd::NoUse(
                "excerpt: no use of `plan` under src tests; 2 text matches of `plan` in comments, strings, and the like\n"
                    .to_owned()
            )
        );
    }

    #[test]
    fn when_no_use_stands_past_the_resume_point_then_the_refusal_names_it() {
        let paths = src();
        let after = Place {
            path: "src/a.rs".to_owned(),
            line: 9,
        };
        assert_eq!(
            paged(
                request(&paths, Some(&after)),
                &[("src/a.rs", searched(file_lines(1, 9), Vec::new()))]
            ),
            UsesEnd::NoUse(
                "excerpt: no use of `plan` under src past src/a.rs:9; 0 text matches of `plan` in comments, strings, and the like\n"
                    .to_owned()
            )
        );
    }

    #[test]
    fn when_the_resume_path_is_not_walked_then_the_refusal_names_it() {
        let paths = src();
        let after = Place {
            path: "src/gone.rs".to_owned(),
            line: 9,
        };
        assert_eq!(
            unwalked_after(&paths, &after),
            "excerpt: --after names src/gone.rs, which the walk of src does not reach; pass a path as uses printed it\n"
        );
    }
}

mod given_a_resume_point {
    use super::*;

    const SOURCES: [&str; 3] = ["src/a.rs", "src/b.rs", "src/c.rs"];

    fn path_of<'source>(source: &'source &str) -> &'source str {
        source
    }

    fn place(path: &str) -> Place {
        Place {
            path: path.to_owned(),
            line: 4,
        }
    }

    #[test]
    fn when_absent_then_every_source_is_walked() {
        assert_eq!(
            resumed(&SOURCES, None, path_of),
            Resumed::From(&SOURCES[..])
        );
    }

    #[test]
    fn when_it_names_a_walked_file_then_the_walk_resumes_at_that_file() {
        let after = place("src/b.rs");
        assert_eq!(
            resumed(&SOURCES, Some(&after), path_of),
            Resumed::From(&SOURCES[1..])
        );
    }

    #[test]
    fn when_it_names_a_file_the_walk_does_not_reach_then_it_is_unwalked() {
        let after = place("src/gone.rs");
        assert_eq!(
            resumed(&SOURCES, Some(&after), path_of),
            Resumed::Unwalked(&after)
        );
    }
}

mod given_a_uses_name {
    use super::*;
    use crate::uses;

    #[test]
    fn when_shaped_then_a_qualified_name_carries_its_last_segment() {
        let rows = [
            ("plan", NameShape::Bare),
            ("Plan::new", NameShape::Qualified { last: "new" }),
            ("Service.run", NameShape::Qualified { last: "run" }),
        ];
        for (text, expected) in rows {
            let name = uses::parse(text).unwrap();
            assert_eq!(NameShape::of(&name), expected, "{text}");
        }
    }
}
