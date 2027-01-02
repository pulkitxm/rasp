use std::path::Path;
use std::process::Command;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

const STRICT: &str = "root = true\npreset = \"strict\"\n";
const PLAIN: &str = "root = true\n";

fn project(config: &str, files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (path, text) in std::iter::once(&("rasp.toml", config)).chain(files) {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn said(root: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("check")
        .args(if args.contains(&"--format") {
            &[][..]
        } else {
            &["--format", "compact"]
        })
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr)
}

fn places(said: &str, rule: &str) -> Vec<String> {
    let mark = format!("[{rule}]");
    said.lines()
        .filter(|line| line.contains(&mark))
        .map(|line| {
            let mut parts = line.split(':');
            format!("{}:{}", parts.next().unwrap(), parts.next().unwrap())
        })
        .collect()
}

fn found_both_ways(rule: &str, files: &[(&str, &str)], expected: &[&str]) {
    let strict = project(STRICT, files);
    let printed = said(strict.path(), &[]);
    assert_eq!(places(&printed, rule), expected, "strict: {printed}");
    let named = project(PLAIN, files);
    let printed = said(named.path(), &["--rule", rule]);
    assert_eq!(places(&printed, rule), expected, "named: {printed}");
}

#[test]
fn comments_of_settings_are_found() {
    let env = "# fill this in\nKEY=\"a # b\" # note\nOTHER=c#d\n";
    found_both_ways(
        "no-comments",
        &[
            (".dev.vars.example", env),
            (".env.example", env),
            (".gitignore", "# output\ndist\nlib/#a\n"),
        ],
        &[
            ".dev.vars.example:1",
            ".dev.vars.example:2",
            ".env.example:1",
            ".env.example:2",
            ".gitignore:1",
        ],
    );
}

const WORKFLOW: &str = "name: a
on: push
jobs:
  a:
    runs-on: ubuntu-latest
    steps:
      - run: |
          # one
          echo \"# b\" # two
      - uses: actions/github-script@v7
        with:
          script: |
            // three
            fetch('https://a.b//c')
      - run: echo # four
";

#[test]
fn comments_in_the_steps_of_a_workflow_are_found() {
    found_both_ways(
        "no-comments",
        &[
            (".github/workflows/a.yml", WORKFLOW),
            ("other.yml", WORKFLOW),
        ],
        &[
            ".github/workflows/a.yml:8",
            ".github/workflows/a.yml:9",
            ".github/workflows/a.yml:13",
            ".github/workflows/a.yml:15",
            "other.yml:15",
        ],
    );
}

#[test]
fn a_step_is_read_in_the_shell_that_its_job_or_workflow_sets() {
    let job = |shell: &str| {
        format!(
            "on: push\njobs:\n  a:\n    defaults:\n      run:\n        shell: {shell}\n    steps:\n      - run: |\n          $a = \"C:\\\"\n          echo \"#1\" # two\n"
        )
    };
    found_both_ways(
        "no-comments",
        &[
            (".github/workflows/a.yml", &job("pwsh")),
            (".github/workflows/b.yml", &job("cmd")),
            (".github/workflows/c.yml", &job("'pwsh' # why")),
        ],
        &[
            ".github/workflows/a.yml:10",
            ".github/workflows/c.yml:6",
            ".github/workflows/c.yml:10",
        ],
    );
}

#[test]
fn a_drawing_and_a_page_of_jsx_hold_only_real_comments() {
    let jsx = "export const a = () => (\n  <p>\n    // text\n    https://a.b // text\n    /* text */\n    <b>a</b> // text\n    {/* real */}\n  </p>\n);\n// real\n";
    found_both_ways(
        "no-comments",
        &[
            ("a.svg", "<svg>\n  <!-- by hand -->\n</svg>\n"),
            ("b.jsx", jsx),
            ("c.tsx", jsx),
        ],
        &["a.svg:2", "b.jsx:7", "b.jsx:10", "c.tsx:7", "c.tsx:10"],
    );
}

#[test]
fn the_breakpoint_of_drizzle_is_no_comment_of_a_person() {
    let text = "SELECT 1;--> statement-breakpoint\nSELECT 2;\n--> statement-breakpoint\nSELECT 3; -- note\n";
    found_both_ways("no-comments", &[("a.sql", text)], &["a.sql:4"]);
    let dir = project(STRICT, &[("a.sql", text)]);
    for command in ["check", "lint"] {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args([command, "--fix"])
            .current_dir(dir.path())
            .output()
            .unwrap();
        drop(output);
        let left = std::fs::read_to_string(dir.path().join("a.sql")).unwrap();
        assert_eq!(left, text, "{command}");
    }
}

#[test]
fn an_em_dash_is_found_in_lockfiles_and_data() {
    let text = "{ \"a\": \"b \u{2014} c\" }\n";
    let files = [
        ("a.dat", text),
        ("package-lock.json", text),
        ("pnpm-lock.yaml", text),
        ("yarn.lock", text),
    ];
    let expected = [
        "a.dat:1",
        "package-lock.json:1",
        "pnpm-lock.yaml:1",
        "yarn.lock:1",
    ];
    found_both_ways("no-em-dash", &files, &expected);
    let dir = project(STRICT, &files);
    drop(said(dir.path(), &["--fix"]));
    for (name, text) in files {
        let left = std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(left, text, "{name}");
    }
    let config = format!("{STRICT}[files]\nexclude = [\"*.dat\", \"*lock*\"]\n");
    let printed = said(project(&config, &files).path(), &[]);
    assert!(!printed.contains("no-em-dash"), "{printed}");
    let printed = said(project(PLAIN, &files).path(), &[]);
    assert!(!printed.contains("no-em-dash"), "{printed}");
}

#[test]
fn data_that_is_no_text_is_still_left_alone() {
    let dir = project(STRICT, &[]);
    std::fs::write(dir.path().join("a.dat"), b"a \xe2\x80\x94 b\0\x01\x02").unwrap();
    let printed = said(dir.path(), &[]);
    assert!(!printed.contains("a.dat"), "{printed}");
}

#[cfg(unix)]
#[test]
fn an_em_dash_is_found_behind_a_link() {
    use std::os::unix::fs::symlink;
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("a.md");
    let text = "one \u{2014} two\n";
    std::fs::write(&target, text).unwrap();
    for (config, args, is_found) in [
        (STRICT, &[][..], true),
        (STRICT, &["--fix"], true),
        (PLAIN, &["--rule", "no-em-dash"], true),
        (PLAIN, &[], false),
        (
            "root = true\npreset = \"strict\"\n[files]\nexclude = [\"b.md\"]\n",
            &[],
            false,
        ),
    ] {
        let dir = project(config, &[("c.md", "plain\n")]);
        symlink(&target, dir.path().join("b.md")).unwrap();
        symlink("c.md", dir.path().join("d.md")).unwrap();
        symlink("gone.md", dir.path().join("e.md")).unwrap();
        for _ in 0..2 {
            let printed = said(dir.path(), args);
            let expected: &[&str] = if is_found { &["b.md:1"] } else { &[] };
            assert_eq!(places(&printed, "no-em-dash"), expected, "{printed}");
        }
        assert_eq!(std::fs::read_to_string(&target).unwrap(), text);
    }
    let files = [("c.md", text), ("out/f.md", text)];
    let config = format!("{STRICT}[files]\nexclude = [\"out/**\"]\n");
    let dir = project(&config, &files);
    symlink("c.md", dir.path().join("b.md")).unwrap();
    symlink("out/f.md", dir.path().join("d.md")).unwrap();
    let printed = said(dir.path(), &[]);
    assert_eq!(places(&printed, "no-em-dash"), ["c.md:1"], "{printed}");
}

fn letters(seed: u64, length: usize) -> String {
    const ALL: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
    let mut state = seed;
    (0..length)
        .map(|_| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            char::from(ALL[usize::try_from(state >> 33).unwrap() % ALL.len()])
        })
        .collect()
}

