use alloc::format;

use super::*;

fn name(text: &str) -> Name {
    let Ok(parsed) = parse(text) else {
        panic!("{text} parses as a name");
    };
    parsed
}

const fn path_of(language: Language) -> &'static str {
    match language {
        Language::Rust => "src/a.rs",
        Language::TypeScript => "src/a.ts",
        Language::Tsx => "src/a.tsx",
    }
}

fn found(language: Language, text: &str, name_text: &str) -> FileUses {
    let name = name(name_text);
    let search = Search {
        language,
        path: path_of(language),
        text,
        name: &name,
    };
    find(&search)
}

fn searched(language: Language, text: &str, name_text: &str) -> Uses {
    match found(language, text, name_text) {
        FileUses::Searched(uses) => uses,
        FileUses::Screened => panic!("`{name_text}` is a whole word of the text"),
    }
}

fn rows(uses: &Uses) -> Vec<(usize, Option<&str>)> {
    uses.lines
        .iter()
        .map(|line| {
            let header = match &line.enclosing {
                Enclosing::Item(header) => Some(header.as_str()),
                Enclosing::File => None,
            };
            (line.number, header)
        })
        .collect()
}

fn numbers(uses: &Uses) -> Vec<usize> {
    uses.lines.iter().map(|line| line.number).collect()
}

mod given_a_name {
    use super::*;

    #[test]
    fn when_parsed_holding_one_identifier_then_it_is_one_segment() {
        assert_eq!(name("fold").segments(), ["fold"]);
    }

    #[test]
    fn when_parsed_holding_either_separator_then_both_split_segments() {
        assert_eq!(name("Fold::new").segments(), ["Fold", "new"]);
        assert_eq!(name("Service.run").segments(), ["Service", "run"]);
    }

    #[test]
    fn when_parsed_holding_a_private_name_then_its_hash_is_kept() {
        assert_eq!(name("#fold").segments(), ["#fold"]);
    }

    #[test]
    fn when_parsed_leading_with_a_kind_keyword_then_it_is_refused_naming_the_rest() {
        assert_eq!(
            parse("fn Fold::new"),
            Err(QueryFault::LeadingKind {
                keyword: "fn".to_owned(),
                name: "Fold::new".to_owned(),
            })
        );
    }

    #[test]
    fn when_parsed_holding_a_segment_of_several_words_then_it_is_refused() {
        assert_eq!(
            parse("Display for Fold"),
            Err(QueryFault::NotOneIdentifier("Display for Fold".to_owned()))
        );
    }

    #[test]
    fn when_parsed_holding_punctuation_in_a_segment_then_it_is_refused() {
        assert_eq!(
            parse("Fold::new()"),
            Err(QueryFault::NotOneIdentifier("new()".to_owned()))
        );
    }

    #[test]
    fn when_parsed_holding_only_blanks_then_it_is_refused_as_blank() {
        assert_eq!(parse("  "), Err(QueryFault::Empty));
    }

    #[test]
    fn when_parsed_starting_with_a_digit_then_it_is_refused() {
        for text in ["12", "1u8", "Fold::1u8"] {
            let Some(segment) = text.rsplit("::").next() else {
                unreachable!("a split yields a first piece");
            };

            assert_eq!(
                parse(text),
                Err(QueryFault::NotOneIdentifier(segment.to_owned())),
                "{text}"
            );
        }
    }

    #[test]
    fn when_parsed_holding_a_digit_or_dollar_past_a_start_then_it_is_one_segment() {
        for text in ["fold2", "_1", "$store", "a$b"] {
            assert_eq!(name(text).segments(), [text]);
        }
    }

    #[test]
    fn when_parsed_leading_with_a_kind_keyword_before_no_name_then_it_is_refused_naming_none() {
        assert_eq!(
            parse("impl Display for Fold"),
            Err(QueryFault::LeadingKindBeforeNoName {
                keyword: "impl".to_owned(),
            })
        );
    }
}

mod given_the_screen {
    use super::*;

    #[test]
    fn when_the_name_stands_only_inside_a_longer_word_then_the_file_is_screened() {
        assert_eq!(
            found(Language::Rust, "fn folder() {}\n", "fold"),
            FileUses::Screened
        );
    }

    #[test]
    fn when_a_dollar_leads_the_name_in_typescript_then_the_file_is_screened() {
        assert_eq!(
            found(Language::TypeScript, "const $fold = 1;\n", "fold"),
            FileUses::Screened
        );
    }

