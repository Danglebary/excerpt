use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visit {
    First,
    Repeat,
    Full,
}

#[derive(Debug)]
pub struct Visited {
    keys: HashSet<PathBuf>,
    capacity: usize,
}

impl Visited {
    /// # Panics
    ///
    /// When `capacity` is zero.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0, "a set of visited paths holds at least one");
        Self {
            keys: HashSet::new(),
            capacity,
        }
    }

    /// # Panics
    ///
    /// When `key` is a relative path, or when the set holds more keys than its capacity.
    pub fn visit(&mut self, key: PathBuf) -> Visit {
        assert!(key.is_absolute(), "a visited key is a canonical path");
        assert!(
            self.keys.len() <= self.capacity,
            "the visited keys stay within their capacity"
        );
        if self.keys.contains(&key) {
            return Visit::Repeat;
        }
        if self.keys.len() < self.capacity {
            let inserted = self.keys.insert(key);
            assert!(inserted, "a key the set did not hold is inserted");
            assert!(
                self.keys.len() <= self.capacity,
                "an inserted key leaves the set within its capacity"
            );
            Visit::First
        } else {
            Visit::Full
        }
    }
}

#[derive(Debug)]
pub struct Root {
    pub canonical: PathBuf,
    pub argument: PathBuf,
}

impl Root {
    /// # Panics
    ///
    /// When the canonical path is relative, or when `walked` is not beneath the argument.
    #[must_use]
    pub fn key(&self, walked: &Path) -> PathBuf {
        assert!(self.canonical.is_absolute(), "a canonical path is absolute");
        let Ok(relative) = walked.strip_prefix(&self.argument) else {
            unreachable!("a walk yields paths beneath its argument");
        };
        if relative.as_os_str().is_empty() {
            self.canonical.clone()
        } else {
            self.canonical.join(relative)
        }
    }
}

#[cfg(test)]
mod tests;
