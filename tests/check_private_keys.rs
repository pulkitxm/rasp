use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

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
        (
            "removed.diff",
            format!("-{start}\n-{}\n-{close}\n", pieces(&key, 32).join("\n-")),
        ),
        ("list.js", wrapped("EC ", 12, "\",\n  \"")),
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
        assert!(!report.contains(pieces(&key, 8)[0]), "{format}: {report}");
    }
}

#[test]
fn a_short_key_with_the_fixed_start_of_its_format_is_found() {
    let dir = tempfile::tempdir().unwrap();
    let start = OPENSSH_START;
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

const KEY_STARTS: [(&str, &str); 35] = [
    ("pgp_ed448", "lIwFay5CMBYAAAA/"),
    ("pgp_ed448_new_algorithm", "xXkGay5CMBwAAAA5"),
    ("pgp_rsa", "lQOYBGsuP5gB"),
    ("pgp_rsa_4096", "lQcYBGsuP5wBEACq"),
    ("pgp_dsa", "lQNTBGsuP54RCACI"),
    ("pgp_ed25519", "lFgEay4/oRYJKw"),
    ("pgp_p256", "lHcEay4/ohMIKoZIzj0D"),
    ("pgp_new_format", "xVgEay4/oRYJKwYB"),
    ("pgp_new_format_rsa", "xcLYBGsuP5gBCACh"),
    ("brainpool_p160_pkcs8", "MHwCAQAwFAYHKoZIzj0C"),
    ("brainpool_p160", "MFQCAQEEF"),
    ("rsa_three_primes", "MIIFWQIBAQKCAQEA"),
    ("ml_dsa", "MDQCAQAwCwYJYIZIAWUDBAMR"),
    ("encrypted_sha1", "MFcwGwYJKoZIhvcNAQUDMA4E"),
    ("encrypted_rc4", "MFgwHAYKKoZIhvcNAQwBATAO"),
    ("rsa", "MIIEowIBAAKCAQEA"),
    ("rsa_8192", "MIISKQIBAAKCBAEA"),
    ("rsa_8192_pkcs8", "MIISQwIBADANBgkqhkiG"),
    ("rsa_pss", "MIIE8AIBADBBBgkq"),
    ("p521_short", "MFACAQEEQg"),
    ("rsa_512", "MIIBOgIBAAJBAL"),
    ("rsa_pkcs8", "MIICdwIBADANBgkqhkiG9w0BAQEFAASC"),
    ("p256", "MHcCAQEEI"),
    ("p256_pkcs8", concat!("MI", "GHAgEAMBMGByqGSM49")),
    ("p256_pkcs8_short", "MEECAQAwEwYHKoZIzj0C"),
    ("p384", "MIGkAgEBBD"),
    ("p521", "MIHcAgEBBEI"),
    ("p521_pkcs8", "MIHuAgEAMBAGByqGSM49"),
    ("secp256k1_short", "MC4CAQEEI"),
    ("secp256k1_pkcs8_short", "MD4CAQAwEAYHKoZIzj0C"),
    ("p384_short", "MD4CAQEEM"),
    ("ed25519", "MC4CAQAwBQYDK2VwBCIEI"),
    ("ed25519_with_public", "MFECAQEwBQYDK2VwBCIEI"),
    ("encrypted", "MIIFHDBOBgkqhkiG9w0BBQ0w"),
    ("encrypted_short", "MIGbMFcGCSqGSIb3DQEFDTBK"),
];
const OPENSSH_START: &str = "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gt";

fn template(kind: &str) -> String {
    format!("`{}${{key}}-----END {kind}PRIVATE KEY-----`", header(kind))
}

#[test]
fn a_key_apart_from_its_header_is_found_and_hidden() {
    let dir = tempfile::tempdir().unwrap();
    let secret = short_key();
    let filler = "const a = 1;\n".repeat(80);
    let mut files: Vec<(String, String)> = KEY_STARTS
        .iter()
        .map(|(name, start)| {
            (
                format!("{name}.js"),
                format!(
                    "const key = '{start}{secret}==';\n{filler}use({});\n",
                    template("RSA ")
                ),
            )
        })
        .collect();
    let key = format!("MIIEowIBAAKCAQEA{secret}");
    files.extend([
        (
            "openssh.js".to_owned(),
            format!(
                "const key = '{OPENSSH_START}{secret}';\nuse({});\n",
                template("OPENSSH ")
            ),
        ),
        (
            "openssh_joined.js".to_owned(),
            format!(
                "const key = '{OPENSSH_START}' +\n  '{secret}';\n{filler}use({});\n",
                template("OPENSSH ")
            ),
        ),
        (
            "openssh_lines.js".to_owned(),
            format!(
                "const key = `{OPENSSH_START}\r\n  {secret}\r\n`;\nuse({});\n",
                template("OPENSSH ")
            ),
        ),
        (
            "joined.js".to_owned(),
            format!(
                "const key =\n  '{}';\n{filler}use({});\n",
                pieces(&key, 30).join("' +\n  '"),
                template("RSA ")
            ),
        ),
        (
            "Indented.java".to_owned(),
            format!(
                "String key = \"{}\";\n{filler}use({});\n",
                pieces(&key, 30).join(&format!("\" +\n{}\"", " ".repeat(24))),
                template("RSA ")
            ),
        ),
        (
            "joined.vb".to_owned(),
            format!(
                "key = \"{}\"\r\n{filler}use({})\r\n",
                pieces(&key, 30).join("\" & _\r\n  \""),
                template("RSA ")
            ),
        ),
        (
            "after.ts".to_owned(),
            format!("use({});\n{filler}const key = '{key}';\n", template("")),
        ),
        (
            "windows.ts".to_owned(),
            format!(
                "\u{feff}const key = \"{key}\";\r\nuse({});\r\n",
                template("")
            ),
        ),
        (
            "escaped lines.json".to_owned(),
            format!(
                "{{ \"é\": \"\\n{}\", \"b\": \"{}\" }}",
                pieces(&key, 20).join("\\r\\n"),
                header("")
            ),
        ),
        (
            "slashes.php".to_owned(),
            format!(
                "<?php\n$key = \"{}\";\n$pem = '{}' . $key;\n",
                pieces(&key, 20).join("\\/"),
                header("RSA ")
            ),
        ),
    ]);
    for (file, text) in &files {
        std::fs::write(dir.path().join(file), text).unwrap();
    }
    for format in [
        "pretty", "compact", "json", "sarif", "github", "junit", "gitlab",
    ] {
        let report = check(dir.path(), format);
        for (file, _) in &files {
            assert!(
                report.contains(file) || report.contains(&file.replace(' ', "%20")),
                "{format} {file}: {report}"
            );
        }
        let parts = pieces(&key, 4).into_iter().chain(pieces(&secret, 4));
        for part in parts.filter(|part| *part != "MIIE") {
            assert!(!report.contains(part), "{format} {part}: {report}");
        }
    }
    let report = check(dir.path(), "compact");
    assert!(report.contains("rsa.js:1:14:"), "{report}");
    assert!(report.contains("after.ts:82:14:"), "{report}");
    assert!(!report.contains("rsa.js:82:"), "{report}");
    assert_eq!(
        report.matches("possible private key committed").count(),
        files.len(),
        "{report}"
    );
}

fn encrypted_shapes() -> Vec<(&'static str, String)> {
    let salt = "0123456789ABCDEF".repeat(2);
    let field = format!("DEK-Info: AES-256-CBC,{salt}");
    let secret = short_key();
    let rest: String = pieces(&secret, 8).into_iter().rev().collect();
    let start = header("RSA ");
    let end = "-----END RSA PRIVATE KEY-----";
    vec![
        (
            "divider.py",
            format!(
                "KEY = (\n    \"{start}\\n\"\n    # ----------\n    \"Proc-Type: 4,ENCRYPTED\\n\"\n    \"{field}\\n\"\n    \"\\n\"\n    \"{secret}\\n\"\n    \"{rest}\\n\"\n    \"{end}\\n\"\n)\n"
            ),
        ),
        (
            "constants.js",
            format!(
                "const HEADER = '{start}';\nconst FOOTER = '{end}';\nconst body = `Proc-Type: 4,ENCRYPTED\n{field}\n\n{secret}\n{rest}`;\n"
            ),
        ),
        (
            "before.js",
            format!(
                "const body = `Proc-Type: 4,ENCRYPTED\r\n{field}\r\n\r\n{secret}\r\n{rest}`;\r\nuse(`{start}${{body}}{end}`);\r\n"
            ),
        ),
        (
            "fields.json",
            format!(
                "{{\"é\": \"{start}\", \"info\": \"{field}\", \"end\": \"{end}\", \"body\": \"{secret}{rest}\"}}"
            ),
        ),
        (
            "one line.js",
            format!(
                "const H='{start}',F='{end}',P='Proc-Type: 4,ENCRYPTED\\n{field}\\n\\n',b='{secret}{rest}';"
            ),
        ),
        (
            "field first.js",
            format!(
                "const P = '{field}\\n\\n';\nconst H = '{start}';\nconst F = '{end}';\nconst b = '{secret}{rest}';\n"
            ),
        ),
        (
            "joined_salt.js",
            format!(
                "const H = '{start}', F = '{end}';\nconst P = 'DEK-Info: AES-256-CBC,' + '{salt}';\nconst b = '{secret}{rest}';\n"
            ),
        ),
        (
            "sample.js",
            format!(
                "const H = '{start}', F = '{end}';\n// {field}\nconst b = `{field}\n\n{secret}\n{rest}`;\n"
            ),
        ),
        (
            "plain.js",
            format!(
                "const H = '{start}', F = '{end}';\n// {field}\nconst b = 'MIIEowIBAAKCAQEA{secret}{rest}';\n"
            ),
        ),
        (
            "narrow.js",
            format!(
                "const HEADER = '{start}';\nconst FOOTER = '{end}';\nconst body = `{field}\n\n{}`;\n",
                pieces(&secret, 20).join("\n")
            ),
        ),
    ]
}

#[test]
fn an_encrypted_key_apart_from_its_header_is_found_and_hidden() {
    let dir = tempfile::tempdir().unwrap();
    let shapes = encrypted_shapes();
    for (file, text) in &shapes {
        std::fs::write(dir.path().join(file), text).unwrap();
    }
    let report = check(dir.path(), "compact");
    for (file, _) in &shapes {
        assert_eq!(
            report.matches(&format!("{file}:")).count(),
            1,
            "{file}: {report}"
        );
    }
    let secret = short_key();
    for format in [
        "pretty", "compact", "json", "sarif", "github", "junit", "gitlab",
    ] {
        let report = check(dir.path(), format);
        for part in pieces(&secret, 8) {
            assert!(!report.contains(part), "{format} {part}: {report}");
        }
    }
    for (file, line) in shapes.iter().filter(|(_, text)| text.lines().count() == 1) {
        std::fs::write(dir.path().join(file), format!("{line} \n")).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["check", "--format", "json", "--rule", "trailing-whitespace"])
        .current_dir(dir.path())
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap();
    let report = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        report.matches("\"trailing-whitespace\"").count(),
        2,
        "{report}"
    );
    let start: String = secret.chars().take(8).collect();
    assert!(!report.contains(&start), "{report}");
}