    #[test]
    fn when_a_dollar_leads_the_name_in_rust_then_it_is_a_text_match() {
        let uses = searched(
            Language::Rust,
            "macro_rules! m { ($fold:ident) => {}; }\n",
            "fold",
        );

        assert_eq!(rows(&uses), []);
        assert_eq!(uses.text_match_lines, [1]);
    }

    #[test]
    fn when_a_qualified_name_s_last_segment_stands_then_the_file_is_searched() {
        let uses = searched(Language::Rust, "fn f() { new(); }\n", "Fold::new");

        assert_eq!(rows(&uses), []);
        assert_eq!(uses.other_use_lines, [1]);
    }
}

mod given_rust_leaves {
    use super::*;

    #[test]
    fn when_a_macro_s_arguments_hold_the_name_then_it_is_a_use() {
        let uses = searched(Language::Rust, "fn f() {\n    vec![foo];\n}\n", "foo");

        assert_eq!(rows(&uses), [(2, Some("src/a.rs:1-3 fn f"))]);
        assert_eq!(uses.text_match_lines, Vec::<usize>::new());
    }

    #[test]
    fn when_a_macro_s_arguments_hold_default_then_it_is_a_use() {
        let uses = searched(
            Language::Rust,
            "fn f() {\n    assert_eq!(x, Default::default());\n}\n",
            "default",
        );

        assert_eq!(rows(&uses), [(2, Some("src/a.rs:1-3 fn f"))]);
    }

    #[test]
    fn when_a_macro_s_arguments_hold_a_lifetime_then_it_is_a_text_match() {
        let uses = searched(Language::Rust, "fn f() {\n    m!(&'a T);\n}\n", "a");

        assert_eq!(rows(&uses), []);
        assert_eq!(uses.text_match_lines, [2]);
    }

    #[test]
    fn when_a_raw_identifier_holds_the_name_then_it_is_a_use() {
        let uses = searched(Language::Rust, "fn f(r#type: u8) {}\n", "type");

        assert_eq!(rows(&uses), [(1, Some("src/a.rs:1-1 fn f"))]);
        assert_eq!(uses.text_match_lines, Vec::<usize>::new());
    }

    #[test]
    fn when_a_macro_call_passes_a_metavariable_then_it_is_a_text_match() {
        let uses = searched(Language::Rust, "fn f() {\n    m!($name);\n}\n", "name");

        assert_eq!(rows(&uses), []);
        assert_eq!(uses.text_match_lines, [2]);
    }

    #[test]
    fn when_a_macro_rules_body_holds_a_metavariable_then_it_is_a_text_match() {
        let uses = searched(
            Language::Rust,
            "macro_rules! m {\n    ($name:ident) => { $name };\n}\n",
            "name",
        );

        assert_eq!(rows(&uses), []);
        assert_eq!(uses.text_match_lines, [2, 2]);
    }

    #[test]
    fn when_a_loop_label_holds_the_name_then_it_is_a_text_match() {
        let uses = searched(
            Language::Rust,
            "fn f() {\n    'outer: loop {\n        break 'outer;\n    }\n}\n",
            "outer",
        );

        assert_eq!(rows(&uses), []);
        assert_eq!(uses.text_match_lines, [2, 3]);
    }

    #[test]
    fn when_a_lifetime_holds_the_name_then_it_is_a_text_match() {
        let uses = searched(Language::Rust, "fn f<'a>(x: &'a u8) {}\n", "a");

        assert_eq!(rows(&uses), []);
        assert_eq!(uses.text_match_lines, [1, 1]);
    }

    #[test]
    fn when_a_format_string_captures_the_name_then_it_is_a_text_match() {
        let uses = searched(
            Language::Rust,
            "fn f() {\n    println!(\"{fold}\");\n}\n",
            "fold",
        );

        assert_eq!(rows(&uses), []);
        assert_eq!(uses.text_match_lines, [2]);
    }

    #[test]
    fn when_an_outline_item_declares_the_name_then_it_is_left_out_of_every_count() {
        let uses = searched(Language::Rust, "fn new() {}\nfn f() { new(); }\n", "new");

        assert_eq!(rows(&uses), [(2, Some("src/a.rs:2-2 fn f"))]);
        assert_eq!(uses.text_match_lines, Vec::<usize>::new());
        assert_eq!(uses.other_use_lines, Vec::<usize>::new());
    }

