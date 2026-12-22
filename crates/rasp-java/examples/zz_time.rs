use std::time::Instant;
fn main() {
    let run = || {
        for name in std::env::args().skip(1) {
            let source = std::fs::read_to_string(&name).unwrap_or_default();
            let mut at = Instant::now();
            let mut lap = |what: &str| {
                print!("{what} {} ", at.elapsed().as_millis());
                at = Instant::now();
            };
            let Ok(file) = rasp_java::lint::File::new("T.java", &source) else {
                println!("parse");
                continue;
            };
            lap("parse");
            let types = file.types();
            let ids: Vec<_> = file.nodes().map(|(id, _)| id).collect();
            let exprs: Vec<_> = ids
                .iter()
                .copied()
                .filter(|id| types.is_expression(*id))
                .collect();
            lap("start");
            for id in &exprs {
                types.name_kind(*id);
                types.reference(*id);
            }
            lap("names");
            for id in &exprs {
                types.type_of(*id);
            }
            lap("types");
            for id in &exprs {
                types.constant(*id);
            }
            lap("const");
            for id in &exprs {
                types.conversion(*id);
            }
            lap("conv");
            println!("{}", name.rsplit('/').next().unwrap_or(""));
        }
    };
    let _ = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(run)
        .unwrap()
        .join();
}