fn web_token(claims: &str) -> String {
    let [header, claims] =
        ["{\"alg\":\"HS256\",\"typ\":\"JWT\"}", claims].map(|part| URL_SAFE_NO_PAD.encode(part));
    format!("{header}.{claims}.{}", letters(9, 43))
}

#[test]
fn every_kind_of_secret_is_found_and_hidden() {
    let body: Vec<String> = (1..=12).map(|line| letters(line, 64)).collect();
    let edge = |word: &str| format!("-----{word} PRIVATE {}-----", "KEY");
    let key = format!(
        "{}\nMIIEvQIBADANBgkq{}\n{}\n",
        edge("BEGIN"),
        body.join("\n"),
        edge("END")
    );
    let made = letters(3, 32);
    let word = format!("{}$9#{}", letters(7, 9), letters(8, 9));
    let token = web_token("{\"sub\":\"a-person\",\"role\":\"admin\"}");
    let cloud = letters(5, 40);
    let files = [
        ("a.pem", key),
        (
            ".env",
            format!("PORT=3000\nSESSION_SECRET={made}\nDB_PASSWORD='{word}'\n"),
        ),
        ("b.ts", format!("export const a = \"{token}\";\n")),
        (".dev.vars", format!("CLOUDFLARE_API_TOKEN={cloud}\n")),
        ("c.yml", format!("cloudflare_api_token: {cloud}\n")),
    ];
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (*name, text.as_str()))
        .collect();
    let expected = [
        ".dev.vars:1",
        ".env:2",
        ".env:3",
        "a.pem:1",
        "b.ts:1",
        "c.yml:1",
    ];
    found_both_ways("secrets", &files, &expected);
    for config in [STRICT, PLAIN] {
        let dir = project(config, &files);
        for format in ["pretty", "json", "github"] {
            let printed = said(dir.path(), &["--format", format]);
            for secret in [&made, &word, &token, &cloud, &body[3]] {
                assert!(!printed.contains(secret.as_str()), "{format}: {printed}");
            }
        }
    }
}

