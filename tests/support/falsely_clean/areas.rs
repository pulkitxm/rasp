use crate::run::Project;
use crate::samples::{BESIDE, SAMPLES, Sample, secret};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub(crate) enum Command {
    Check,
    Security,
    Lint,
    Fmt,
    FmtCheck,
    Spell,
    Deadcode,
    I18n,
    Schema,
    Audit,
    Browser,
    Ci,
}

impl Command {
    pub(crate) const ALL: [Self; 12] = [
        Self::Check,
        Self::Security,
        Self::Lint,
        Self::Fmt,
        Self::FmtCheck,
        Self::Spell,
        Self::Deadcode,
        Self::I18n,
        Self::Schema,
        Self::Audit,
        Self::Browser,
        Self::Ci,
    ];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Security => "check --rule secrets",
            Self::Lint => "lint",
            Self::Fmt => "fmt",
            Self::FmtCheck => "fmt --check",
            Self::Spell => "spell",
            Self::Deadcode => "deadcode",
            Self::I18n => "i18n check",
            Self::Schema => "schema validate",
            Self::Audit => "audit web --static-only",
            Self::Browser => "audit web",
            Self::Ci => "ci",
        }
    }

    pub(crate) const fn takes_files(self) -> bool {
        !matches!(
            self,
            Self::I18n | Self::Audit | Self::Browser | Self::Ci | Self::Deadcode
        )
    }

    pub(crate) fn args(self, format: Format) -> Option<Vec<&'static str>> {
        let option = match self {
            Self::Lint | Self::Fmt | Self::FmtCheck => "--output-format",
            Self::Deadcode => "--reporter",
            Self::Ci => "--report",
            _ => "--format",
        };
        let value = match (self, format) {
            (_, Format::Text) => None,
            (Self::Deadcode, Format::Github) => Some("github-actions"),
            (Self::Deadcode, Format::Sarif) => Some("codeclimate"),
            (Self::Audit | Self::Browser, Format::Sarif) => Some("markdown"),
            (Self::Ci, Format::Json) => Some("json=report"),
            (Self::Ci, Format::Sarif) => Some("sarif=report"),
            (Self::Ci, Format::Github) => return None,
            (_, Format::Json) => Some("json"),
            (_, Format::Sarif) => Some("sarif"),
            (_, Format::Github) => Some("github"),
        };
        let mut args: Vec<&str> = self.name().split(' ').collect();
        args.extend(value.into_iter().flat_map(|value| [option, value]));
        Some(args)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Format {
    Text,
    Json,
    Sarif,
    Github,
}

impl Format {
    pub(crate) const ALL: [Self; 4] = [Self::Text, Self::Json, Self::Sarif, Self::Github];
}

#[derive(Clone, Debug)]
pub(crate) struct Subject {
    pub(crate) language: &'static str,
    pub(crate) engine: &'static str,
    pub(crate) file: &'static str,
    pub(crate) good: String,
    pub(crate) bad: String,
    pub(crate) broken: String,
    pub(crate) marked: String,
    pub(crate) unformatted: String,
}

