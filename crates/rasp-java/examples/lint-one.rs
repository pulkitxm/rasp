use rasp_java::lint::checkstyle;

fn main() {
    for path in std::env::args().skip(1) {
        let source = std::fs::read(&path).unwrap_or_default();
        let name = path.rsplit('/').next().unwrap_or(&path);
        match checkstyle::check(name, &String::from_utf8_lossy(&source)) {
            Ok(found) => {
                for finding in found {
                    let column = finding.column.unwrap_or_default();
                    println!("{name} {} {column} {}", finding.line, finding.rule);
                }
            }
            Err(error) => println!("{name}: error at {}: {}", error.offset, error.message),
        }
    }
}
