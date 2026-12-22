use std::fmt::Write as _;
use std::time::{Duration, Instant};

use rasp_infra::buf::{Memory, Report, lint};

fn run(files: impl IntoIterator<Item = (String, String)>) -> (Report, Duration) {
    let config =
        "version: v2\nlint:\n  use: [STANDARD, COMMENTS, UNARY_RPC, PACKAGE_NO_IMPORT_CYCLE]\n";
    let mut files: Memory = files.into_iter().collect();
    files.add("buf.yaml", config);
    let start = Instant::now();
    let report = lint(&files, ".");
    (report.unwrap_or_default(), start.elapsed())
}

#[test]
fn a_dense_graph_of_packages_without_a_cycle_is_quick() {
    let files = (0..40).map(|at| {
        let mut text = format!("syntax = \"proto3\";\npackage p{at};\n");
        for other in at + 1..40 {
            _ = writeln!(text, "import \"p{other}/a.proto\";");
        }
        (format!("p{at}/a.proto"), text)
    });
    let (report, time) = run(files);
    assert_eq!(report.files, 40);
    assert!(time < Duration::from_secs(10), "{time:?}");
}
