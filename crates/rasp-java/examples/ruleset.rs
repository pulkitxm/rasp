#![expect(clippy::print_stdout, reason = "an example reports on standard output")]
use std::io::Write as _;

use rasp_java::lint::pmd::project::{Config, Ruleset};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [rules, files @ ..] = args.as_slice() else {
        println!("ruleset RULES.xml FILE...");
        return;
    };
    let text = std::fs::read_to_string(rules).unwrap_or_default();
    let config = match Ruleset::parse(&text)
        .ok_or_else(Vec::new)
        .and_then(|rules| Config::new(&rules))
    {
        Ok(config) => config,
        Err(missing) => {
            println!("missing {} {missing:?}", missing.len());
            return;
        }
    };
    let with_messages = std::env::var_os("MESSAGES").is_some();
    let mut out = std::io::stdout().lock();
    for path in files {
        let bytes = std::fs::read(path).unwrap_or_default();
        let found = config.check(path, &String::from_utf8_lossy(&bytes));
        for one in found.unwrap_or_default() {
            let ((line, column), (end, last)) = (one.start, one.end);
            let message = one.message.replace('\n', "\\n");
            let message = if with_messages {
                format!("\t{message}")
            } else {
                String::new()
            };
            drop(writeln!(
                out,
                "{path}\t{line}\t{column}\t{end}\t{last}\t{}\t{}{message}",
                one.rule, one.priority
            ));
        }
    }
}