#[test]
fn an_encryption_field_without_a_key_is_no_secret() {
    let dir = tempfile::tempdir().unwrap();
    let start = header("RSA ");
    let end = "-----END RSA PRIVATE KEY-----";
    let field = format!("DEK-Info: AES-256-CBC,{}", "0123456789ABCDEF".repeat(2));
    let sum: String = short_key().chars().take(43).collect();
    let public = format!(
        "-----BEGIN PUBLIC KEY-----\n{}\n-----END PUBLIC KEY-----",
        short_key()
    );
    let files = [
        (
            "fields.txt",
            format!("{start}\nProc-Type: 4,ENCRYPTED\n{field}\n{end}\n"),
        ),
        (
            "cut.md",
            format!("{start}\nProc-Type: 4,ENCRYPTED\n{field}\n\n...\n{end}\n\n{public}\n"),
        ),
        (
            "parser.go",
            format!(
                "var start = \"{start}\"\n\n// ----------\nvar info = \"{field}\"\n\nfunc parseTheFieldsOfAnEncryptedPrivateKeyFile(text string) error {{\n\treturn errors.New(\"no key\")\n}}\n"
            ),
        ),
        (
            "public.js",
            format!(
                "const H = '{start}';\nconst F = '{end}';\nconst I = '{field}';\nconst P = 'MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAE{}';\n",
                short_key()
            ),
        ),
        (
            "certificate.js",
            format!(
                "const H = '{start}';\nconst F = '{end}';\nconst I = '{field}';\nconst C = 'MIIDdzCCAl+gAwIBAgIE{}';\n",
                short_key()
            ),
        ),
        (
            "sum.py",
            format!("# {start}\n# {end}\n# {field}\nself.sum = \"{sum}=\"\n"),
        ),
        (
            "digest.txt",
            format!(
                "{start}\n{field}\n...\n{end}\nsha1 {}\nsee https://example.com/{}\nsha256 {}\n",
                "0123456789abcdef".repeat(3),
                short_key(),
                sum
            ),
        ),
    ];
    for (file, text) in &files {
        std::fs::write(dir.path().join(file), text).unwrap();
    }
    let report = check(dir.path(), "compact");
    assert!(!report.contains("private key"), "{report}");
}

