use crate::exit::Exit;

pub struct Refusal<'text> {
    pub failures: &'text str,
    pub reason: &'text str,
}

/// # Panics
///
/// When the reason is empty, or the reason or the failures do not end their last line.
#[must_use]
pub fn ending(refusal: &Refusal<'_>) -> (Exit, String) {
    let Refusal { failures, reason } = *refusal;
    assert!(!reason.is_empty(), "a refusal states its reason");
    assert!(reason.ends_with('\n'), "a refusal's reason ends its line");
    if failures.is_empty() {
        (Exit::Refused, reason.to_owned())
    } else {
        assert!(failures.ends_with('\n'), "every read failure ends its line");
        let message = format!("{failures}{reason}");
        (Exit::Fault, message)
    }
}

#[cfg(test)]
mod tests;
