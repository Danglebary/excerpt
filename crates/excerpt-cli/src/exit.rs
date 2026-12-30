use std::process::ExitCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    Done,
    Refused,
    HookError,
    HookBlock,
    Fault,
    Usage,
}

impl From<Exit> for ExitCode {
    fn from(exit: Exit) -> Self {
        let code: u8 = match exit {
            Exit::Done => 0,
            Exit::Refused | Exit::HookError => 1,
            Exit::HookBlock => 2,
            Exit::Fault => 3,
            Exit::Usage => 64,
        };
        Self::from(code)
    }
}