#[test]
fn text_that_only_resembles_a_key_apart_from_a_header_is_no_secret() {
    let dir = tempfile::tempdir().unwrap();
    let secret = short_key();
    let files = [
        ("certificate.js", format!("MIIDdzCCAl{secret}{secret}")),
        (
            "public.js",
            format!("MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8A{secret}"),
        ),
        ("public_ed25519.js", format!("MCowBQYDK2VwAyEA{secret}")),
        ("request.js", format!("MIICWjCCAUICAQAw{secret}")),
        ("store.js", format!("MIIKYgIBAzCCCh{secret}")),
        (
            "cut.js",
            "MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSj".to_owned(),
        ),
        ("pgp_start.js", "lFgEay4/oRYJKwYBBAHa".to_owned()),
        (
            "inside.js",
            format!("{}MIIEowIBAAKCAQEA{secret}", short_key()),
        ),
        ("digest.js", "0123456789abcdef".repeat(8)),
    ];
    for (file, key) in &files {
        std::fs::write(
            dir.path().join(file),
            format!("const key = '{key}';\nuse({});\n", template("")),
        )
        .unwrap();
    }
    let report = check(dir.path(), "compact");
    assert!(!report.contains("private key"), "{report}");
}

#[test]
fn a_reported_block_and_a_key_apart_from_it_are_two_findings() {
    let dir = tempfile::tempdir().unwrap();
    let key = format!("MIIEowIBAAKCAQEA{}", short_key());
    std::fs::write(
        dir.path().join("a.js"),
        format!(
            "const pem = `{}\n{key}\n-----END RSA PRIVATE KEY-----`;\nconst key = '{key}';\n",
            header("RSA ")
        ),
    )
    .unwrap();
    let report = check(dir.path(), "compact");
    assert!(report.contains("a.js:1:14:"), "{report}");
    assert!(report.contains("a.js:4:14:"), "{report}");
    assert_eq!(
        report.matches("possible private key committed").count(),
        2,
        "{report}"
    );
}

#[test]
fn a_line_with_a_key_is_hidden_when_another_rule_reports_it() {
    let dir = tempfile::tempdir().unwrap();
    let secret = short_key();
    std::fs::write(
        dir.path().join("a.js"),
        format!("const key = 'MIIEowIBAAKCAQEA{secret}'; \n"),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["check", "--format", "json", "--rule", "trailing-whitespace"])
        .current_dir(dir.path())
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap();
    let report = String::from_utf8(output.stdout).unwrap();
    assert!(report.contains("trailing-whitespace"), "{report}");
    assert!(report.contains("MIIE****"), "{report}");
    assert!(!report.contains(&secret), "{report}");
}

#[test]
fn a_short_key_joined_from_a_long_and_a_plain_piece_is_found() {
    let dir = tempfile::tempdir().unwrap();
    let start = "MC4CAQAwBQYDK2VwBCIEI";
    let key = short_key();
    let (left, _) = key.split_at(18);
    std::fs::write(
        dir.path().join("a.java"),
        format!(
            "b.append(\"{}\").append(\"{start}{left}\").append(\"{}\").append(\"-----END PRIVATE KEY-----\");\n",
            header(""),
            "plainlowerlettersonlyhere"
        ),
    )
    .unwrap();
    let report = check(dir.path(), "compact");
    assert!(report.contains("a.java:"), "{report}");
}

