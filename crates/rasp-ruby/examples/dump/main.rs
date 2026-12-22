mod print;

use std::io::Write as _;

fn main() {
    let version = std::env::args().nth(1).unwrap().replace('.', "");
    let version = version.parse().unwrap();
    let list = std::fs::read_to_string(std::env::args().nth(2).unwrap()).unwrap();
    let mut stdout = std::io::BufWriter::new(std::io::stdout().lock());
    for path in list.lines() {
        let bytes = std::fs::read(path).unwrap();
        let text = print::print(path, bytes, version);
        write!(stdout, "=== {path}\n{text}").unwrap();
    }
}
