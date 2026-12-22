use rasp_ruby::parse::parse;
use rasp_ruby::source::Source;

fn main() {
    let mut args = std::env::args().skip(1);
    let version = args.next().unwrap().parse().unwrap();
    for path in std::fs::read_to_string(args.next().unwrap())
        .unwrap()
        .lines()
    {
        let Ok(src) = Source::decode(path, std::fs::read(path).unwrap()) else {
            println!("{path}\tundecodable");
            continue;
        };
        println!("{path}\t");
        for error in parse(&src, version).errors {
            let range = src.range(error.begin as usize, error.end as usize);
            println!(
                "\t{}:{}\t{}-{}\t{}",
                range.line(),
                range.column() + 1,
                error.begin,
                error.end,
                error.message
            );
        }
    }
}