#[test]
fn every_key_far_below_a_header_is_a_finding() {
    let dir = tempfile::tempdir().unwrap();
    let key = format!("MIIEowIBAAKCAQEA{}", short_key());
    let filler = "const a = 1;\n".repeat(30);
    std::fs::write(
        dir.path().join("a.js"),
        format!(
            "const start = '{}'; // rasp-ignore secrets\nconst one = '{key}';\n{filler}const two = '{key}';\nconst three = [\n  '{key}',\n  '{key}',\n];\n",
            header("RSA ")
        ),
    )
    .unwrap();
    let report = check(dir.path(), "compact");
    for place in ["a.js:33:14:", "a.js:35:4:", "a.js:36:4:"] {
        assert!(report.contains(place), "{place}: {report}");
    }
}

#[test]
fn names_and_numbers_after_a_header_are_no_key() {
    let dir = tempfile::tempdir().unwrap();
    let files = [
        (
            "kinds.py",
            format!(
                "KINDS = (\"{}\", {})\n",
                header(""),
                [3, 5, 4, 6, 3, 7, 5, 4, 6, 5, 7, 3]
                    .iter()
                    .scan(short_key(), |rest, width| {
                        let name: String = rest.drain(..width).collect();
                        Some(format!("\"{name}\""))
                    })
                    .chain((0..12).map(|at| format!("\"Pkcs{at}V{}\"", at * at)))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ),
        (
            "escapes.c",
            format!(
                "const char *a[] = {{\"{}\", \"{}\"}};\n",
                header(""),
                (0x3A_u8..0x6A)
                    .map(|byte| format!("\\x{byte:02X}"))
                    .collect::<Vec<_>>()
                    .concat()
            ),
        ),
        (
            "table_test.go",
            format!(
                "var tests = []T{{\n\t{{\"{}\", {}, nil}},\n}}\n",
                header(""),
                pieces(&short_key(), 20).join("Der, ")
            ),
        ),
        (
            "template.env",
            format!(
                "PRIVATE_KEY=\"{}\"\n{}\n# ----- mail -----\nHOST=a\n",
                header(""),
                ["ONE", "TWO", "THREE"]
                    .iter()
                    .zip(pieces(&short_key(), 20))
                    .map(|(name, id)| format!("{name}_ID={id}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            ),
        ),
        (
            "bytes.py",
            format!(
                "MAGIC = [\"{}\", {}]\n",
                header(""),
                (0x3A_u8..0x6A)
                    .map(|byte| format!("0x{byte:02X}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ),
    ];
    for (file, text) in &files {
        std::fs::write(dir.path().join(file), text).unwrap();
    }
    let report = check(dir.path(), "compact");
    assert!(!report.contains("private key"), "{report}");
}

#[test]
fn a_key_apart_from_its_header_is_found_and_hidden_however_its_lines_are_joined() {
    let dir = tempfile::tempdir().unwrap();
    let secret = short_key();
    let rest: String = pieces(&secret, 8).into_iter().rev().collect();
    let openssh = format!("{OPENSSH_START}Z{secret}{rest}");
    let rsa = format!("MIIEowIBAAKCAQEA{secret}{rest}");
    let joins = [
        ("array.js", "',\n  '"),
        ("bytes.py", "\\n\"\n  b\""),
        ("added.py", "\"\nk += \""),
        ("constant.js", "\" + EOL + \""),
        ("continued.sh", "\\\n"),
        ("comment.rb", "\n# "),
        ("lines.txt", "\n"),
        ("windows.txt", "\r\n  "),
        ("spaces.env", " "),
        ("Appended.java", "\").append(\""),
        ("page.html", "<br>"),
        ("list.yaml", "\n  - "),
        ("twice.json", "\\\\n"),
        ("query.txt", "%0A"),
    ];
    let mut files = Vec::new();
    for (name, join) in joins {
        for (kind, key, width) in [
            ("openssh", &openssh, 70),
            ("rsa48", &rsa, 48),
            ("rsa24", &rsa, 24),
        ] {
            let lines = pieces(key, width).join(join);
            files.push((
                format!("{kind}_{name}"),
                format!("k = \"{lines}\"\nuse({});\n", template("RSA ")),
            ));
        }
    }
    files.push((
        "percent.txt".to_owned(),
        format!(
            "k=MIIEowIBAAKCAQEA{}\nuse({});\n",
            secret
                .replace(['K', 'p'], "%2B")
                .replace(['A', 'f'], "\\u002F"),
            template("RSA ")
        ),
    ));
    files.push((
        "open.java".to_owned(),
        format!(
            "b.append(\"{}\").append(\"{}\").append(FOOTER);\n",
            header("RSA "),
            pieces(&rsa, 24).join("\").append(\"")
        ),
    ));
    for (file, text) in &files {
        std::fs::write(dir.path().join(file), text).unwrap();
    }
    for format in ["pretty", "json"] {
        let report = check(dir.path(), format);
        for (file, _) in &files {
            assert!(report.contains(file.as_str()), "{format} {file}: {report}");
        }
        for part in pieces(&secret, 6).into_iter().chain(pieces(&rest, 6)) {
            assert!(!report.contains(part), "{format} {part}: {report}");
        }
    }
}

#[test]
fn an_encrypted_openssh_key_with_a_plain_second_line_is_found() {
    let dir = tempfile::tempdir().unwrap();
    let secret = short_key();
    let start = "b3BlbnNzaC1rZXktdjEAAAAACmFlczI1Ni1jdHIAAAAGYmNyeXB0AAAAGAAAABBZ6tKVtG";
    let plain = "AAAAEAAAAAEAAABoAAAAE2VjZHNhLXNoYTItbmlzdHAyNTYAAAAIbmlzdHAyNTYAAABBBA";
    let rest: String = pieces(&secret, 8).into_iter().rev().collect();
    let key = format!("{start}{plain}{secret}{rest}{secret}");
    let mut files = Vec::new();
    for (name, join) in [
        ("array.js", "',\n  '"),
        ("added.js", "\\n';\nk += '"),
        ("numbered.env", "\nKEY_LINE_2="),
        ("built.java", "\").append(\"\\n\");\nsb.append(\""),
    ] {
        files.push((
            name,
            format!(
                "k = '{}';\nuse({});\n",
                pieces(&key, 70).join(join),
                template("OPENSSH ")
            ),
        ));
    }
    let narrow = pieces(
        &format!("MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSj{secret}{rest}"),
        16,
    )
    .join("\")\nself.private_key.append_line(\"");
    files.push((
        "narrow.py",
        format!(
            "self.private_key.append_line(\"{narrow}\")\nuse({});\n",
            template("")
        ),
    ));
    for (file, text) in &files {
        std::fs::write(dir.path().join(file), text).unwrap();
    }
    for (file, lines) in [
        ("sample.js", &["..."][..]),
        (
            "redacted.js",
            &[&*"X".repeat(70), &*"Y".repeat(70), pieces(&key, 70)[4]][..],
        ),
    ] {
        let lines = lines.join("',\n  '");
        std::fs::write(
            dir.path().join(file),
            format!(
                "k = '{start}',\n  '{plain}',\n  '{lines}';\nuse({});\n",
                template("OPENSSH ")
            ),
        )
        .unwrap();
    }
    let report = check(dir.path(), "compact");
    for (file, _) in &files {
        assert!(report.contains(file), "{file}: {report}");
    }
    assert!(!report.contains("sample.js"), "{report}");
    assert!(!report.contains("redacted.js"), "{report}");
}

#[test]
fn cut_samples_of_keys_next_to_other_text_are_no_secret() {
    let dir = tempfile::tempdir().unwrap();
    let cut = "MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSj";
    let names = "privateKeyFromPkcs8PemWithoutPassphrase1";
    let files = [
        (
            "same.js",
            format!("a('{cut}');\nb('{cut}');\nc('{cut}');\n"),
        ),
        (
            "samples.js",
            format!("a('{cut}');\nb('{}');\n", cut.replace("EvQ", "EvA")),
        ),
        (
            "hash.js",
            format!(
                "a('{cut}', '{}');\n",
                "0123456789abcdef".repeat(3).split_at(40).0
            ),
        ),
        ("names.js", format!("a('{cut}', {names}, {names}2);\n")),
        (
            "words.java",
            format!(
                "signer.use('MC4CAQAwBQYDK2VwBCIEI{}...').with(SignatureAlgorithm.Ed25519);\n",
                pieces(&short_key(), 25)[0]
            ),
        ),
        (
            "joined.js",
            format!("expect(key).toBe('{cut}' +\n{}'...');\n", " ".repeat(40)),
        ),
        (
            "token.js",
            format!("a('{cut}', '{}');\n", pieces(&short_key(), 30)[0]),
        ),
        (
            "far.js",
            format!(
                "a('{cut}');\n{}b('{}');\n",
                "f();\n".repeat(30),
                pieces(&short_key(), 40)[0]
            ),
        ),
    ];
    for (file, text) in &files {
        std::fs::write(
            dir.path().join(file),
            format!("{text}use({});\n", template("")),
        )
        .unwrap();
    }
    let report = check(dir.path(), "compact");
    assert!(!report.contains("private key"), "{report}");
}

#[test]
fn an_encrypted_key_in_lines_with_long_prefixes_is_found() {
    let dir = tempfile::tempdir().unwrap();
    let key = wrapped("RSA ", 64, "\n");
    let long = "2026-01-02T03:04:05.678Z host.example app[12]: INFO (worker-1) deploy.step: ";
    let files = [
        (
            "sys.log",
            key.lines()
                .map(|line| [long, long, line, "\r\n"].concat())
                .collect::<Vec<_>>()
                .concat(),
        ),
        (
            "docker.json.log",
            key.lines()
                .map(|line| {
                    [
                        "{\"log\":\"",
                        line,
                        "\\n\",\"stream\":\"stdout\",\"time\":\"2026-01-02T03:04:05.678901234Z\"}\n",
                    ]
                    .concat()
                })
                .collect::<Vec<_>>()
                .concat(),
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
fn a_key_in_lines_that_name_a_link_or_a_hash_is_found() {
    let dir = tempfile::tempdir().unwrap();
    let random = short_key();
    let long = "2026-01-01 00:00:00 ".repeat(20);
    for (number, (width, prefix)) in [
        (64, format!("{long}url=https://a.example.com/b;msg=")),
        (64, format!("{long}https://ci.example.com/a#L1:")),
        (64, format!("{long}[https://ci.example.com/a]")),
        (24, "gs://bucket/app.log:".to_owned()),
        (24, "https://ci.example.com/a#L1:".to_owned()),
        (12, "https://ci.example.com/a#L1:".to_owned()),
        (24, "sha256:".to_owned()),
        (16, "//".to_owned()),
    ]
    .iter()
    .enumerate()
    {
        let lines = pieces(&random.repeat(2), *width).join(&format!("\n{prefix}"));
        let file = format!("{number}.log");
        let text = format!(
            "{prefix}{}\n{prefix}{}\n{prefix}-----END PRIVATE KEY-----\n",
            header(""),
            if *width == 64 {
                &random
            } else {
                lines.as_str()
            }
        );
        std::fs::write(dir.path().join(&file), text).unwrap();
        let report = check(dir.path(), "compact");
        assert!(report.contains(&format!("{file}:1:")), "{prefix}: {report}");
    }
}

#[test]
fn a_cut_off_key_in_lines_with_long_prefixes_is_found() {
    let dir = tempfile::tempdir().unwrap();
    let random = short_key();
    let prefix = "2026-01-01 00:00:00 ".repeat(20);
    for (file, start) in [
        (
            "encrypted.log",
            ["Proc-Type: 4,ENCRYPTED", "DEK-Info: AES-256-CBC,0A1B2C3D"].as_slice(),
        ),
        (
            "openssh.log",
            &["b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAA"],
        ),
    ] {
        let lines: String = start
            .iter()
            .chain(&[random.as_str(); 4])
            .flat_map(|line| [prefix.as_str(), line, "\n"])
            .collect();
        std::fs::write(
            dir.path().join(file),
            format!("{prefix}{}\n{lines}", header("RSA ")),
        )
        .unwrap();
        let report = check(dir.path(), "compact");
        assert!(report.contains(&format!("{file}:1:")), "{file}: {report}");
    }
}

#[test]
fn a_key_directly_after_an_escaped_line_end_is_found_and_hidden() {
    let dir = tempfile::tempdir().unwrap();
    let secret = short_key();
    let files = [("percent.txt", "%0A"), ("unicode.json", "\\u000a")];
    for (file, end) in &files {
        std::fs::write(
            dir.path().join(file),
            format!(
                "key={end}MIIEowIBAAKCAQEA{secret}\nuse({});\n",
                template("RSA ")
            ),
        )
        .unwrap();
    }
    let report = check(dir.path(), "pretty");
    for (file, _) in &files {
        assert!(report.contains(file), "{file}: {report}");
    }
    assert!(!report.contains(pieces(&secret, 8)[1]), "{report}");
}

#[test]
fn a_short_key_apart_from_its_header_counts_its_last_line() {
    let dir = tempfile::tempdir().unwrap();
    let key: String = format!("MC4CAQAwBQYDK2VwBCIEI{}", short_key())
        .chars()
        .take(64)
        .collect();
    for width in [20, 24, 32, 40, 48, 60] {
        std::fs::write(
            dir.path().join(format!("w{width}.js")),
            format!(
                "const key = ['{}'];\nuse({});\n",
                pieces(&key, width).join("',\n  '"),
                template("")
            ),
        )
        .unwrap();
    }
    let report = check(dir.path(), "compact");
    for width in [20, 24, 32, 40, 48, 60] {
        assert!(report.contains(&format!("w{width}.js:")), "{report}");
    }
}

#[test]
fn a_key_start_filled_up_with_one_letter_is_no_secret() {
    let dir = tempfile::tempdir().unwrap();
    for (file, letter) in [("x.js", "x"), ("a.js", "A")] {
        std::fs::write(
            dir.path().join(file),
            format!(
                "const key = 'MIIEowIBAAKCAQEA{}';\nuse({});\n",
                letter.repeat(60),
                template("")
            ),
        )
        .unwrap();
    }
    let report = check(dir.path(), "compact");
    assert!(!report.contains("private key"), "{report}");
}

#[test]
fn a_key_that_spells_out_its_curve_is_found() {
    let dir = tempfile::tempdir().unwrap();
    let curve = "MIIBeQIBADCCAQMGByqGSM49AgEwgfcCAQEwLAYHKoZIzj0BAQIhAP";
    std::fs::write(
        dir.path().join("a.js"),
        format!(
            "const key = '{curve}////8{}////{}';\nuse({});\n",
            "A".repeat(24),
            short_key(),
            template("")
        ),
    )
    .unwrap();
    let report = check(dir.path(), "compact");
    assert!(report.contains("a.js:1:14:"), "{report}");
}

#[test]
fn a_key_joined_to_a_certificate_is_found() {
    let dir = tempfile::tempdir().unwrap();
    let filler = "run(one, two);\n".repeat(40);
    let random = short_key();
    std::fs::write(
        dir.path().join("a.js"),
        format!(
            "const start = '{}';\n{filler}use('MIIDdzCCAl+gAwIBAgIE{random}MC4CAQAwBQYDK2VwBCIEI{random}');\n{filler}const end = '-----END PRIVATE KEY-----';\n",
            header("")
        ),
    )
    .unwrap();
    let report = check(dir.path(), "compact");
    assert!(report.contains("a.js:1:"), "{report}");
}

#[test]
fn public_text_between_the_two_markers_is_no_key() {
    let dir = tempfile::tempdir().unwrap();
    let random = short_key();
    let filler = "run(one, two);\n".repeat(40);
    for (file, text) in [
        (
            "token.js",
            format!("eyJhbGciOiJFUzI1NiJ9.eyJzdWIiOiIxIn0.{random}"),
        ),
        ("public.js", format!("MIIBIjANBgkqhkiG9w0BAQEF{random}")),
        ("ssh.js", format!("AAAAC3NzaC1lZDI1NTE5AAAAI{random}")),
        (
            "image.js",
            format!("data:image/png;base64,iVBORw0KGgo{random}"),
        ),
        ("integrity.js", format!("sha256-{}", pieces(&random, 43)[0])),
        (
            "fingerprint.txt",
            format!("256 SHA256:{} me", pieces(&random, 43)[0]),
        ),
        (
            "joined.js",
            pieces(&format!("MIIBojANBgkqhkiG9w0BAQEF{random}"), 44).join("' +\n  '"),
        ),
        ("wrapped.pem", format!("MFkwEwYHKoZIzj0CAQYIKoZI\n{random}")),
        ("curve.js", format!("MHYwEAYHKoZIzj0CAQYFK4EE{random}")),
        ("largest.js", format!("MIGbMBAGByqGSM49AgEGBSuB{random}")),
        ("edwards.js", format!("MCowBQYDK2VwAyEA{random}")),
        ("small.js", format!("MIGfMA0GCSqGSIb3DQEBAQUA{random}")),
        ("large.js", format!("MIICIjANBgkqhkiG9w0BAQEF{random}")),
        (
            "links.md",
            pieces(&random, 11)
                .iter()
                .flat_map(|id| ["https://youtu.be/", id, "\n"])
                .collect(),
        ),
    ] {
        std::fs::write(
            dir.path().join(file),
            format!(
                "const start = '{}';\n{filler}use('{text}');\n{filler}const end = '-----END PRIVATE KEY-----';\n",
                header("")
            ),
        )
        .unwrap();
    }
    let report = check(dir.path(), "compact");
    assert!(!report.contains("private key"), "{report}");
}

#[test]
fn links_behind_a_header_are_no_key() {
    let dir = tempfile::tempdir().unwrap();
    for (file, before, after) in [
        ("short.js", "// https://youtu.be/", ""),
        ("video.js", "// https://www.youtube.com/watch?v=", ""),
        ("time.js", "// https://www.youtube.com/watch?v=", "&t=30"),
        ("anchor.md", "[link](https://example.com/page#", ")"),
    ] {
        let links: String = pieces(&short_key(), 11)
            .iter()
            .flat_map(|id| [before, id, after, "\n"])
            .collect();
        std::fs::write(
            dir.path().join(file),
            format!(
                "const start = '{}';\n{links}const end = '-----END PRIVATE KEY-----';\n",
                header("")
            ),
        )
        .unwrap();
    }
    let report = check(dir.path(), "compact");
    assert!(!report.contains("private key"), "{report}");
}

#[test]
fn a_key_apart_from_its_header_in_other_escapes_is_found_and_hidden() {
    let dir = tempfile::tempdir().unwrap();
    let key = format!("MIIEowIBAAKCAQEA{}", short_key().repeat(3));
    let (first, rest) = key.split_at(56);
    let files = [
        (
            "folded.rb",
            format!("key = \"{first}\\n {}\"\n", pieces(rest, 70).join("\\n ")),
        ),
        (
            "query.js",
            format!("const query = 'a=1&key=%22{key}%22';\n"),
        ),
        ("equals.js", format!("const query = 'a=1&key%3D{key}';\n")),
        (
            "quote.json",
            format!("{{ \"body\": \"{{\\u0022key\\u0022:\\u0022{key}\\u0022}}\" }}\n"),
        ),
        ("byte.py", format!("body = 'key=\\x22{key}\\x22'\n")),
        ("added.patch", format!("+const key = `\n+{key}\n+`;\n")),
        ("comment.js", format!("//{key}\n")),
        ("color.log", format!("\u{1b}[31m{key}\u{1b}[0m\n")),
        (
            "slash.json",
            format!("{{ \"key\": \"{}\" }}\n", key.replacen("EowI", "G\\/AI", 1)),
        ),
        (
            "short.js",
            format!("key('MCUCAQEEI{}');\n", pieces(&short_key(), 43)[0]),
        ),
        (
            "slash.url",
            format!("a=1&key={}\n", key.replacen("EowI", "G%2FAI", 1)),
        ),
    ];
    for (file, text) in &files {
        std::fs::write(
            dir.path().join(file),
            format!("{text}use({});\n", template("RSA ")),
        )
        .unwrap();
    }
    for format in ["compact", "json"] {
        let report = check(dir.path(), format);
        for (file, _) in &files {
            assert!(report.contains(file), "{format} {file}: {report}");
        }
        assert!(!report.contains(pieces(rest, 12)[0]), "{format}: {report}");
    }
}

#[test]
fn a_file_full_of_key_starts_is_checked_in_time() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("b.txt"),
        format!("{}\n{}\n", header(""), "MIIEvQIBADAN%2B".repeat(60000)),
    )
    .unwrap();
    let gap = "a ".repeat(36);
    let starts: Vec<String> = (b'C'..=b'H')
        .flat_map(|first| (b'A'..=b'Z').map(move |second| [b'M', first, second]))
        .map(|start| {
            format!(
                "{}CAQEEIaB3cD4e",
                start.map(char::from).iter().collect::<String>()
            )
        })
        .collect();
    let text = format!(
        "{}\n{}\n",
        header(""),
        starts
            .join(&format!("\n{gap}\n"))
            .lines()
            .collect::<Vec<_>>()
            .repeat(50)
            .join("\n")
    );
    std::fs::write(dir.path().join("a.txt"), text).unwrap();
    let lines: Vec<String> = (b'C'..=b'H')
        .flat_map(|first| (b'A'..=b'Z').map(move |second| [b'M', first, second]))
        .map(|start| {
            format!(
                "{}CAQAwBQYDK2VAAAAA",
                start.map(char::from).iter().collect::<String>()
            )
        })
        .collect();
    std::fs::write(
        dir.path().join("c.txt"),
        format!("{}\n{}", header(""), (lines.join("\n") + "\n").repeat(500)),
    )
    .unwrap();
    let mut run = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["check", "--rule", "secrets", "--quiet"])
        .current_dir(dir.path())
        .env("RASP_NO_CACHE", "1")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while run.try_wait().unwrap().is_none() {
        if start.elapsed() > Duration::from_secs(40) {
            run.kill().unwrap();
            assert!(!run.wait().unwrap().success());
            panic!("the check did not end in 40 seconds");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_short_key_apart_from_its_header_is_found_in_lines_of_any_width() {
    let dir = tempfile::tempdir().unwrap();
    let key = format!("MC4CAQAwBQYDK2VwBCIEI{}", pieces(&short_key(), 43)[0]);
    let bare = format!("MCUCAQEEI{}", pieces(&short_key(), 43)[0]);
    let split = [
        (
            "operator.js",
            format!("const key = '{}';\n", pieces(&bare, 20).join("' +\n  '")),
        ),
        (
            "call.java",
            format!(
                "key.append(\"{}\");\n",
                pieces(&bare, 24).join("\").append(\"")
            ),
        ),
        (
            "lines.log",
            format!("INFO {}\n", pieces(&key, 50).join("\nINFO ")),
        ),
    ];
    for (file, text) in &split {
        std::fs::write(
            dir.path().join(file),
            format!("{text}use({});\n", template("")),
        )
        .unwrap();
    }
    let widths = 22..60;
    for width in widths.clone() {
        std::fs::write(
            dir.path().join(format!("{width}.yaml")),
            format!(
                "start: '{}'\nkey: >-\n  {}\n",
                header(""),
                pieces(&key, width).join("\n  ")
            ),
        )
        .unwrap();
    }
    let report = check(dir.path(), "compact");
    for (file, _) in &split {
        assert!(report.contains(file), "{file}: {report}");
    }
    for width in widths {
        assert!(
            report.contains(&format!("{width}.yaml:")),
            "{width}: {report}"
        );
    }
}

#[test]
fn a_key_with_any_name_before_it_is_found() {
    let dir = tempfile::tempdir().unwrap();
    for (file, kind) in [
        ("a.pem", "SM2 "),
        ("b.pem", "ML-DSA-65 "),
        ("c.pem", "X25519 "),
    ] {
        let text = format!(
            "{}\n{}\n-----END\n",
            header(kind),
            wrapped_body(&short_key())
        );
        std::fs::write(dir.path().join(file), text).unwrap();
    }
    let report = check(dir.path(), "compact");
    for file in ["a.pem:1:1", "b.pem:1:1", "c.pem:1:1"] {
        assert!(report.contains(file), "{file}: {report}");
    }
}

#[test]
fn a_key_in_base64_is_found_and_hidden() {
    use base64::Engine;
    let encoded = |text: &str| base64::engine::general_purpose::STANDARD.encode(text);
    let block = |kind: &str| {
        format!(
            "{}\n{}\n-----END {kind}PRIVATE KEY-----\n",
            header(kind),
            wrapped_body(&short_key())
        )
    };
    let dir = tempfile::tempdir().unwrap();
    let certificate = block("").replace("PRIVATE KEY", "CERTIFICATE");
    let named = encoded(&format!(
        "{}\n{}",
        header(""),
        "write the key here ".repeat(5)
    ));
    for (file, value) in [
        ("plain.yaml", encoded(&block(""))),
        ("rsa.yaml", encoded(&block("RSA "))),
        ("openssh.yaml", encoded(&block("OPENSSH "))),
        ("certificate.yaml", encoded(&certificate)),
        ("named.yaml", named),
    ] {
        let text = format!("data:\n  tls.key: {value} \n");
        std::fs::write(dir.path().join(file), text).unwrap();
    }
    let report = check(dir.path(), "compact");
    for file in ["plain.yaml:2:12", "rsa.yaml:2:12", "openssh.yaml:2:12"] {
        assert!(report.contains(file), "{file}: {report}");
    }
    for file in ["certificate.yaml", "named.yaml"] {
        assert!(!report.contains(file), "{file}: {report}");
    }
    for format in ["pretty", "json", "sarif", "github", "junit", "gitlab"] {
        let report = check(dir.path(), format);
        assert!(!report.contains("LS0tLS1C"), "{format}: {report}");
    }
}

#[test]
fn a_key_in_wrapped_base64_is_found_and_hidden() {
    use base64::Engine;
    let text = format!(
        "{}\n{}\n-----END PRIVATE KEY-----\n",
        header(""),
        wrapped_body(&short_key())
    );
    let encoded = base64::engine::general_purpose::STANDARD.encode(&text);
    let dir = tempfile::tempdir().unwrap();
    for width in [64, 76] {
        let lines = pieces(&encoded, width);
        for (name, end) in [("lf", " \n"), ("crlf", " \r\n")] {
            let value = lines.join(&format!("{end}    "));
            let text = format!("data:{end}  tls.key: |{end}    {value}{end}  next: a{end}");
            std::fs::write(dir.path().join(format!("{name}{width}.yaml")), text).unwrap();
        }
    }
    let report = check(dir.path(), "compact");
    for file in ["lf64", "lf76", "crlf64", "crlf76"] {
        let wanted = format!("{file}.yaml:3:5: error [secrets]");
        assert!(report.contains(&wanted), "{wanted}: {report}");
    }
    for format in ["pretty", "json", "sarif", "github", "junit", "gitlab"] {
        let report = check(dir.path(), format);
        for line in pieces(&encoded, 64).iter().chain(&pieces(&encoded, 76)) {
            let shown = line.len() > 20 && report.contains(line);
            assert!(!shown, "{format}: {report}");
        }
    }
}

fn wrapped_body(key: &str) -> String {
    pieces(&key.repeat(2), 64).join("\n")
}
