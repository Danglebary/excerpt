use super::*;

const CAPACITY: usize = 2;

fn visited(paths: &[&str]) -> Visited {
    let mut visited = Visited::new(CAPACITY);
    for path in paths {
        assert_eq!(visited.visit(PathBuf::from(path)), Visit::First);
    }
    visited
}

fn root(canonical: &str, argument: &str) -> Root {
    Root {
        canonical: PathBuf::from(canonical),
        argument: PathBuf::from(argument),
    }
}

mod given_no_visited_paths {
    use super::*;

    #[test]
    fn when_a_path_is_visited_then_it_is_first() {
        let mut visited = visited(&[]);

        assert_eq!(visited.visit(PathBuf::from("/a.rs")), Visit::First);
    }

    #[test]
    #[should_panic(expected = "a set of visited paths holds at least one")]
    fn when_made_with_no_capacity_then_it_panics() {
        let _ = Visited::new(0);
    }

    #[test]
    #[should_panic(expected = "a visited key is a canonical path")]
    fn when_a_relative_path_is_visited_then_it_panics() {
        let mut visited = visited(&[]);

        let _ = visited.visit(PathBuf::from("a.rs"));
    }
}

mod given_a_visited_path {
    use super::*;

    #[test]
    fn when_it_is_visited_again_then_it_is_a_repeat() {
        let mut visited = visited(&["/a.rs"]);

        assert_eq!(visited.visit(PathBuf::from("/a.rs")), Visit::Repeat);
    }

    #[test]
    fn when_it_is_visited_again_spelled_with_a_trailing_separator_then_it_is_a_repeat() {
        let mut visited = visited(&["/src"]);

        assert_eq!(visited.visit(PathBuf::from("/src/")), Visit::Repeat);
    }

    #[test]
    fn when_another_path_is_visited_then_it_is_first() {
        let mut visited = visited(&["/a.rs"]);

        assert_eq!(visited.visit(PathBuf::from("/b.rs")), Visit::First);
    }
}

mod given_as_many_visited_paths_as_the_capacity {
    use super::*;

    #[test]
    fn when_another_path_is_visited_then_the_set_is_full() {
        let mut visited = visited(&["/a.rs", "/b.rs"]);

        assert_eq!(visited.visit(PathBuf::from("/c.rs")), Visit::Full);
    }

    #[test]
    fn when_a_visited_path_is_visited_again_then_it_is_a_repeat() {
        let mut visited = visited(&["/a.rs", "/b.rs"]);

        assert_eq!(visited.visit(PathBuf::from("/a.rs")), Visit::Repeat);
    }

    #[test]
    fn when_another_path_is_refused_then_it_stays_unvisited() {
        let mut visited = visited(&["/a.rs", "/b.rs"]);
        assert_eq!(visited.visit(PathBuf::from("/c.rs")), Visit::Full);

        assert_eq!(visited.visit(PathBuf::from("/c.rs")), Visit::Full);
    }
}

mod given_a_walked_path {
    use super::*;

    #[test]
    fn when_it_is_the_argument_itself_then_the_key_is_the_canonical_path() {
        let key = root("/home/src/a.rs", "src/a.rs").key(Path::new("src/a.rs"));

        assert_eq!(key, PathBuf::from("/home/src/a.rs"));
    }

    #[test]
    fn when_it_is_beneath_the_argument_then_the_key_is_the_canonical_path_joined_with_the_rest() {
        let key = root("/home/src", "src").key(Path::new("src/sub/a.rs"));

        assert_eq!(key, PathBuf::from("/home/src/sub/a.rs"));
    }

    #[test]
    fn when_it_is_beneath_the_working_directory_then_the_key_drops_its_prefix() {
        let key = root("/home", ".").key(Path::new("./src/a.rs"));

        assert_eq!(key, PathBuf::from("/home/src/a.rs"));
    }

    #[test]
    fn when_the_argument_ends_in_a_separator_then_the_key_is_the_same() {
        let key = root("/home/src", "src/").key(Path::new("src/a.rs"));

        assert_eq!(key, PathBuf::from("/home/src/a.rs"));
    }

    #[test]
    #[should_panic(expected = "a walk yields paths beneath its argument")]
    fn when_it_is_not_beneath_the_argument_then_it_panics() {
        let _ = root("/home/src", "src").key(Path::new("other/a.rs"));
    }

    #[test]
    #[should_panic(expected = "a canonical path is absolute")]
    fn when_the_canonical_path_is_relative_then_it_panics() {
        let _ = root("home/src", "src").key(Path::new("src/a.rs"));
    }
}
