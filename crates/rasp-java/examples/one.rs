#![expect(clippy::print_stdout, reason = "an example reports on standard output")]
use rasp_java::{Options, Style, format};

fn main() {
    let mut args = std::env::args().skip(1);
    let style = args.next().unwrap_or_default();
    let options = Options {
        style: if style == "aosp" {
            Style::Aosp
        } else {
            Style::Google
        },
        ..Options::default()
    };
    let source = std::fs::read_to_string(args.next().unwrap_or_default()).unwrap_or_default();
    match format(&source, &options) {
        Ok(text) => print!("{text}"),
        Err(error) => println!("error at {}: {}", error.offset, error.message),
    }
}