#[test]
fn a_key_that_every_local_supabase_has_is_no_secret() {
    let local = "{\"iss\":\"supabase-demo\",\"role\":\"service_role\",\"exp\":1983812996}";
    let hosted = "{\n  \"role\": \"service_role\",\n  \"iss\": \"supabase-demo\"\n}";
    let project = "{\"iss\":\"supabase\",\"ref\":\"abcdefg\",\"role\":\"service_role\"}";
    let own = "{\"iss\":\"supabase\",\"ref\":\"abcdefg\",\"role\":\"anon\"}";
    let files = |claims: &[&str]| {
        let tokens: Vec<String> = claims.iter().map(|claims| web_token(claims)).collect();
        let env = tokens.iter().map(|t| format!("SUPABASE_API_KEY={t}\n"));
        let code = tokens
            .iter()
            .map(|t| format!("export const a = \"{t}\";\n"));
        [
            (".env.example", env.collect::<Vec<_>>().concat()),
            ("a.ts", code.collect::<Vec<_>>().concat()),
        ]
    };
    let public = files(&[local, hosted, own]);
    let public = public.each_ref().map(|(name, text)| (*name, text.as_str()));
    found_both_ways("secrets", &public, &[]);
    let private = files(&[project]);
    let private = private
        .each_ref()
        .map(|(name, text)| (*name, text.as_str()));
    found_both_ways("secrets", &private, &[".env.example:1", "a.ts:1"]);
}

#[test]
fn a_public_or_made_up_value_is_no_secret() {
    let public = web_token("{\"iss\":\"supabase\",\"role\":\"anon\"}");
    let demo = web_token("{\"sub\":\"1234567890\",\"name\":\"John Doe\"}");
    let made = letters(3, 32);
    let env = format!(
        "API_TOKEN=\nAPI_SECRET=your-secret-goes-here-1\nNEXT_PUBLIC_API_KEY={made}\nBUILD={made}\nAPI_TOKEN_URL=https://a.b/{made}\n"
    );
    let code = format!("export const a = [\"{public}\", \"{demo}\"];\n");
    found_both_ways("secrets", &[(".env", &env), ("a.ts", &code)], &[]);
}
