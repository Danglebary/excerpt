use super::*;

mod given_place_refusals {
    use super::*;

    #[test]
    fn when_the_path_is_not_a_source_file_then_the_extensions_read_are_named() {
        assert_eq!(
            not_a_source_file("src"),
            "excerpt: a place names a line of one .rs, .ts, .mts, .cts, or .tsx file, and src is not one\n"
        );
    }
}

mod given_a_uses_page {
    use super::*;

    #[test]
    fn when_the_resume_path_is_not_walked_then_the_refusal_names_it() {
        let paths = ["src".to_owned()];
        let after = Place {
            path: "src/gone.rs".to_owned(),
            line: std::num::NonZeroUsize::new(9).unwrap(),
        };
        assert_eq!(
            unwalked_after(&paths, &after),
            "excerpt: --after names src/gone.rs, which the walk of src does not reach; pass a path as uses printed it\n"
        );
    }
}
