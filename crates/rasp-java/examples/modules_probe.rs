use rasp_java::lint::checkstyle::project::{Config, Module};
use rasp_java::lint::pmd::project::{Config as Pmd, Ruleset};

fn main() {
    for path in std::env::args().skip(1) {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let folder = std::path::Path::new(&path).parent().unwrap().to_owned();
        if text.contains("<ruleset") {
            let result = Ruleset::parse(&text)
                .ok_or_else(|| vec!["UNREADABLE".to_owned()])
                .and_then(|rules| Pmd::new(&rules).map(|_| ()));
            println!("{path}\tpmd\t{result:?}");
            continue;
        }
        let value =
            |name: &str| (name == "config_loc").then(|| folder.to_string_lossy().into_owned());
        let result = Module::parse_with(&text, &value)
            .ok_or_else(|| vec!["UNREADABLE".to_owned()])
            .and_then(|root| {
                Config::with_files(&root, &|name| {
                    std::fs::read_to_string(folder.join(name)).ok()
                })
                .map(|_| ())
            });
        println!("{path}\tcheckstyle\t{result:?}");
    }
}
