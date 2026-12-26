use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;

fn all(forms: &[&str]) -> Vec<Regex> {
    forms
        .iter()
        .filter_map(|form| Regex::new(form).ok())
        .collect()
}

static WRITES: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    all(&[
        r#"\bopen\s*\(?\s*[^,;\n]+,\s*["']\+?>{1,2}[^"',]*["']\s*,\s*([^,;)\n]+)"#,
        r#"\bopen\s*\(?\s*[^,;\n]+,\s*["']\+?>{1,2}\s*([^"',\s]+)["']"#,
        r#"\bopen\(\s*([^,\n]+?)\s*,\s*(?:mode\s*=\s*)?["'](?:w|a|r\+|rb\+|x)"#,
        r"([\w.\x22']+|Path\([^()\n]*\))\.write_(?:text|bytes)\(",
        r"(?:File|IO)\.write\(?\s*([^,\n]+?)\s*,",
        r"\b(?:writeFile|writeFileSync|createWriteStream|outputFile|outputFileSync|file_put_contents|writeTextFile|writeTextFileSync)\(\s*([^,\n]+?)\s*[,)]",
    ])
});

static RUNS: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\b(?:exec|execSync|spawn|spawnSync|getExecOutput)\(").ok());

static MOVES_AWAY: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?m)^[\w.]*\bchdir\(\s*[\w.]*mkdtemp").ok());

static READS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    all(&[
        r#"\bopen\s*\(?\s*[^,;\n]+,\s*["']<[^"',]*["']\s*,\s*([^,;)\n]+)"#,
        r#"\bopen\s*\(?\s*[^,;\n]+,\s*["']<\s*([^"',\s]+)["']"#,
        r#"\bopen\(\s*([^,()\n]+?)\s*(?:\)|,\s*(?:mode\s*=\s*)?["']r[bt]?["']|,\s*encoding)"#,
        r"([\w.\x22']+|Path\([^()\n]*\))\.read_(?:text|bytes)\(",
        r"(?:File|IO)\.(?:read|readlines|foreach)\(?\s*([^,()\n]+)",
        r"\b(?:readFile|readFileSync|readJson|readJsonSync|file_get_contents|readTextFile|readTextFileSync)\(\s*([^,()\n]+?)\s*[,)]",
    ])
});

static IN_PLACE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"\$\^I\b|\bfileinput\.(?:input|FileInput)\([^)]*inplace|\A#![^\n]*\b(?:perl|ruby)[^\n]*\s-\w*i").ok()
});

static QUOTED: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r#"["']([^"'\n]+)["']"#).ok());

const LONGEST_VALUE: usize = 500;

static SETS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    all(&[
        r"(?m)(?:^|[\s$])([A-Za-z0-9_]+)\s*=",
        r"(?m)(?:^|[\s$])([A-Za-z0-9_]+)\s*:[^=\n]+=",
    ])
});

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Written {
    pub(super) files: Vec<String>,
    pub(super) edits_unnamed: bool,
}

fn targets(forms: &[Regex], text: &str) -> Vec<String> {
    let mut found: Vec<String> = forms
        .iter()
        .flat_map(|form| form.captures_iter(text))
        .filter_map(|found| Some(found.get(1)?.as_str().trim().to_owned()))
        .collect();
    found.sort_unstable();
    found.dedup();
    found
}

fn name_in(text: &str) -> Option<String> {
    const THE_PROJECT: &[&str] = &[
        "File",
        "Path",
        "Pathname",
        "URL",
        "__dirname",
        "__file__",
        "cwd",
        "dirname",
        "fileURLToPath",
        "import",
        "join",
        "meta",
        "new",
        "os",
        "parent",
        "path",
        "pathlib",
        "process",
        "resolve",
        "root",
        "rootDir",
        "url",
    ];
    let form = QUOTED.as_ref()?;
    let mut name = None;
    let mut around = String::new();
    let mut end = 0;
    for found in form.captures_iter(text) {
        let (all, inside) = (found.get(0)?, found.get(1)?.as_str());
        let before = text.get(end..all.start())?;
        if before.contains([';', '#']) || before.contains("//") {
            break;
        }
        around.push_str(before);
        end = all.end();
        if !matches!(inside, "." | ".." | "./" | "../" | "/") && name.replace(inside).is_some() {
            return None;
        }
    }
    let rest = text.get(end..)?;
    let rest = rest.split([';', '#']).next().unwrap_or_default();
    around.push_str(rest.split("//").next().unwrap_or_default());
    let mut words = around
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|word| !word.is_empty());
    if !words.all(|word| THE_PROJECT.contains(&word) || word.eq_ignore_ascii_case("root")) {
        return None;
    }
    let mut name = name?;
    while let Some(rest) = name.strip_prefix("./").or_else(|| name.strip_prefix("../")) {
        name = rest;
    }
    Some(name.to_owned())
}

fn values(text: &str) -> BTreeMap<&str, Vec<&str>> {
    let mut found: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for set in SETS.iter().flat_map(|form| form.captures_iter(text)) {
        let (Some(name), Some(all)) = (set.get(1), set.get(0)) else {
            continue;
        };
        let rest = text.get(all.end()..).unwrap_or_default();
        if !rest.starts_with(['=', '\n']) && !rest.is_empty() {
            found.entry(name.as_str()).or_default().push(rest);
        }
    }
    found
}

