use std::path::Path;
use std::process::Command;

fn check(dir: &Path, format: &str) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["check", "--rule", "secrets", "--format", format])
        .current_dir(dir)
        .env("RASP_NO_CACHE", "1")
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap()
}

fn header(kind: &str) -> String {
    format!("-----BEGIN {kind}PRIVATE KEY-----")
}

fn body_start(chars: usize) -> String {
    body().chars().take(chars).collect()
}

fn body() -> String {
    (0..8)
        .map(|line| {
            (0..64_u8)
                .map(|at| char::from(b'A' + (at % 26 * 7 + line * 3) % 26))
                .chain(['|'])
                .collect::<String>()
        })
        .collect()
}

#[test]
fn a_report_never_shows_the_body_of_a_private_key() {
    let dir = tempfile::tempdir().unwrap();
    let key = format!(
        "{}\\n{}-----END PRIVATE KEY-----\\n",
        header(""),
        body().replace('|', "\\n")
    );
    let account = format!("{{\n  \"private_key\": \"{key}\", \"id\": \"left alone\"\n}}\n");
    std::fs::write(dir.path().join("account.json"), account).unwrap();
    let start = body_start(12);
    for format in [
        "pretty", "compact", "json", "sarif", "github", "junit", "gitlab",
    ] {
        let report = check(dir.path(), format);
        assert!(
            report.contains("possible private key committed"),
            "{format}: {report}"
        );
        assert!(!report.contains(&start), "{format}: {report}");
    }
}

#[test]
fn every_way_to_write_a_key_is_found() {
    let dir = tempfile::tempdir().unwrap();
    let lines = body().replace('|', "\n");
    let files = [
        ("a.pem", format!("{}\n{lines}-----END\n", header(""))),
        (
            "b.pem",
            format!(
                "{}\nProc-Type: 4,ENCRYPTED\nDEK-Info: AES-128-CBC,0123456789ABCDEF0123456789ABCDEF\n\n{lines}",
                header("RSA ")
            ),
        ),
        (
            "c.py",
            format!(
                "KEY = (\n    \"{}\\n\"\n    \"{}\\n\"\n)\n",
                header("EC "),
                body_start(64)
            ),
        ),
        (
            "d.asc",
            format!(
                "-----BEGIN PGP PRIVATE KEY BLOCK-----\nVersion: GnuPG v2\nComment: mine\n\n{lines}"
            ),
        ),
        (
            "e.yaml",
            format!("key: |\n  {}\n  {}\n", header(""), body_start(64)),
        ),
    ];
    for (file, text) in &files {
        std::fs::write(dir.path().join(file), text).unwrap();
    }
    let report = check(dir.path(), "compact");
    for (file, _) in &files {
        assert!(report.contains(&format!("{file}:")), "{file}: {report}");
    }
}

#[test]
fn a_header_without_a_key_is_no_secret() {
    let dir = tempfile::tempdir().unwrap();
    let files = [
        (
            "form.tsx",
            format!("x = <input placeholder=\"{}\" />;\n", header("")),
        ),
        (
            "doc.md",
            format!("Look for `{}` in the file.\n", header("RSA ")),
        ),
        (
            "api.md",
            format!("\"private_key\": \"{}\\n...\",\n", header("")),
        ),
        (
            "test.py",
            format!(
                "KEY = \"{}\\nabc\\n-----END PRIVATE KEY-----\"\nHASH = \"{}\"\n",
                header(""),
                body_start(64)
            ),
        ),
    ];
    for (file, text) in &files {
        std::fs::write(dir.path().join(file), text).unwrap();
    }
    let report = check(dir.path(), "compact");
    assert!(!report.contains("private key"), "{report}");
}

fn short_key() -> String {
    ('A'..='Z')
        .cycle()
        .step_by(7)
        .zip(('0'..='9').cycle().step_by(3))
        .zip(('a'..='z').cycle().step_by(5))
        .zip(('a'..='z').cycle().step_by(11))
        .take(16)
        .flat_map(|(((upper, digit), lower), other)| [upper, digit, lower, other])
        .collect()
}

fn pieces(key: &str, width: usize) -> Vec<&str> {
    key.as_bytes()
        .chunks(width)
        .map(|piece| std::str::from_utf8(piece).unwrap())
        .collect()
}

fn wrapped(kind: &str, width: usize, end: &str) -> String {
    format!(
        "{}{end}Proc-Type: 4,ENCRYPTED{end}DEK-Info: AES-256-CBC,0A1B2C3D{end}{end}{}{end}-----END {kind}PRIVATE KEY-----",
        header(kind),
        pieces(&short_key(), width).join(end)
    )
}

