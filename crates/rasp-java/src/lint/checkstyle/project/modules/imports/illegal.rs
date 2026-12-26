use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::pattern::Pattern;
use super::{imports, no_tokens};

enum Illegal {
    Names {
        packages: Vec<String>,
        types: Vec<String>,
    },
    Patterns(Vec<Pattern>),
}

impl Illegal {
    fn new(options: &mut Options<'_>) -> Self {
        let packages = options.words("illegalPkgs", "sun");
        let classes = options.words("illegalClasses", "");
        let modules = options.words("illegalModules", "");
        if !options.flag("regexp", false) {
            return Self::Names {
                packages,
                types: [classes, modules].concat(),
            };
        }
        let mut patterns = Vec::new();
        for package in packages {
            patterns.push(options.compile("illegalPkgs", &format!("{package}\\..*")));
        }
        for class in classes {
            patterns.push(options.compile("illegalClasses", &class));
        }
        for module in modules {
            patterns.push(options.compile("illegalModules", &module));
        }
        Self::Patterns(patterns)
    }

    fn has(&self, name: &str) -> bool {
        match self {
            Self::Names { packages, types } => {
                let in_package = |package: &String| {
                    name.strip_prefix(package.as_str())
                        .is_some_and(|rest| rest.starts_with('.'))
                };
                packages.iter().any(in_package) || types.iter().any(|known| known == name)
            }
            Self::Patterns(patterns) => patterns.iter().any(|pattern| pattern.is_match(name)),
        }
    }
}

pub(super) fn build(options: &mut Options<'_>) -> Check {
    no_tokens(options);
    let illegal = Illegal::new(options);
    Box::new(move |source, found| {
        for import in imports(source) {
            if illegal.has(&import.name) {
                let message = format!("The import `{}` is not allowed", import.name);
                found.node(source, import.at, message);
            }
        }
    })
}
