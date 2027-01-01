use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output};

pub(crate) const STARTS: usize = 3;

pub(crate) fn told_by(
    program: &Path,
    root: &Path,
    args: &[String],
    note: &mut dyn FnMut(String),
) -> Option<Output> {
    for start in 1..=STARTS {
        let output = Command::new(program)
            .args(args)
            .current_dir(root)
            .output()
            .unwrap();
        if output.status.code().is_some() {
            return Some(output);
        }
        note(format!(
            "start {start} of {STARTS}: hadolint itself was killed, {}",
            output.status
        ));
    }
    None
}

pub(crate) fn told_by_hadolint(hadolint: &Path, root: &Path, args: &[String]) -> Output {
    let mut note = |line| writeln!(std::io::stderr(), "{line}").unwrap();
    told_by(hadolint, root, args, &mut note)
        .expect("hadolint itself was killed by a signal at every start")
}
