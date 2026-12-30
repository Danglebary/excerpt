use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::Duration;

use criterion::{Criterion, criterion_group, criterion_main};
use excerpt::exit_code;

const BINARY: &str = env!("CARGO_BIN_EXE_excerpt");
const SCRATCH_DIRECTORY: &str = env!("CARGO_TARGET_TMPDIR");
/// Files in the generated tree, and the items each holds.
const FILE_COUNT: usize = 200;
const ITEMS_PER_FILE: usize = 50;
const SAMPLE_COUNT: usize = 20;
const WARM_UP_SECONDS: u64 = 1;
const MEASUREMENT_SECONDS: u64 = 5;

/// One call: the arguments after the binary, the code it exits with, and the last line it
/// prints where that line is part of the outcome.
struct Call {
    name: &'static str,
    arguments: &'static [&'static str],
    exit_code: u8,
    last_line: Option<&'static str>,
}

const CALLS: [Call; 7] = [
    Call {
        name: "version",
        arguments: &["--version"],
        exit_code: exit_code::SUCCESS,
        last_line: None,
    },
    Call {
        name: "outline-tree",
        arguments: &["outline", "tree"],
        exit_code: exit_code::SUCCESS,
        last_line: None,
    },
    Call {
        name: "show-one-file",
        arguments: &["show", "Module7::item_3", "tree"],
        exit_code: exit_code::SUCCESS,
        last_line: None,
    },
    Call {
        name: "show-every-file",
        arguments: &["show", "--all", "item_3", "tree"],
        exit_code: exit_code::REFUSED,
        last_line: None,
    },
    Call {
        name: "uses-none-in-every-file",
        arguments: &["uses", "item_3", "tree"],
        exit_code: exit_code::REFUSED,
        last_line: None,
    },
    Call {
        name: "uses-first-page",
        arguments: &["uses", "value", "tree"],
        exit_code: exit_code::SUCCESS,
        last_line: Some(
            "more uses stand; the next page is: excerpt uses value tree --after tree/module_1.rs:150",
        ),
    },
    Call {
        name: "uses-one-file",
        arguments: &["uses", "Module7", "tree"],
        exit_code: exit_code::SUCCESS,
        last_line: None,
    },
];

fn call_by_kind(criterion: &mut Criterion) {
    let root = generated_tree();
    let mut group = criterion.benchmark_group("call");
    for call in &CALLS {
        let (status, stdout) = outcome(&root, call.arguments);
        assert_eq!(status, call.exit_code, "{} exits as it declares", call.name);
        if let Some(last_line) = call.last_line {
            assert_eq!(
                stdout.lines().last(),
                Some(last_line),
                "{} ends as it declares",
                call.name
            );
        }
        group.bench_function(call.name, |bencher| {
            bencher.iter(|| spawn(&root, call.arguments));
        });
    }
    group.finish();
}

/// `FILE_COUNT` files, each an impl of `ITEMS_PER_FILE` methods qualified by a type named
/// for the file, so a qualified name is held by one file and a bare one by all of them.
fn generated_tree() -> PathBuf {
    let root = Path::new(SCRATCH_DIRECTORY).join("process-bench");
    let tree = root.join("tree");
    fs::create_dir_all(&tree)
        .unwrap_or_else(|error| unreachable!("the bench tree is writable: {error}"));
    for file in 0..FILE_COUNT {
        let mut text = format!("impl Module{file} {{\n");
        for item in 0..ITEMS_PER_FILE {
            let method = format!("    fn item_{item}() {{\n        let value = {item};\n    }}\n");
            text.push_str(&method);
        }
        text.push_str("}\n");
        let path = tree.join(format!("module_{file}.rs"));
        fs::write(path, text)
            .unwrap_or_else(|error| unreachable!("the bench tree is writable: {error}"));
    }
    root
}

fn outcome(root: &Path, arguments: &[&str]) -> (u8, String) {
    let output = Command::new(BINARY)
        .args(arguments)
        .current_dir(root)
        .stderr(Stdio::null())
        .output()
        .unwrap_or_else(|error| unreachable!("the built binary starts: {error}"));
    let code = code_of(output.status);
    let Ok(stdout) = String::from_utf8(output.stdout) else {
        unreachable!("the binary prints UTF-8");
    };
    (code, stdout)
}

fn spawn(root: &Path, arguments: &[&str]) -> u8 {
    let status = Command::new(BINARY)
        .args(arguments)
        .current_dir(root)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap_or_else(|error| unreachable!("the built binary starts: {error}"));
    code_of(status)
}

fn code_of(status: ExitStatus) -> u8 {
    let Some(code) = status.code() else {
        unreachable!("the binary exits rather than being signaled");
    };
    let Ok(code) = u8::try_from(code) else {
        unreachable!("an exit code fits a u8");
    };
    code
}

fn configured() -> Criterion {
    let warm_up = Duration::from_secs(WARM_UP_SECONDS);
    let measurement = Duration::from_secs(MEASUREMENT_SECONDS);
    Criterion::default()
        .sample_size(SAMPLE_COUNT)
        .warm_up_time(warm_up)
        .measurement_time(measurement)
}

criterion_group! {
    name = benches;
    config = configured();
    targets = call_by_kind
}
criterion_main!(benches);