pub(crate) struct Area {
    pub(crate) subjects: Vec<Subject>,
    beside: Vec<(&'static str, String)>,
}

fn subject(
    (language, engine, file): (&'static str, &'static str, &'static str),
    good: &str,
    bad: &str,
    broken: &str,
) -> Subject {
    let [good, bad, broken] = [good, bad, broken].map(|text| text.replace("RECIEVE", &secret()));
    Subject {
        language,
        engine,
        file,
        good,
        bad,
        broken,
        marked: String::new(),
        unformatted: String::new(),
    }
}

impl Area {
    pub(crate) fn of(command: Command) -> Self {
        let texts = |list: &[(&'static str, &str)]| {
            list.iter()
                .map(|(name, text)| (*name, (*text).to_owned()))
                .collect()
        };
        let (subjects, beside) = match command {
            Command::Deadcode => (deadcode(), texts(DEADCODE_BESIDE)),
            Command::I18n => (locales(), texts(LOCALES_BESIDE)),
            Command::Schema => (documents(), texts(DOCUMENTS_BESIDE)),
            Command::Audit => (pages("static audit of rasp"), texts(PAGES_BESIDE)),
            Command::Browser => (pages("Lighthouse"), texts(SERVED_BESIDE)),
            _ => (samples(command), texts(BESIDE)),
        };
        Self { subjects, beside }
    }

    pub(crate) fn project(&self, subjects: &[&Subject]) -> Project {
        let project = Project::new();
        let is_of = |name: &str, subject: &Subject| {
            top(name).is_some_and(|it| top(subject.file) == Some(it))
        };
        for (name, text) in &self.beside {
            let is_shared = !self.subjects.iter().any(|it| is_of(name, it));
            if is_shared || subjects.iter().any(|it| is_of(name, it)) {
                project.write(name, text);
            }
        }
        project
    }
}

fn top(name: &str) -> Option<&str> {
    name.split_once('/').map(|(folder, _)| folder)
}

fn samples(command: Command) -> Vec<Subject> {
    let engines = |it: &Sample| match command {
        Command::Lint => vec![it.lint],
        Command::Fmt | Command::FmtCheck => vec![it.fmt],
        Command::Spell => vec![Some("typos")],
        Command::Ci => vec![it.lint, it.fmt],
        _ => vec![Some("rules of rasp")],
    };
    let is_text = matches!(command, Command::Check | Command::Security | Command::Spell);
    SAMPLES
        .iter()
        .flat_map(|it| {
            engines(it)
                .into_iter()
                .flatten()
                .map(move |engine| (it, engine))
        })
        .map(|(it, engine)| Subject {
            language: it.language,
            engine,
            file: it.file,
            good: it.good(),
            bad: it.bad(),
            broken: if is_text {
                it.bad() + &it.broken()
            } else {
                it.broken()
            },
            marked: it.marked(),
            unformatted: it.unformatted(),
        })
        .collect()
}

const DEADCODE_BESIDE: &[(&str, &str)] = &[
    (
        "web/package.json",
        "{ \"name\": \"web\", \"type\": \"module\", \"main\": \"index.js\" }\n",
    ),
    ("web/index.js", "console.log(1);\n"),
    (
        "python/pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"1\"\n",
    ),
    ("python/main.py", "print(1)\n"),
    (
        "rust/Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\npart = \"1\"\n",
    ),
];

fn deadcode() -> Vec<Subject> {
    vec![
        subject(
            ("JavaScript", "knip", "web/extra.js"),
            "",
            "export const extra = 1;\n",
            "export const extra = ;\n",
        ),
        subject(
            ("TypeScript", "knip", "web/typed.ts"),
            "",
            "export const typed: number = 1;\n",
            "export const typed: = 1;\n",
        ),
        subject(
            ("Python", "vulture", "python/extra.py"),
            "",
            "def extra():\n    pass\n",
            "def extra(:\n",
        ),
        subject(
            ("Rust", "shear", "rust/src/main.rs"),
            "use part as _;\n\nfn main() {}\n",
            "fn main() {}\n",
            "fn main( {\n",
        ),
    ]
}

const LOCALES_BESIDE: &[(&str, &str)] = &[
    (
        "json/en.json",
        "{ \"title\": \"Title\", \"body\": \"Body\" }\n",
    ),
    ("yaml/en.yaml", "title: Title\nbody: Body\n"),
    (
        "arb/app_en.arb",
        "{ \"@@locale\": \"en\", \"title\": \"Title\", \"body\": \"Body\" }\n",
    ),
    (
        "po/en.po",
        "msgid \"Title\"\nmsgstr \"Title\"\n\nmsgid \"Body\"\nmsgstr \"Body\"\n",
    ),
    (
        "po/messages.pot",
        "msgid \"\"\nmsgstr \"\"\n\nmsgid \"Title\"\nmsgstr \"\"\n\nmsgid \"Body\"\nmsgstr \"\"\n",
    ),
];

fn locales() -> Vec<Subject> {
    vec![
        subject(
            ("JSON", "catalogs of rasp", "json/de.json"),
            "{ \"title\": \"Titel\", \"body\": \"Text\" }\n",
            "{ \"title\": \"Titel\" }\n",
            "{ \"title\": \n",
        ),
        subject(
            ("YAML", "catalogs of rasp", "yaml/de.yaml"),
            "title: Titel\nbody: Text\n",
            "title: Titel\n",
            "title: [\n",
        ),
        subject(
            ("ARB", "catalogs of rasp", "arb/app_de.arb"),
            "{ \"@@locale\": \"de\", \"title\": \"Titel\", \"body\": \"Text\" }\n",
            "{ \"@@locale\": \"de\", \"title\": \"Titel\" }\n",
            "{ \"title\": \n",
        ),
        subject(
            ("PO", "catalogs of rasp", "po/de.po"),
            "msgid \"Title\"\nmsgstr \"Titel\"\n\nmsgid \"Body\"\nmsgstr \"Text\"\n",
            "msgid \"Title\"\nmsgstr \"Titel\"\n\nmsgid \"Body\"\nmsgstr \"\"\n",
            "msgid \"Title\nmsgstr\n",
        ),
    ]
}

const DOCUMENTS_BESIDE: &[(&str, &str)] = &[
    (
        "rasp.toml",
        "[[schema.mappings]]\nfiles = [\"services/*\"]\nschema = \"schemas/service.json\"\n",
    ),
    (
        "schemas/service.json",
        "{\"type\":\"object\",\"properties\":{\"port\":{\"type\":\"integer\"}},\"required\":[\"port\"]}\n",
    ),
];

fn documents() -> Vec<Subject> {
    vec![
        subject(
            ("JSON", "schemas of rasp", "services/first.json"),
            "{\"port\": 1}\n",
            "{\"port\": \"a\"}\n",
            "{\"port\": }\n",
        ),
        subject(
            ("YAML", "schemas of rasp", "services/second.yaml"),
            "port: 1\n",
            "port: a\n",
            "port: [\n",
        ),
        subject(
            ("TOML", "schemas of rasp", "services/third.toml"),
            "port = 1\n",
            "port = \"a\"\n",
            "port = \n",
        ),
    ]
}

const PAGES_BESIDE: &[(&str, &str)] = &[("rasp.toml", "[audit.web]\ndir = \"dist\"\n")];
const SERVED_BESIDE: &[(&str, &str)] = &[
    (
        "rasp.toml",
        "[audit.web]\ndir = \"dist\"\nruns = 1\nchrome = \"chrome\"\nform-factors = [\"desktop\"]\n",
    ),
    ("chrome", ""),
];
const PAGE: &str = "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><meta name=\"description\" content=\"d\"><title>T</title></head><body><h1>T</h1></body></html>\n";

fn pages(engine: &'static str) -> Vec<Subject> {
    vec![subject(
        ("HTML", engine, "dist/index.html"),
        PAGE,
        &PAGE.replace("<h1>T</h1>", "<h1>T</h1><img src=\"/gone.png\">"),
        &PAGE.replace("<h1>T</h1>", "<h1>T</h1><img src=\"/gone.png"),
    )]
}
