use std::io::Write as _;

pub(crate) fn skip(reason: &str) {
    assert!(
        std::env::var_os("CI").is_none(),
        "CI must have every reference tool, so no comparison passes by skipping: {reason}"
    );
    let thread = std::thread::current();
    let test = thread.name().unwrap_or("a comparison");
    drop(writeln!(
        std::io::stderr(),
        "SKIPPED the comparison in {test}: {reason}"
    ));
}
