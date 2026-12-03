use std::collections::BTreeMap;

use claude_code_transcript::store::Thread;

use crate::facts::{Facts, Next};
use crate::search::{Pattern, Scope};
use crate::tally::{GROUPS_MAX, Group};
use crate::{Full, one_more, sum};

const THREAD_HEADER: &str = "thread\tpattern\tscope\tsearches\n";
const NEXT_HEADER: &str = "pattern\tscope\tnext\tsearches\n";

type KindCounts = BTreeMap<(Pattern, Scope), usize>;
type ThreadCounts = BTreeMap<Group, KindCounts>;

#[derive(Debug, Default)]
pub struct Searches {
    by_thread: ThreadCounts,
    by_next: BTreeMap<(Pattern, Scope, Next), usize>,
}

impl Pattern {
    const fn name(self) -> &'static str {
        match self {
            Self::Identifier => "identifier",
            Self::Alternation => "alternation",
            Self::Qualified => "qualified",
            Self::Declaration => "declaration",
            Self::Other => "other",
        }
    }
}

impl Scope {
    const fn name(self) -> &'static str {
        match self {
            Self::CodeFiles => "code files",
            Self::Tree => "tree",
            Self::OtherFiles => "other files",
        }
    }
}

impl Next {
    const fn name(self) -> &'static str {
        match self {
            Self::Show => "excerpt show",
            Self::Outline => "excerpt outline",
            Self::RangeRead => "range read",
            Self::Search => "search",
            Self::ReadRanged => "Read range",
            Self::ReadWhole => "Read whole",
            Self::Edit => "edit",
            Self::Other => "other",
            Self::NoCall => "none",
        }
    }
}

impl Searches {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// # Errors
    ///
    /// [`Full::Groups`] where a new thread would pass [`GROUPS_MAX`]; the transcript's
    /// searches are then left uncounted.
    ///
    /// # Panics
    ///
    /// When the two tables count different totals, which no facts can cause.
    pub fn take(&mut self, thread: &Thread, facts: &Facts) -> Result<(), Full> {
        if facts.searches.is_empty() {
            return Ok(());
        }
        let group = Group::of(thread);
        let thread_counts = counts_of(&mut self.by_thread, group)?;
        for call in &facts.searches {
            let pattern = call.search.pattern;
            let scope = call.search.scope;
            let in_thread = thread_counts.entry((pattern, scope)).or_default();
            *in_thread = one_more(*in_thread);
            let after = self.by_next.entry((pattern, scope, call.next)).or_default();
            *after = one_more(*after);
        }
        assert!(
            self.by_thread.len() <= GROUPS_MAX,
            "the groups stop at their bound"
        );
        let thread_total = threads_total(&self.by_thread);
        let next_total = total(self.by_next.values());
        assert_eq!(
            thread_total, next_total,
            "each search is counted in both tables"
        );
        Ok(())
    }

    /// # Panics
    ///
    /// When the two tables count different totals, which no facts can cause.
    #[must_use]
    pub fn tables(&self) -> String {
        let mut tables = String::from(THREAD_HEADER);
        for (group, counts) in &self.by_thread {
            for ((pattern, scope), searches) in counts {
                assert!(*searches > 0, "a row counts a search");
                let row = format!(
                    "{}\t{}\t{}\t{searches}\n",
                    group.name(),
                    pattern.name(),
                    scope.name()
                );
                tables.push_str(&row);
            }
        }
        tables.push('\n');
        tables.push_str(NEXT_HEADER);
        for ((pattern, scope, next), searches) in &self.by_next {
            assert!(*searches > 0, "a row counts a search");
            let row = format!(
                "{}\t{}\t{}\t{searches}\n",
                pattern.name(),
                scope.name(),
                next.name()
            );
            tables.push_str(&row);
        }
        let thread_total = threads_total(&self.by_thread);
        let next_total = total(self.by_next.values());
        assert_eq!(
            thread_total, next_total,
            "each search is counted in both tables"
        );
        tables
    }
}

fn counts_of(by_thread: &mut ThreadCounts, group: Group) -> Result<&mut KindCounts, Full> {
    let known = by_thread.contains_key(&group);
    if known || by_thread.len() < GROUPS_MAX {
        let counts = by_thread.entry(group).or_default();
        Ok(counts)
    } else {
        assert_eq!(
            by_thread.len(),
            GROUPS_MAX,
            "the groups stop at their bound"
        );
        Err(Full::Groups)
    }
}

fn threads_total(by_thread: &ThreadCounts) -> usize {
    let mut searches = 0;
    for counts in by_thread.values() {
        let in_thread = total(counts.values());
        searches = sum(searches, in_thread);
    }
    searches
}

fn total<'counts>(counts: impl Iterator<Item = &'counts usize>) -> usize {
    let mut searches = 0;
    for count in counts {
        searches = sum(searches, *count);
    }
    searches
}

#[cfg(test)]
mod tests;
