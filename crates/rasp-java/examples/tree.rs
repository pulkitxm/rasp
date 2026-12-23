#![expect(clippy::print_stdout, reason = "an example reports on standard output")]
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use rasp_java::lint::{File, checkstyle::tree};

fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn printed(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let source = String::from_utf8_lossy(&bytes);
    let name = path.to_string_lossy();
    let file = File::new(&name, &source).ok()?;
    Some(tree::print(&file))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [base, gold] = args.as_slice() else {
        let file = args.first().map(Path::new);
        println!("{}", file.and_then(printed).unwrap_or_default());
        return;
    };
    let gold = std::fs::read_to_string(gold).unwrap_or_default();
    let lines: Vec<&str> = gold.lines().collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            let work = || {
                while let Some(line) = lines.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let (wanted, name) = line.split_once(' ').unwrap_or_default();
                    let found = printed(&Path::new(base).join(name));
                    let found = found
                        .map_or_else(|| "error".to_owned(), |text| format!("{:x}", hash(&text)));
                    if found != wanted {
                        println!("{wanted} {found} {name}");
                    }
                }
            };
            let builder = std::thread::Builder::new().stack_size(1 << 29);
            drop(builder.spawn_scoped(scope, work));
        }
    });
}