#[test]
fn a_key_in_pieces_is_found_and_hidden() {
    let dir = tempfile::tempdir().unwrap();
    let key = short_key();
    let (left, right) = key.split_at(32);
    let start = header("");
    let close = "-----END PRIVATE KEY-----";
    let slashed = pieces(&key, 21).join("\\/");
    let files = [
        (
            "two.js",
            format!("const key =\n  '{start}\\r\\n{left}' +\n  '{right}\\r\\n{close}';\n"),
        ),
        (
            "one_line.py",
            format!(
                "key = \"{start}\\n\" \"{}\"\n  \"\\n{close}\"\n",
                pieces(&key, 14).join("\" \"")
            ),
        ),
        (
            "three.c",
            format!(
                "char *key = \"{start}\\n\"\r\n  \"{}\\n\"\r\n  \"{close}\";\r\n",
                pieces(&key, 22).join("\"\r\n  \"")
            ),
        ),
        (
            "dots.php",
            format!("<?php\n$key = '{start}' . \"\\n\" .\n  '{left}'.'{right}'.'{close}';\n"),
        ),
        (
            "basic.vb",
            format!(
                "Dim key = \"{start}\" & _\r\n  \"{left}\" & _\r\n  \"{right}\" & _\r\n  \"{close}\"\r\n"
            ),
        ),
        (
            "added.py",
            format!(
                "pem = \"{start}\\n\"\npem += \"{left}\"\npem += \"{right}\"\npem += \"{close}\"\n"
            ),
        ),
        (
            "Built.java",
            format!(
                "b.append(\"{start}\").append(\"{left}\").append(\"{right}\").append(\"{close}\");\n"
            ),
        ),
        (
            "page.html",
            format!("<p>{start}<br>{left}<br>{right}<br>{close}</p>\n"),
        ),
        ("one.pem", wrapped("DSA ", 1, "\n")),
        ("three.pem", wrapped("RSA ", 3, "\r\n")),
        ("sixteen.pem", wrapped("", 16, "\n")),
        ("marked.pem", format!("\u{feff}{}", wrapped("", 30, "\r\n"))),
        (
            "escaped.json",
            format!("{{ \"key\": \"{start}\\n{slashed}\\n{close}\" }}\n"),
        ),
        (
            "query.txt",
            format!(
                "key={start}%0A{}%0A{close}\n",
                slashed.replace("\\/", "%2F")
            ),
        ),
        (
            "eight.php",
            format!(
                "<?php\n$key = '{start}' .\n  '{}' .\n  '{close}';\n",
                pieces(&key, 8).join("' .\n  '")
            ),
        ),
        (
            "Thirteen.java",
            format!(
                "String key = \"{start}\" + System.lineSeparator() +\n    \"{}\" + System.lineSeparator() +\n    \"{close}\";\n",
                pieces(&key, 13).join("\" + System.lineSeparator() +\n    \"")
            ),
        ),
        (
            "seventeen.sh",
            format!(
                "echo '{start}' >k\necho '{}' >>k\necho '{close}' >>k\n",
                pieces(&key, 17).join("' >>k\necho '")
            ),
        ),
        (
            "cut.log",
            format!("{start}\n{}\n", pieces(&key, 38).join("\n")),
        ),
        ("fields.txt", wrapped("EC ", 12, " ")),
        ("nine.rb", wrapped("EC ", 9, "\" <<\n  \"")),
        (
            "legacy_query.txt",
            wrapped("EC ", 14, "%0A")
                .replace(": ", "%3A%20")
                .replace(',', "%2C"),
        ),
    ];
    for (file, text) in &files {
        std::fs::write(dir.path().join(file), text).unwrap();
    }
    for format in [
        "pretty", "compact", "json", "sarif", "github", "junit", "gitlab",
    ] {
        let report = check(dir.path(), format);
        for (file, _) in &files {
            assert!(report.contains(file), "{format} {file}: {report}");
        }
        assert!(!report.contains(pieces(&key, 14)[0]), "{format}: {report}");
    }
}

#[test]
fn a_short_key_with_the_fixed_start_of_its_format_is_found() {
    let dir = tempfile::tempdir().unwrap();
    let start = "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gt";
    let kind = "OPENSSH ";
    let files = [
        ("lines.pem", pieces(start, 20).join("\n")),
        (
            "marked.pem",
            format!("\u{feff}{}", pieces(start, 20).join("\r\n")),
        ),
        ("joined.js", pieces(start, 20).join("' +\n  '")),
    ];
    for (file, body) in &files {
        let text = format!(
            "'{}\\n{body}\\n-----END {kind}PRIVATE KEY-----'",
            header(kind)
        );
        std::fs::write(dir.path().join(file), text).unwrap();
    }
    let report = check(dir.path(), "compact");
    for (file, _) in &files {
        assert!(report.contains(&format!("{file}:")), "{file}: {report}");
    }
}