    #[test]
    fn when_an_enum_variant_declares_the_name_then_it_is_a_use() {
        let uses = searched(Language::Rust, "enum E {\n    Fold,\n}\n", "Fold");

        assert_eq!(rows(&uses), [(2, Some("src/a.rs:1-3 enum E"))]);
    }

    #[test]
    fn when_a_field_declares_the_name_then_it_is_a_use() {
        let uses = searched(Language::Rust, "struct S {\n    fold: u8,\n}\n", "fold");

        assert_eq!(rows(&uses), [(2, Some("src/a.rs:1-3 struct S"))]);
    }

    #[test]
    fn when_an_import_renames_the_name_then_only_the_import_is_reported() {
        let uses = searched(
            Language::Rust,
            "use a::Fold as F;\nfn f() {\n    F::new();\n}\n",
            "Fold",
        );

        assert_eq!(rows(&uses), [(1, None)]);
        assert_eq!(uses.text_match_lines, Vec::<usize>::new());
    }

    #[test]
    fn when_two_items_on_one_line_each_hold_a_use_then_each_reports_its_own() {
        let uses = searched(Language::Rust, "struct A(Foo); struct B(Foo);\n", "Foo");

        assert_eq!(
            rows(&uses),
            [
                (1, Some("src/a.rs:1-1 struct A")),
                (1, Some("src/a.rs:1-1 struct B"))
            ]
        );
    }

    #[test]
    fn when_one_item_holds_several_uses_on_a_line_then_the_line_is_reported_once() {
        let uses = searched(Language::Rust, "fn f() { g(x, x); }\n", "x");

        assert_eq!(rows(&uses), [(1, Some("src/a.rs:1-1 fn f"))]);
    }

    #[test]
    fn when_an_item_s_uses_on_a_line_surround_a_nested_item_s_then_each_reports_the_line_once() {
        let uses = searched(
            Language::Rust,
            "mod m { use a::Foo; fn b() { Foo } use c::Foo; }\n",
            "Foo",
        );

        assert_eq!(
            rows(&uses),
            [
                (1, Some("src/a.rs:1-1 mod m")),
                (1, Some("src/a.rs:1-1 fn m::b"))
            ]
        );
    }

    #[test]
    fn when_a_macro_repetition_holds_default_then_it_is_a_use() {
        let uses = searched(
            Language::Rust,
            "macro_rules! m {\n    () => { $( Default::default(); )* };\n}\n",
            "default",
        );

        assert_eq!(rows(&uses), [(2, Some("src/a.rs:1-3 macro m"))]);
    }

    #[test]
    fn when_a_macro_repetition_holds_a_loop_label_then_it_is_a_text_match() {
        let uses = searched(
            Language::Rust,
            "macro_rules! m {\n    () => { $( 'Fold: loop {} )* };\n}\n",
            "Fold",
        );

        assert_eq!(rows(&uses), []);
        assert_eq!(uses.text_match_lines, [2]);
    }

    #[test]
    fn when_a_macro_matcher_holds_default_then_it_is_a_use() {
        let uses = searched(
            Language::Rust,
            "macro_rules! m {\n    (Default::default) => {};\n}\n",
            "default",
        );

        assert_eq!(rows(&uses), [(2, Some("src/a.rs:1-3 macro m"))]);
    }

    #[test]
    fn when_a_macro_repeated_matcher_holds_a_loop_label_then_it_is_a_text_match() {
        let uses = searched(
            Language::Rust,
            "macro_rules! m {\n    ($('Fold)*) => {};\n}\n",
            "Fold",
        );

        assert_eq!(rows(&uses), []);
        assert_eq!(uses.text_match_lines, [2]);
    }
}

mod given_typescript_leaves {
    use super::*;

    #[test]
    fn when_a_jsx_element_names_the_name_then_only_its_opening_tag_is_reported() {
        let uses = searched(Language::Tsx, "const e = <Foo>\n  x\n</Foo>;\n", "Foo");

        assert_eq!(rows(&uses), [(1, Some("src/a.tsx:1-3 const e"))]);
        assert_eq!(uses.text_match_lines, Vec::<usize>::new());
    }

    #[test]
    fn when_a_jsx_element_names_a_member_then_its_closing_tag_is_left_out() {
        let uses = searched(
            Language::Tsx,
            "const e = <Foo.Bar>\n  x\n</Foo.Bar>;\n",
            "Bar",
        );

        assert_eq!(rows(&uses), [(1, Some("src/a.tsx:1-3 const e"))]);
        assert_eq!(uses.text_match_lines, Vec::<usize>::new());
    }

