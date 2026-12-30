use excerpt::place::Place;
use excerpt::report::{self, Skip};

pub fn no_sources(paths: &[String]) -> String {
    assert!(!paths.is_empty(), "a walk starts at one path or more");
    let extensions = report::extension_list();
    let walked = paths.join(" ");
    format!("excerpt: no {extensions} file under {walked}\n")
}

pub fn not_a_source_file(path: &str) -> String {
    let extensions = report::extension_list();
    format!("excerpt: a place names a line of one {extensions} file, and {path} is not one\n")
}

pub fn read_failure(path: &str, error: &str) -> String {
    format!("excerpt: could not read {path}: {error}\n")
}

pub fn skipped(path: &str, skip: &Skip) -> String {
    let reason = report::skip_reason(skip);
    format!("excerpt: {path}: {reason}\n")
}

pub fn too_many_files(files_max: usize) -> String {
    assert!(files_max > 0, "a walk reads at least one file");
    format!("excerpt: the paths hold more than {files_max} source files; name a narrower path\n")
}

pub fn unsupported(path: &str) -> String {
    let extensions = report::extension_list();
    format!("excerpt: {path} is not a file excerpt reads; it reads {extensions}\n")
}

pub fn unwalked_after(paths: &[String], after: &Place) -> String {
    assert!(!paths.is_empty(), "a uses call walks at least one path");
    assert!(after.line >= 1, "a resume line is numbered from 1");
    let Place { path, .. } = after;
    let walked = paths.join(" ");
    format!(
        "excerpt: --after names {path}, which the walk of {walked} does not reach; pass a path as uses printed it\n"
    )
}

#[cfg(test)]
mod tests;
