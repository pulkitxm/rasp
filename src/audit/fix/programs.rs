use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;

use super::makers::written_by;
use super::written::Written;

const NEAR: usize = 500;

fn arguments(rest: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let (mut depth, mut from) = (0_usize, 0);
    let mut quote = None;
    for (at, c) in rest.char_indices().take(NEAR) {
        match (quote, c) {
            (Some(open), _) if c == open => quote = None,
            (None, '"' | '\'' | '`') => quote = Some(c),
            (None, '(' | '[' | '{') => depth += 1,
            (None, ')' | ']' | '}') if depth == 0 => {
                found.push(rest.get(from..at).unwrap_or_default());
                return found;
            }
            (None, ')' | ']' | '}') => depth -= 1,
            (None, ',') if depth == 0 => {
                found.push(rest.get(from..at).unwrap_or_default());
                from = at + 1;
            }
            _ => {}
        }
    }
    found
}

fn is_write_mode(argument: &str) -> bool {
    argument
        .trim()
        .trim_start_matches("mode")
        .trim_start_matches([' ', '='])
        .strip_prefix(['"', '\''])
        .and_then(|mode| mode.split(['"', '\'']).next())
        .is_some_and(|mode| {
            mode.starts_with(['w', 'x']) && mode.chars().all(|c| "wxabrt+".contains(c))
        })
}

fn targets(code: &str) -> Vec<&str> {
    const MOST: usize = 2000;
    static CALLS: OnceLock<Option<Regex>> = OnceLock::new();
    let calls = CALLS.get_or_init(|| {
        Regex::new(concat!(
            r"(?:\b(?P<first>writeFile(?:Sync)?|outputFile(?:Sync)?|createWriteStream|writeTextFile(?:Sync)?",
            r"|Bun\.write|file_put_contents|File\.write|fs::write|File::create|os\.WriteFile",
            r"|ioutil\.WriteFile|os\.Create|WriteAllText|Files\.write(?:String)?|FileWriter|PrintWriter|dest(?:ination)?",
            r"|write_html|to_html|save)",
            r"|\b(?P<second>copyFile(?:Sync)?|cp(?:Sync)?|copySync|(?:rename|move)(?:Sync)?|os\.replace|shutil\.(?:copy2?|copyfile|copytree|move)|writeLines|saveWidget)",
            r"|\b(?P<mode>f?open)",
            r"|(?P<own>\.write_(?:text|bytes)|\.dump))\s*\(",
        ))
        .ok()
    });
    let mut found = Vec::new();
    for call in calls
        .iter()
        .flat_map(|calls| calls.captures_iter(code))
        .take(MOST)
    {
        let Some(whole) = call.get(0) else {
            continue;
        };
        let given = arguments(code.get(whole.end()..).unwrap_or_default());
        let own = || {
            let from = whole.start().saturating_sub(NEAR);
            (from..=whole.start())
                .find_map(|from| code.get(from..whole.start()))
                .and_then(|before| before.rsplit('\n').next())
        };
        let target = if call.name("first").is_some() {
            given.first().copied()
        } else if call.name("second").is_some() {
            given.get(1).copied()
        } else if call.name("own").is_some()
            || given.first().is_some_and(|first| is_write_mode(first))
        {
            own().filter(|before| !before.ends_with("json") && !before.ends_with("yaml"))
        } else if let Some(at) = given.iter().position(|argument| {
            argument.trim().starts_with("'>") || argument.trim().starts_with("\">")
        }) {
            given.get(at + 1).or_else(|| given.get(at)).copied()
        } else {
            given
                .iter()
                .skip(1)
                .any(|argument| is_write_mode(argument))
                .then(|| given.first().copied())
                .flatten()
        };
        found.extend(target);
    }
    found
}

fn names_another_kind_of_file(text: &str) -> bool {
    static NAMED: OnceLock<Option<Regex>> = OnceLock::new();
    let kinds: Vec<&str> = NAMED
        .get_or_init(|| Regex::new(r#"\.([A-Za-z]\w{0,5})["'`]"#).ok())
        .iter()
        .flat_map(|named| named.captures_iter(text))
        .filter_map(|found| found.get(1))
        .map(|found| found.as_str())
        .collect();
    !kinds.is_empty()
        && !kinds
            .iter()
            .any(|kind| kind.eq_ignore_ascii_case("html") || kind.eq_ignore_ascii_case("htm"))
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|word| !word.is_empty())
}

fn value(text: &str) -> &str {
    let mut depth = 0_usize;
    let text = near(text);
    for (at, c) in text.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            '{' if depth > 0 && text.get(..at).is_some_and(|before| !before.ends_with('$')) => {
                return text.get(..at).unwrap_or_default();
            }
            '\n' | ';' if depth == 0 => return text.get(..at).unwrap_or_default(),
            _ => {}
        }
    }
    text
}