#[test]
fn code_after_a_header_is_no_key() {
    let dir = tempfile::tempdir().unwrap();
    let files = [
        (
            "form.vue",
            format!(
                "x = `{}\nYour private key here\n-----END PRIVATE KEY-----`\n",
                header("")
            ),
        ),
        (
            "template.ts",
            format!(
                "x = `{}\\n${{encodeBase64(exported)}}\\n-----END PRIVATE KEY-----`\n",
                header("")
            ),
        ),
        (
            "encrypted.pod",
            format!(
                " {}\n Proc-Type: 4,ENCRYPTED\n DEK-Info: AES-256-CBC,0A1B2C3D\n\n ...base64 encoded data...\n -----END RSA PRIVATE KEY-----\n",
                header("RSA ")
            ),
        ),
        (
            "cert_test.go",
            format!(
                "key := \"{}\\n\" + base64.StdEncoding.EncodeToString([]byte(\"private-key-1\")) + \"\\n-----END PRIVATE KEY-----\\n\"\n",
                header("")
            ),
        ),
        (
            "steps.md",
            format!(
                "{0}\nYOUR PRIVATE KEY GOES HERE LINE 1\nYOUR PRIVATE KEY GOES HERE LINE 2\nYOUR PRIVATE KEY LINE 3\n-----END PRIVATE KEY-----\n\n{0}\nPaste the base64 text of your PKCS8 private key here with 64 characters on every line\n-----END PRIVATE KEY-----\n",
                header("")
            ),
        ),
        (
            "zeros.txt",
            format!(
                "{}\n{}-----END PRIVATE KEY-----\n",
                header(""),
                "0000000000\n".repeat(7)
            ),
        ),
        (
            "Pem.java",
            format!(
                "out.write(\"{}\\n\"\n    + Base64.getMimeEncoder(64, new byte[]{{'\\n'}}).encodeToString(pkcs1.toByteArray())\n    + \"\\n-----END PRIVATE KEY-----\");\n",
                header("")
            ),
        ),
        (
            "help.md",
            format!(
                "{}\nPaste the whole text of your own private key here, with every line of it, and save the 1 file\n-----END PRIVATE KEY-----\n",
                header("")
            ),
        ),
        (
            "storage.test.ts",
            format!(
                "    env.CDN_PRIVATE_KEY = \"{}\";\n\n    const storage = new RemoteFileStorage();\n    const address = await storage.getSignedAddress(\"uploads/test.png\");\n    expect(mockRemoteFileStorage).not.toHaveBeenCalledWith(address);\n",
                header("RSA ")
            ),
        ),
        (
            "cert.rs",
            format!(
                "assert!(generated.private_key_pem.starts_with(\"{}\"));\nassert!(generated.public_key_pem.starts_with(\"-----BEGIN PUBLIC KEY-----\"));\n",
                header("")
            ),
        ),
        (
            "empty.go",
            format!("KeyFile: \"{}\\n-----END PRIVATE KEY-----\",\n", header("")),
        ),
        ("last.txt", header("")),
        (
            "Keys.java",
            format!(
                "String start = \"{}\";\nPKCS8EncodedKeySpec one = new PKCS8EncodedKeySpec(der);\nX509EncodedKeySpec two = new X509EncodedKeySpec(der);\nString end = \"-----END PRIVATE KEY-----\";\n",
                header("")
            ),
        ),
        (
            "sniff.test.js",
            format!(
                "assert.equal(sniff('{}'), 'pem');\nassert.equal(sniff('{}.{}.{}'), 'token');\nassert.equal(sniff('-----END PRIVATE KEY-----'), 'pem');\n",
                header(""),
                "eyJhbGciOiJIUzI1NiJ9",
                "eyJzdWIiOiIxIn0",
                pieces(&short_key(), 38).join("-")
            ),
        ),
        (
            "names.go",
            format!(
                "strings.HasPrefix(pem, \"{}\")\nkey, err := ParsePrivateKeyPKCS8PEM(pem)\nother, err := ParsePKCS1PrivateKeyPEM(pem)\nthird, err := X509Certificate2FromPEM(pem)\n// -----END PRIVATE KEY-----\n",
                header("")
            ),
        ),
        (
            "sample.env",
            format!(
                "KEY=\"{}\nREPLACE_WITH_Base64_KEY_1\nREPLACE_WITH_Base64_KEY_2\nREPLACE_WITH_Base64_KEY_3\n-----END PRIVATE KEY-----\"\n",
                header("")
            ),
        ),
    ];
    for (file, text) in &files {
        std::fs::write(dir.path().join(file), text).unwrap();
    }
    let report = check(dir.path(), "compact");
    assert!(!report.contains("private key"), "{report}");
}