    #[test]
    fn when_a_string_indexes_by_the_name_then_it_is_a_text_match() {
        let uses = searched(Language::TypeScript, "o['fold'];\n", "fold");

        assert_eq!(rows(&uses), []);
        assert_eq!(uses.text_match_lines, [1]);
    }

    #[test]
    fn when_a_private_name_shares_the_text_then_it_is_a_text_match_of_the_bare_name() {
        let text = "class C {\n  #fold = 1;\n  m() {\n    return this.#fold;\n  }\n}\n";

        let uses = searched(Language::TypeScript, text, "fold");

        assert_eq!(rows(&uses), []);
        assert_eq!(uses.text_match_lines, [2, 4]);
    }

    #[test]
    fn when_a_private_name_is_asked_for_then_its_leaves_are_uses() {
        let text = "class C {\n  #fold = 1;\n  m() {\n    return this.#fold;\n  }\n}\n";

        let uses = searched(Language::TypeScript, text, "#fold");

        assert_eq!(
            rows(&uses),
            [
                (2, Some("src/a.ts:1-6 class C")),
                (4, Some("src/a.ts:3-5 method C.m"))
            ]
        );
    }

    #[test]
    fn when_a_describe_block_holds_a_use_then_it_belongs_to_the_file() {
        let text = "describe('fold', () => {\n  it('works', () => {\n    fold();\n  });\n});\n";

        let uses = searched(Language::TypeScript, text, "fold");

        assert_eq!(rows(&uses), [(3, None)]);
        assert_eq!(uses.text_match_lines, [1]);
    }

    #[test]
    fn when_one_statement_declares_several_items_then_the_first_holds_the_use() {
        let uses = searched(Language::TypeScript, "const a = 1, b = f(x);\n", "f");

        assert_eq!(rows(&uses), [(1, Some("src/a.ts:1-1 const a"))]);
    }

    #[test]
    fn when_a_label_holds_the_name_then_it_is_a_text_match() {
        let uses = searched(
            Language::TypeScript,
            "outer: for (;;) {\n  break outer;\n}\n",
            "outer",
        );

        assert_eq!(rows(&uses), []);
        assert_eq!(uses.text_match_lines, [1, 2]);
    }
}

mod given_a_qualified_name {
    use super::*;

    const IMPL_IN_MODULE: &str = "mod outer {\n    impl Fold {\n        fn make() -> Self {\n            Self::new()\n        }\n    }\n}\n";

    #[test]
    fn when_self_is_written_inside_the_impl_then_every_spelling_of_the_path_matches() {
        for query in ["outer::Fold::new", "Fold::new", "crate::outer::Fold::new"] {
            let uses = searched(Language::Rust, IMPL_IN_MODULE, query);

            assert_eq!(
                rows(&uses),
                [(4, Some("src/a.rs:3-5 fn outer::Fold::make"))],
                "{query}"
            );
            assert_eq!(uses.other_use_lines, Vec::<usize>::new(), "{query}");
        }
    }

    #[test]
    fn when_self_is_written_inside_another_module_s_impl_then_it_is_an_other_use() {
        let uses = searched(Language::Rust, IMPL_IN_MODULE, "inner::Fold::new");

        assert_eq!(rows(&uses), []);
        assert_eq!(uses.other_use_lines, [4]);
    }

    #[test]
    fn when_a_macro_s_arguments_write_the_path_then_it_matches() {
        let uses = searched(
            Language::Rust,
            "fn f() {\n    assert_eq!(Fold::new(), x);\n}\n",
            "Fold::new",
        );

        assert_eq!(rows(&uses), [(2, Some("src/a.rs:1-3 fn f"))]);
    }

    #[test]
    fn when_a_macro_s_arguments_write_self_inside_the_impl_then_it_matches() {
        let text =
            "impl Fold {\n    fn make() -> Vec<Self> {\n        vec![Self::new()]\n    }\n}\n";

        let uses = searched(Language::Rust, text, "Fold::new");

        assert_eq!(rows(&uses), [(3, Some("src/a.rs:2-4 fn Fold::make"))]);
    }

