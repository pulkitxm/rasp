#![expect(clippy::print_stdout, reason = "an example reports on standard output")]
use std::io::Write as _;
use std::path::Path;

use rasp_java::lint::checkstyle::project::{Config, Module};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [rules, files @ ..] = args.as_slice() else {
        println!("modules RULES.xml FILE...");
        return;
    };
    let folder = Path::new(rules).parent().unwrap_or_else(|| Path::new(""));
    let read = |name: &str| std::fs::read_to_string(folder.join(name)).ok();
    let text = std::fs::read_to_string(rules).unwrap_or_default();
    let rules = match rules.as_str() {
        "sun" => Some(Module::sun()),
        _ => Module::parse(&text),
    };
    let config = match rules
        .ok_or_else(Vec::new)
        .and_then(|rules| Config::with_files(&rules, &read))
    {
        Ok(config) => config,
        Err(missing) => {
            println!("missing {} {missing:?}", missing.len());
            return;
        }
    };
    let mut out = std::io::stdout().lock();
    let firsts = config.firsts(files.iter().map(String::as_str));
    for (path, is_first) in files.iter().zip(firsts) {
        let bytes = std::fs::read(path).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        let found = if is_first {
            config.check_first(path, &text)
        } else {
            config.check(path, &text)
        };
        if let Err(error) = &found {
            let (at, reason) = (error.offset, &error.message);
            drop(writeln!(std::io::stderr(), "{path}\t{at}\t{reason}"));
        }
        for one in found.unwrap_or_default() {
            let column = one.column.unwrap_or(0);
            drop(writeln!(
                out,
                "{path}\t{}\t{column}\t{}",
                one.line, one.rule
            ));
        }
    }
}