fn value_of(name: &str, values: &BTreeMap<&str, Vec<&str>>) -> Option<String> {
    let [rest] = values.get(name.trim_start_matches('$'))?.as_slice() else {
        return None;
    };
    let end = rest.floor_char_boundary(LONGEST_VALUE);
    let rest = rest.get(..end).unwrap_or_default();
    name_in(rest.split('\n').next().unwrap_or_default())
}

pub(super) fn runs_in_script(script: &str) -> Vec<String> {
    let (Some(calls), Some(quoted)) = (RUNS.as_ref(), QUOTED.as_ref()) else {
        return Vec::new();
    };
    calls
        .find_iter(script)
        .filter_map(|call| script.get(call.end()..)?.split(')').next())
        .map(|given| {
            let words = quoted.captures_iter(given).filter_map(|word| word.get(1));
            words
                .map(|word| word.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

pub(super) fn written_by(text: &str) -> Written {
    let moved = MOVES_AWAY.as_ref().and_then(|form| form.find(text));
    let moved = moved.filter(|_| text.matches("chdir(").count() == 1);
    let text = moved.map_or(text, |moved| text.get(..moved.start()).unwrap_or(text));
    let written = targets(&WRITES, text);
    let mut found = Written::default();
    if IN_PLACE.as_ref().is_none_or(|form| form.is_match(text)) {
        found.edits_unnamed = true;
    }
    if written.is_empty() {
        return found;
    }
    let read = targets(&READS, text);
    let values = values(text);
    for target in written {
        let named = if target.contains(['"', '\'']) {
            name_in(&target)
        } else {
            value_of(&target, &values)
        };
        match named {
            Some(file) if !file.is_empty() => found.files.push(file),
            _ => found.edits_unnamed |= read.contains(&target),
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{Written, written_by};

    #[test]
    fn a_function_that_moves_to_a_temporary_folder_hides_nothing() {
        let script = "def selftest():\n    os.chdir(tempfile.mkdtemp())\nopen(\"a.txt\", \"w\")\n";
        assert_eq!(written_by(script).files, ["a.txt"]);
        let script = "os.chdir(tempfile.mkdtemp())\nopen(\"a.txt\", \"w\")\n";
        assert_eq!(written_by(script).files, files(&[]).files);
    }

    fn files(names: &[&str]) -> Written {
        Written {
            files: names.iter().map(|&name| name.to_owned()).collect(),
            edits_unnamed: false,
        }
    }

    #[test]
    fn a_script_that_writes_what_it_read_edits_its_files() {
        for text in [
            "my $f = $ARGV[0] || '';\nopen(F, \"<\", $f) or die;\nopen(O, \">\", $f) or die;\n",
            "open(my $in, \"<$f\"); open(my $out, \">$f\");",
            "for path in sys.argv[1:]:\n    text = open(path).read()\n    open(path, 'w').write(text)\n",
            "text = path.read_text()\npath.write_text(text)\n",
            "const text = fs.readFileSync(file, 'utf8');\nfs.writeFileSync(file, text + 1);",
            "File.write(name, File.read(name).strip)",
            "for line in fileinput.input(files, inplace=True):\n  pass\n",
            "#!/usr/bin/perl -pi\ns/a/b/;\n",
            "file_put_contents($f, strtr(file_get_contents($f), $map));",
        ] {
            assert!(written_by(text).edits_unnamed, "{text}");
        }
        for text in [
            "print(open(path).read())\n",
            "text = open(source).read()\nopen(target, 'w').write(text)\n",
            "fs.readFileSync(file); fs.writeFileSync(out, 'x');",
            "#!/usr/bin/env python3 -u\nprint(1)\n",
            "#!/usr/bin/env -S python3 -Bi\nprint(1)\n",
            "const manifest = path.join(dir, 'package.json');\nfs.writeFileSync(manifest, '{}');",
            "fs.writeFileSync(dir + '/package.json', '{}')",
            "config = Path(name) / \"pyproject.toml\"\nconfig.write_text('')\n",
            "os.chdir(tempfile.mkdtemp())\nPath('pyproject.toml').write_text('')\n",
            "Path(name, \"README.md\").write_text(\"hi\")\n",
        ] {
            assert_eq!(written_by(text), Written::default(), "{text}");
        }
    }

    #[test]
    fn a_file_a_script_names_is_found() {
        for (text, wanted) in [
            (
                "const file = new URL(\"../package.json\", import.meta.url);\nfs.writeFileSync(file, content);",
                "package.json",
            ),
            ("fs.writeFileSync('dist/a.js', code)", "dist/a.js"),
            ("open(\"notes.txt\", \"w\")", "notes.txt"),
            (
                "const file = path.join(__dirname, '..', 'package.json'); // ours\nfs.writeFileSync(file, text);",
                "package.json",
            ),
            ("Path('docs/a.md').write_text(text)", "docs/a.md"),
            (
                "OUT = 'docs/b.md'\nwith open(OUT, 'w') as f:\n",
                "docs/b.md",
            ),
        ] {
            assert_eq!(written_by(text), files(&[wanted]), "{text}");
        }
    }
}