    #[test]
    fn when_self_is_written_in_a_trait_body_inside_an_impl_then_it_is_an_other_use() {
        let text = "impl Fold {\n    fn f() {\n        trait Make {\n            fn make() -> Self {\n                Self::new()\n            }\n        }\n    }\n}\n";

        let uses = searched(Language::Rust, text, "Fold::new");

        assert_eq!(rows(&uses), []);
        assert_eq!(uses.other_use_lines, [5]);
    }

    #[test]
    fn when_a_macro_repetition_writes_the_path_then_it_matches() {
        let uses = searched(
            Language::Rust,
            "macro_rules! m {\n    ($($x:expr),*) => { $( outer::Fold::new($x); )* };\n}\n",
            "outer::Fold::new",
        );

        assert_eq!(rows(&uses), [(2, Some("src/a.rs:1-3 macro m"))]);
        assert_eq!(uses.other_use_lines, Vec::<usize>::new());
    }

    #[test]
    fn when_a_method_is_called_through_a_value_then_it_is_an_other_use() {
        let uses = searched(
            Language::Rust,
            "fn f(fold: Fold) {\n    fold.new();\n}\n",
            "Fold::new",
        );

        assert_eq!(rows(&uses), []);
        assert_eq!(uses.other_use_lines, [2]);
    }

    #[test]
    fn when_the_impl_declares_the_name_then_it_is_left_out_of_every_count() {
        let uses = searched(
            Language::Rust,
            "impl Fold {\n    fn new() {}\n}\n",
            "Fold::new",
        );

        assert_eq!(rows(&uses), []);
        assert_eq!(uses.other_use_lines, Vec::<usize>::new());
        assert_eq!(uses.text_match_lines, Vec::<usize>::new());
    }

    #[test]
    fn when_a_use_list_writes_the_path_then_it_matches() {
        for (text, query) in [
            ("use a::{Fold};\n", "a::Fold"),
            ("use a::{b::{Fold}};\n", "a::b::Fold"),
            ("use a::{b::Fold};\n", "a::b::Fold"),
        ] {
            let uses = searched(Language::Rust, text, query);

            assert_eq!(rows(&uses), [(1, None)], "{text}");
        }
    }

    #[test]
    fn when_rust_writes_a_path_then_it_matches_where_either_ends_the_other() {
        for (text, query) in [
            (
                "fn f() { crate::outer::Fold::new(); }\n",
                "outer::Fold::new",
            ),
            ("fn f() { a::Fold::new(); }\n", "Fold::new"),
            ("fn f() { <Fold as T>::new(); }\n", "Fold::new"),
            ("fn f() { Vec::<u8>::new(); }\n", "Vec::new"),
            ("fn f(x: a::Fold) {}\n", "a::Fold"),
            ("fn f(x: a::Fold<u8>) {}\n", "a::Fold"),
        ] {
            let uses = searched(Language::Rust, text, query);

            assert_eq!(numbers(&uses), [1], "{text}");
            assert_eq!(uses.other_use_lines, Vec::<usize>::new(), "{text}");
        }
    }

    #[test]
    fn when_rust_writes_a_path_neither_ends_then_it_is_an_other_use() {
        for (text, query) in [
            ("fn f() { a::Fold::new(); }\n", "b::Fold::new"),
            ("fn f() { new(); }\n", "Fold::new"),
            ("fn f() { super::new(); }\n", "Fold::new"),
        ] {
            let uses = searched(Language::Rust, text, query);

            assert_eq!(numbers(&uses), Vec::<usize>::new(), "{text}");
            assert_eq!(uses.other_use_lines, [1], "{text}");
        }
    }

    #[test]
    fn when_typescript_writes_a_path_then_it_matches_where_either_ends_the_other() {
        for (text, query) in [
            ("Fold.make();\n", "Fold.make"),
            ("a.Fold.make();\n", "Fold.make"),
            ("let t: A.B.Fold;\n", "B.Fold"),
            ("let t: A.B.Fold;\n", "A.B"),
        ] {
            let uses = searched(Language::TypeScript, text, query);

            assert_eq!(numbers(&uses), [1], "{text}");
            assert_eq!(uses.other_use_lines, Vec::<usize>::new(), "{text}");
        }
    }

    #[test]
    fn when_typescript_reaches_the_name_through_this_then_it_is_an_other_use() {
        let uses = searched(Language::TypeScript, "this.fold();\n", "C.fold");

        assert_eq!(rows(&uses), []);
        assert_eq!(uses.other_use_lines, [1]);
    }