fn near(text: &str) -> &str {
    (0..=NEAR.min(text.len()))
        .rev()
        .find_map(|end| text.get(..end))
        .unwrap_or_default()
}

type Names<'a> = HashMap<&'a str, Vec<Written>>;

fn paths_in(text: &str, names: &Names<'_>) -> Vec<Written> {
    static QUOTED: OnceLock<Option<Regex>> = OnceLock::new();
    const KNOWN: [&str; 30] = [
        "BASE",
        "BASE_DIR",
        "HERE",
        "Path",
        "ROOT",
        "URL",
        "__dirname",
        "__dir__",
        "__file__",
        "await",
        "cwd",
        "dirname",
        "file",
        "filepath",
        "fileURLToPath",
        "fs",
        "here",
        "import",
        "join",
        "meta",
        "new",
        "os",
        "parent",
        "path",
        "process",
        "resolve",
        "root",
        "f",
        "url",
        "Paths",
    ];
    if (names.is_empty() && !text.contains(['"', '\'', '`'])) || names_another_kind_of_file(text) {
        return Vec::new();
    }
    let quoted = QUOTED.get_or_init(|| Regex::new(r#""[^"\n]*"|'[^'\n]*'|`[^`\n]*`"#).ok());
    let Some(quoted) = quoted else {
        return Vec::new();
    };
    let around = quoted.replace_all(text, " ");
    let loose = words(&around).any(|word| !KNOWN.contains(&word));
    let puts_together = ["join", "resolve", "Path"]
        .iter()
        .any(|way| text.contains(way));
    let mut raws: Vec<String> = Vec::new();
    let mut last = 0;
    for found in quoted.find_iter(text) {
        let own = found.as_str().trim_matches(['"', '\'', '`']);
        let between = text.get(last..found.start()).unwrap_or_default().trim();
        last = found.end();
        match raws.last_mut() {
            Some(raw) if between == "/" || (between == "," && puts_together) => {
                raw.push('/');
                raw.push_str(own);
            }
            Some(raw) if between == "+" => raw.push_str(own),
            _ => raws.push(own.to_owned()),
        }
    }
    let mut found: Vec<Written> = raws
        .iter()
        .filter_map(|raw| Written::read(raw, loose))
        .collect();
    if !names.is_empty() {
        for word in words(text) {
            found.extend(names.get(word).into_iter().flatten().cloned());
        }
    }
    found
}

#[derive(Debug, Default)]
pub(super) struct Shared {
    names: BTreeMap<String, BTreeMap<String, Vec<Written>>>,
}

impl Shared {
    pub(super) fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    pub(super) fn add(&mut self, path: &Path, names: BTreeMap<String, Vec<Written>>) {
        if let Some(stem) = path.file_stem()
            && !names.is_empty()
        {
            self.names
                .entry(stem.to_string_lossy().into_owned())
                .or_default()
                .extend(names);
        }
    }

    fn taken_by<'a>(&self, code: &'a str) -> Names<'a> {
        static TAKES: OnceLock<Option<Regex>> = OnceLock::new();
        TAKES
            .get_or_init(|| {
                Regex::new(concat!(
                    r"(?:\b(?:import|const|let|var)\s*\{([^{}]*)\}\s*",
                    r#"(?:from|=\s*(?:await\s+)?(?:import|require)\s*\()\s*["']([^"'\n]+)["']"#,
                    r"|\bfrom\s+([\w.]+)\s+import\s+([^\n]+))",
                ))
                .ok()
            })
            .iter()
            .flat_map(|takes| takes.captures_iter(code))
            .flat_map(|found| {
                let names = found.get(1).or_else(|| found.get(4));
                let stem = found.get(2).map_or_else(
                    || found.get(3)?.as_str().rsplit('.').next(),
                    |module| Path::new(module.as_str()).file_stem()?.to_str(),
                );
                let known = stem.and_then(|stem| self.names.get(stem));
                names
                    .map_or("", |names| names.as_str())
                    .split(',')
                    .filter_map(|name| {
                        let paths = known?.get(words(name).next()?)?;
                        Some((words(name).last()?, paths.clone()))
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }
}

pub(super) struct Program<'a> {
    code: &'a str,
}

impl<'a> Program<'a> {
    pub(super) const fn read(code: &'a str) -> Self {
        Self { code }
    }

    pub(super) fn takes_names(&self) -> bool {
        ["import", "require"]
            .iter()
            .any(|word| self.code.contains(word))
    }

    fn names(&self, taken: Names<'a>) -> Names<'a> {
        static SET: OnceLock<Option<Regex>> = OnceLock::new();
        static KEY: OnceLock<Option<Regex>> = OnceLock::new();
        static OPTION: OnceLock<Option<Regex>> = OnceLock::new();
        const MOST: usize = 20;
        let set = SET.get_or_init(|| {
            Regex::new(concat!(
                r"([A-Za-z_]\w*)(?:[ \t]*:[ \t]*[A-Za-z_&][\w.\[\]|<>&' ]*?)?",
                r"[ \t]*(?::=|=)[ \t]*([^=>\s])",
            ))
            .ok()
        });
        let key = KEY.get_or_init(|| {
            Regex::new(r#"([A-Za-z_]\w*)["']?[ \t]*:[ \t]*(["'`][^"'`\n]*["'`])"#).ok()
        });
        let option = OPTION.get_or_init(|| {
            Regex::new(concat!(
                r#"(?:add_argument|[oO]ption)\([^\n]*?["'][^"'\n]*?--?[\w-]*?(\w+)(?:[ =][^"'\n]*)?["']"#,
                r#"[^\n]*?(?:default\s*=\s*(?:Path\()?|,\s*)(["'][^"'\n]*["'])\s*[,)]"#,
            ))
            .ok()
        });
        let given: Vec<(&str, &str)> = [set, key, option]
            .into_iter()
            .flatten()
            .flat_map(|set| set.captures_iter(self.code))
            .filter_map(|found| {
                let from = self.code.get(found.get(2)?.start()..)?;
                Some((found.get(1)?.as_str(), value(from)))
            })
            .collect();
        let mut names = taken;
        for _ in 0..3 {
            for (name, value) in &given {
                let found = paths_in(value, &names);
                if found.is_empty() {
                    continue;
                }
                let known = names.entry(name).or_default();
                for path in found {
                    if known.len() < MOST && !known.contains(&path) {
                        known.push(path);
                    }
                }
            }
        }
        names
    }

    pub(super) fn exports(&self) -> BTreeMap<String, Vec<Written>> {
        if !["export", "OUT", "DIR", "DEST", "DOCS"]
            .iter()
            .any(|word| self.code.contains(word))
        {
            return BTreeMap::new();
        }
        self.names(Names::new())
            .into_iter()
            .filter(|(name, _)| name.len() >= 3)
            .filter(|(name, _)| {
                name.chars().all(|c| !c.is_lowercase())
                    || self.code.contains(&format!("export const {name}"))
            })
            .map(|(name, paths)| (name.to_owned(), paths))
            .collect()
    }

    fn passed(&self, targets: &[&str], names: &Names<'_>) -> Vec<Written> {
        static MADE: OnceLock<Option<Regex>> = OnceLock::new();
        let made = MADE.get_or_init(|| {
            Regex::new(concat!(
                r"(?:\b(?:def|function\*?|func|fn|sub)\s+([A-Za-z_]\w*)\s*\(([^)]*)\)",
                r"|([A-Za-z_]\w*)\s*[=:]\s*(?:async\s*)?(?:function\s*)?\(([^)]*)\)\s*(?:=>|\{))",
            ))
            .ok()
        });
        let wanted: BTreeSet<&str> = targets.iter().flat_map(|target| words(target)).collect();
        let mut found = Vec::new();
        for made in made
            .iter()
            .flat_map(|made| made.captures_iter(self.code))
            .take(500)
        {
            let name = made.get(1).or_else(|| made.get(3));
            let given = made.get(2).or_else(|| made.get(4));
            let (Some(name), Some(given)) = (name, given) else {
                continue;
            };
            let places: Vec<usize> = given
                .as_str()
                .split(',')
                .enumerate()
                .filter(|(_, given)| words(given).next().is_some_and(|it| wanted.contains(it)))
                .map(|(at, _)| at)
                .collect();
            if places.is_empty() {
                continue;
            }
            for (from, call) in self
                .code
                .match_indices(&format!("{}(", name.as_str()))
                .filter(|(from, _)| *from != name.start())
                .take(200)
            {
                let rest = self.code.get(from + call.len()..).unwrap_or_default();
                let given = arguments(rest);
                for at in &places {
                    found.extend(
                        given
                            .get(*at)
                            .into_iter()
                            .flat_map(|it| paths_in(it, names)),
                    );
                }
            }
        }
        found
    }

    fn run(&self) -> Vec<Written> {
        static CALLS: OnceLock<Option<Regex>> = OnceLock::new();
        CALLS
            .get_or_init(|| {
                Regex::new(concat!(
                    r"\b(?:exec\w*|spawn\w*|system|popen|Popen|run|check_call|check_output|call)\s*\(",
                    r#"|\bsh\s*\(?\s*["']|\$`"#,
                ))
                .ok()
            })
            .iter()
            .flat_map(|calls| calls.find_iter(self.code))
            .flat_map(|call| {
                let rest = self.code.get(call.end()..).unwrap_or_default();
                let given = if call.as_str().ends_with('(') {
                    arguments(rest).join(" ")
                } else {
                    near(rest)
                        .split(['"', '\'', '`', '\n'])
                        .next()
                        .unwrap_or_default()
                        .to_owned()
                };
                let command: String = given
                    .chars()
                    .map(|c| match c {
                        '"' | '\'' | '`' | ',' | '[' | ']' => ' ',
                        c => c,
                    })
                    .collect();
                written_by(&command, false)
            })
            .collect()
    }

    fn edits(&self, target: &str) -> bool {
        const CHANGES: [&str; 6] = [
            ".replace",
            ".sub(",
            "gsub",
            "preg_replace",
            "str_replace",
            "ReplaceAll",
        ];
        const READS: [&str; 8] = [
            "file_get_contents(",
            "read_to_string(",
            "readFile(",
            "readFileSync(",
            "readTextFile(",
            "readTextFileSync(",
            "File.read(",
            "open(",
        ];
        let target = target.rsplit(['=', '\n']).next().unwrap_or(target).trim();
        !target.is_empty()
            && CHANGES.iter().any(|way| self.code.contains(way))
            && (self.code.contains(&format!("{target}.read_text("))
                || READS.iter().any(|read| {
                    self.code
                        .match_indices(&format!("{read}{target}"))
                        .any(|(at, whole)| {
                            let rest = self.code.get(at + whole.len()..).unwrap_or_default();
                            let given = arguments(rest);
                            !(*read == "open(" && given.iter().any(|it| is_write_mode(it)))
                        })
                }))
    }

    fn saved(&self, taken: Names<'a>) -> Vec<Written> {
        let targets = targets(self.code);
        if targets.is_empty() {
            return Vec::new();
        }
        let names = self.names(taken);
        let once: BTreeSet<&str> = targets.iter().copied().collect();
        let mut found: Vec<Written> = once
            .into_iter()
            .flat_map(|target| {
                let paths = paths_in(target, &names);
                if paths.is_empty() || self.edits(target) {
                    Vec::new()
                } else {
                    paths
                }
            })
            .collect();
        found.extend(self.passed(&targets, &names));
        found
    }

    pub(super) fn written(&self) -> Vec<Written> {
        let mut found = self.saved(Names::new());
        found.extend(self.run());
        found
    }

    pub(super) fn written_with(&self, shared: &Shared) -> Vec<Written> {
        let taken = shared.taken_by(self.code);
        if taken.is_empty() {
            return Vec::new();
        }
        self.saved(taken)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Program, Shared};
    use crate::audit::fix::written::reaches;

    fn saves_page(code: &str, folder: &str) -> bool {
        reaches(&Program::read(code).written(), folder)
    }

    #[test]
    fn a_long_line_is_read_quickly() {
        let code = format!("p = 'docs'\n{}", "a.write_text(b);".repeat(20_000));
        assert!(!saves_page(&code, "docs"));
    }

    #[test]
    fn a_folder_that_another_file_names() {
        let names = Program::read("export const OUT = 'docs'\n").exports();
        assert_eq!(names.keys().collect::<Vec<_>>(), ["OUT"]);
        let mut shared = Shared::default();
        shared.add(Path::new("tools/paths.mjs"), names);
        for (code, writes) in [
            (
                "import { OUT } from './paths.mjs'\nwriteFileSync(`${OUT}/index.html`, html)",
                true,
            ),
            (
                "const { A, OUT: DIR } = require('./paths')\nwriteFileSync(DIR + '/index.html', html)",
                true,
            ),
            (
                "from tools.paths import OUT\nopen(OUT + '/index.html', 'w')",
                true,
            ),
            (
                "import { OUT } from './paths.mjs'\nreadFileSync(`${OUT}/index.html`)",
                false,
            ),
            (
                "import { a } from './paths.mjs'\nconst OUT = 'dist'\nwriteFileSync(`${OUT}/index.html`, html)",
                false,
            ),
            (
                "import { OUT } from './other.mjs'\nwriteFileSync(`${OUT}/index.html`, html)",
                false,
            ),
        ] {
            let written = Program::read(code).written_with(&shared);
            assert_eq!(reaches(&written, "docs"), writes, "{code}");
        }
    }

    #[test]
    fn programs_that_write_a_page_of_the_folder() {
        for code in [
            "fs.writeFileSync('docs/index.html', html)",
            "fs.writeFileSync(new URL('../docs/index.html', import.meta.url), html)",
            "const out = path.resolve(__dirname, '../docs');\nfs.writeFileSync(path.join(out, name), html)",
            "const out = '../docs'\nconst file = path.join(out, 'index.html')\nawait writeFile(\n  file,\n  html,\n)",
            "with open('../docs/index.html', 'w') as f:\n  f.write(x)",
            "open(ROOT + '/docs/index.html', mode=\"w\").write(x)",
            "Path('docs/index.html').write_text(x)",
            "(ROOT / 'docs').joinpath('index.html').open('w').write(x)",
            "os.WriteFile(\"docs/index.html\", b, 0o644)",
            "File.open('docs/index.html', 'w') { |f| f.puts x }",
            "shutil.copytree('build', 'docs')",
            "std::fs::write(\"docs/index.html\", html)?",
            "def save(path, text):\n  with open(path, 'w') as f: f.write(text)\nsave('docs/index.html', x)",
            "const save = async (html, file) => {\n  await writeFile(file, html)\n}\nsave(page, 'docs/index.html')",
            "const config = {\n  input: 'src',\n  output: 'docs',\n}\nwriteFileSync(`${config.output}/index.html`, html)",
            "execSync('pandoc in.md -o docs/index.html')",
            "subprocess.run(['pandoc', 'in.md', '-o', 'docs/index.html'])",
            "parser.add_argument('--output', default='docs')\nout = Path(args.output)\n(out / 'index.html').write_text(x)",
            "fig.write_html('docs/index.html')",
            "fs.renameSync('build', 'docs')",
            "await cp('build', 'docs', { recursive: true })",
            "Files.writeString(Path.of(\"docs/index.html\"), html);",
            "writeFileSync(path.join(__dirname, 'docs', 'index.html'), html)",
            "OUT: Path = ROOT / \"docs\"\n(OUT / \"index.html\").write_text(x)",
            "const OUT: string = 'docs'\nwriteFileSync(`${OUT}/index.html`, html)",
            "const OUT = path.resolve(\n  __dirname,\n  'docs',\n)\nwriteFileSync(`${OUT}/index.html`, html)",
            "@click.option(\"--out\", default=\"docs\")\ndef main(out):\n  Path(out, 'index.html').write_text(x)",
            "program.option('-o, --out <dir>', 'where', 'docs')\nwriteFileSync(program.opts().out + '/index.html', html)",
            "gulp.src('src/*.html').pipe(gulp.dest('docs'))",
            "open(my $f, '>', 'docs/index.html')",
            "writeLines(html, \"docs/index.html\")",
            "file 'x' do\n  sh \"pandoc a.md -o docs/index.html\"\nend",
        ] {
            assert!(saves_page(code, "docs"), "{code}");
        }
    }

    #[test]
    fn programs_that_read_the_folder_or_write_something_else() {
        for code in [
            "const html = fs.readFileSync('docs/index.html')\nfs.writeFileSync('links.txt', links(html))",
            "with open('docs/index.html') as f: f.read()",
            "fs.writeFileSync('docs/sitemap.xml', map)",
            "root = 'docs'\nopen('server.log', 'a')",
            "const out = 'docs'\nfs.writeFileSync(path.join(out, 'search.json'), index)",
            "await page.goto('docs/index.html')\nawait writeFile('shot.png', image)",
            "copyFileSync('docs/index.html', 'dist/index.html')",
            "def load(path): return open(path).read()\nload('docs/index.html')\nopen('a.txt', 'w')",
            "execSync('html-validate docs')",
            "OUT = 'docs'\nwith open(OUT + '/data/a.json', 'w') as f: json.dump(d, f)",
            "writeFileSync(path.join('docs', 'api', 'index.html'), html)",
            "const f = 'docs/index.html'\nwriteFileSync(f, readFileSync(f, 'utf8').replace(/v\\d+/, v))",
            "p = Path('docs/index.html')\np.write_text(p.read_text().replace('a', 'b'))",
            "DOCS: Path = Path('docs')\nout = Path(tmp)\nout.write_text(x)",
            "window.open('docs/index.html', 'width=400')",
            "out = 'docs'\nserve(out)",
            "const paths = {\n  site: 'docs',\n  shots: 'shots',\n}\nwriteFileSync(`shots/a.png`, x)",
        ] {
            assert!(!saves_page(code, "docs"), "{code}");
        }
    }
}
