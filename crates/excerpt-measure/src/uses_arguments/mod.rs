use excerpt::place::Place;

const AFTER_FLAG: &str = "--after";
const AFTER_ASSIGNMENT: &str = "--after=";
const OPERANDS_MARK: &str = "--";
const FLAG_OPENING: char = '-';
const HYPHEN_ALONE: &str = "-";
const WORKING_DIRECTORY: &str = ".";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsesArguments {
    pub name: Option<String>,
    pub paths: Vec<Option<String>>,
}

enum Word<'word> {
    Operand,
    OperandsMark,
    After,
    AfterAssigned(&'word str),
    UnknownFlag,
}

/// # Panics
///
/// When more operands are read than there are words, which reading each once rules out.
#[must_use]
pub fn uses_arguments(words: &[Option<String>]) -> Option<UsesArguments> {
    let mut resumes = false;
    let mut operands: Vec<Option<String>> = Vec::new();
    let mut rest = words.iter();
    while let Some(word) = rest.next() {
        let resumes_here = match word_of(word.as_deref()) {
            Word::Operand => {
                operands.push(word.clone());
                false
            }
            Word::OperandsMark => {
                operands.extend(rest.by_ref().cloned());
                false
            }
            Word::After => {
                let value = rest.next()?;
                if !names_a_place(value.as_deref()) {
                    return None;
                }
                true
            }
            Word::AfterAssigned(value) => {
                if !names_a_place(Some(value)) {
                    return None;
                }
                true
            }
            Word::UnknownFlag => return None,
        };
        if resumes_here {
            if resumes {
                return None;
            }
            resumes = true;
        }
    }
    assert!(
        operands.len() <= words.len(),
        "every operand is one of the words"
    );
    let (name, paths) = operands.split_first()?;
    let paths = if paths.is_empty() {
        vec![Some(WORKING_DIRECTORY.to_owned())]
    } else {
        paths.to_vec()
    };
    Some(UsesArguments {
        name: name.clone(),
        paths,
    })
}

fn word_of(word: Option<&str>) -> Word<'_> {
    let Some(text) = word else {
        return Word::Operand;
    };
    if let Some(value) = text.strip_prefix(AFTER_ASSIGNMENT) {
        return Word::AfterAssigned(value);
    }
    match text {
        AFTER_FLAG => Word::After,
        OPERANDS_MARK => Word::OperandsMark,
        HYPHEN_ALONE => Word::Operand,
        flag if flag.starts_with(FLAG_OPENING) => Word::UnknownFlag,
        _ => Word::Operand,
    }
}

fn names_a_place(value: Option<&str>) -> bool {
    match value {
        Some(value) => Place::from_after_value(value).is_ok(),
        None => true,
    }
}

#[cfg(test)]
mod tests;