    #[test]
    fn when_a_jsx_element_names_the_path_then_only_its_opening_tag_is_reported() {
        let uses = searched(
            Language::Tsx,
            "const e = <Foo.Bar>\n  x\n</Foo.Bar>;\n",
            "Foo.Bar",
        );

        assert_eq!(rows(&uses), [(1, Some("src/a.tsx:1-3 const e"))]);
        assert_eq!(uses.other_use_lines, Vec::<usize>::new());
    }
}

mod given_a_syntax_error {
    use super::*;

    #[test]
    fn when_the_error_leaves_the_next_item_whole_then_uses_on_both_sides_are_reported() {
        let text = "fn a() { let x = Fold::new(; }\nfn b() { Fold::new() }\n";

        let uses = searched(Language::Rust, text, "Fold");

        assert_eq!(numbers(&uses), [1, 2]);
        assert_eq!(uses.first_error_line, Some(1));
    }

    #[test]
    fn when_an_error_node_holds_the_name_then_it_is_a_text_match() {
        let text = "struct A { x: Fold,\nfn c() { Fold::new() }\n";

        let uses = searched(Language::Rust, text, "c");

        assert_eq!(rows(&uses), []);
        assert_eq!(uses.text_match_lines, [2]);
        assert!(uses.first_error_line.is_some());
    }

    #[test]
    fn when_a_use_past_the_error_is_misread_then_it_is_still_reported() {
        let text = "struct A { x: Fold,\nfn c() { Fold::new() }\n";

        let uses = searched(Language::Rust, text, "Fold");

        assert_eq!(numbers(&uses), [1, 2]);
    }

    #[test]
    fn when_only_a_missing_token_breaks_the_file_then_the_use_is_reported_and_the_line_noted() {
        let uses = searched(Language::Rust, "fn f() { foo(Fold }\n", "Fold");

        assert_eq!(rows(&uses), [(1, Some("src/a.rs:1-1 fn f"))]);
        assert_eq!(uses.first_error_line, Some(1));
    }

    #[test]
    fn when_typescript_breaks_a_call_then_uses_on_both_sides_are_reported() {
        let text = "function a() { const x = new Fold(; }\nfunction b() { return Fold.make(); }\n";

        let uses = searched(Language::TypeScript, text, "Fold");

        assert_eq!(numbers(&uses), [1, 2]);
        assert_eq!(uses.first_error_line, Some(1));
    }

    #[test]
    fn when_an_error_node_holds_a_declared_name_in_tsx_then_it_is_a_text_match() {
        let uses = searched(Language::Tsx, "const e = <Fold.Bar>\n", "e");

        assert_eq!(rows(&uses), []);
        assert_eq!(uses.text_match_lines, [1]);
    }

    #[test]
    fn when_an_error_node_holds_an_element_then_its_tag_is_a_use() {
        let uses = searched(Language::Tsx, "const e = <Fold.Bar>\n", "Fold");

        assert_eq!(numbers(&uses), [1]);
    }
}

mod given_a_use_line {
    use super::*;

    #[test]
    fn when_it_fits_the_bound_then_it_is_held_whole() {
        let uses = searched(Language::Rust, "fn f() {\n    vec![foo];\n}\n", "foo");

        let Some(line) = uses.lines.first() else {
            panic!("one line holds a use");
        };
        assert_eq!(line.text, "    vec![foo];");
        assert_eq!(line.extent, Extent::Whole);
    }

    #[test]
    fn when_it_runs_past_the_bound_then_it_is_cut_on_a_character_boundary() {
        let padding = "é".repeat(USE_LINE_BYTES_MAX);
        let text = format!("fn f() {{ foo(); }} // {padding}\n");

        let uses = searched(Language::Rust, &text, "foo");

        let Some(line) = uses.lines.first() else {
            panic!("one line holds a use");
        };
        assert_eq!(line.extent, Extent::Cut);
        assert!(line.text.len() <= USE_LINE_BYTES_MAX);
        assert!(text.starts_with(&line.text));
        assert!(line.text.len() + "é".len() > USE_LINE_BYTES_MAX);
    }

    #[test]
    fn when_it_ends_in_a_carriage_return_then_the_return_is_dropped() {
        let uses = searched(Language::Rust, "fn f() { foo(); }\r\n", "foo");

        let Some(line) = uses.lines.first() else {
            panic!("one line holds a use");
        };
        assert_eq!(line.text, "fn f() { foo(); }");
    }
}
