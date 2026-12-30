use super::*;

extern crate std;

mod given_a_path {
    use super::*;
    use alloc::string::String;
    use alloc::vec::Vec;
    use std::ffi::OsStr;
    use std::path::Path;

    const PIECES: [&str; 6] = ["/", ".", "a", "rs", "ts", "\u{fffd}"];
    const PIECES_MAX: usize = 6;

    fn lengthened(paths: &[String]) -> Vec<String> {
        let mut longer = Vec::new();
        for path in paths {
            for piece in PIECES {
                let mut joined = path.clone();
                joined.push_str(piece);
                longer.push(joined);
            }
        }
        longer
    }

    #[test]
    fn when_classified_then_its_extension_names_the_language() {
        let rows = [
            ("src/lib.rs", Some(Language::Rust)),
            ("web/app.ts", Some(Language::TypeScript)),
            ("web/app.mts", Some(Language::TypeScript)),
            ("web/app.cts", Some(Language::TypeScript)),
            ("web/view.tsx", Some(Language::Tsx)),
            ("web/app.js", None),
            ("README.md", None),
            ("Makefile", None),
        ];
        for (path, language) in rows {
            assert_eq!(Language::of_path(path), language, "{path}");
        }
    }

    #[test]
    fn when_it_ends_or_starts_unusually_then_its_last_named_segment_decides() {
        let rows = [
            ("", None),
            (".", None),
            ("..", None),
            ("/", None),
            ("./.", None),
            ("rs", None),
            (".rs", None),
            ("dir/.rs", None),
            ("..rs", Some(Language::Rust)),
            (".a.rs", Some(Language::Rust)),
            ("a.b.rs", Some(Language::Rust)),
            ("a.ts.rs", Some(Language::Rust)),
            ("a.rs.b", None),
            ("a.rs.", None),
            ("a.rs ", None),
            ("a.RS", None),
            ("a.rs/", Some(Language::Rust)),
            ("a.rs//", Some(Language::Rust)),
            ("a.rs/.", Some(Language::Rust)),
            ("a.rs/./", Some(Language::Rust)),
            ("a.rs/..", None),
            ("dir.rs/file", None),
            ("dir.rs/file.ts", Some(Language::TypeScript)),
            ("../a.tsx", Some(Language::Tsx)),
            ("/a.rs", Some(Language::Rust)),
            ("dir\\a.rs", Some(Language::Rust)),
            ("\u{fffd}.rs", Some(Language::Rust)),
            ("a.r\u{fffd}", None),
        ];
        for (path, language) in rows {
            assert_eq!(Language::of_path(path), language, "{path:?}");
        }
    }

    #[test]
    fn when_built_from_any_few_pieces_then_the_standard_library_finds_the_same_extension() {
        let mut paths = Vec::from([String::new()]);
        for _ in 0..PIECES_MAX {
            paths = lengthened(&paths);
            for path in &paths {
                let extension = Path::new(path).extension();
                let expected = match extension.and_then(OsStr::to_str) {
                    Some("rs") => Some(Language::Rust),
                    Some("ts") => Some(Language::TypeScript),
                    _ => None,
                };
                assert_eq!(Language::of_path(path), expected, "{path:?}");
            }
        }
    }
}
