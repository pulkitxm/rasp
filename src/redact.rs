use std::borrow::Cow;
use std::sync::LazyLock;

use regex::{Captures, Regex};

macro_rules! pattern {
    ($name:ident, $regex:expr) => {
        static $name: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new($regex).ok());
    };
}

pattern!(
    COLOR,
    r"\x1b(?:\[[0-?]*[ -/]*[@-~]|\][^\x07\x1b]*(?:\x07|\x1b\\))"
);
pattern!(
    PRIVATE_KEY,
    r"-----BEGIN [A-Z ]*PRIVATE KEY(?: BLOCK)?-----(?:(?:[ \t]*(?:\r?\n|\\n))*[ \t]*(?:[A-Za-z0-9+/=]{16,}|(?:Proc-Type|DEK-Info|Version|Comment):[^\r\n]*))*(?:(?:[ \t]*(?:\r?\n|\\n))*[ \t]*(?:[A-Za-z0-9+/=]{1,15}[ \t]*(?:\r?\n|\\n)[ \t]*)?-----END[^\r\n]*)?"
);
pattern!(
    PASSWORD,
    r#"(\b[A-Za-z][A-Za-z0-9+.-]*://)([^\s/?#:@"`]*):([^\s"`]+?)@([A-Za-z0-9\[])"#
);
pattern!(
    USER_INFO,
    r#"(\b[A-Za-z][A-Za-z0-9+.-]*://)([^\s/?#"`<>]+)@"#
);
pattern!(
    BARE_LOGIN,
    r#"(^|[\s'"(=])[A-Za-z0-9._-]+:[^\s/@:'"]{3,}@((?:[A-Za-z0-9-]+\.)+[A-Za-z]{2,}[:/])"#
);
pattern!(
    QUERY_SECRET,
    r#"(?i)([?&#;](?:access_token|refresh_token|id_token|private_token|private-token|oauth_token|auth_token|token|jwt|auth|api_key|apikey|key|password|passwd|client_secret|secret|sessionid|session|sig|signature|x-amz-signature|x-amz-credential|x-amz-security-token|x-goog-signature|x-goog-credential)=)[^&\s'"`<>#;]+"#
);
pattern!(
    ASSIGNED,
    r#"(?i)((?:_authtoken|_auth|_password|\bsignature)\s*=\s*["']?)[^\s'"&,]+"#
);
pattern!(
    COOKIE,
    r#"(?i)(\b(?:set-)?cookie\b["']?\s*:\s*["']?)[^\r\n"']+"#
);
pattern!(
    HEADER,
    r#"(?i)(\b(?:proxy-authorization|authorization|private-token|x-api-key|api-key|x-auth-token|x-gitlab-token|x-goog-api-key)\b["']?\s*[:=]\s*["']?)((?:(?:basic|bearer|token|apikey|digest)\s+)?)([^\s"'`,;}\]]+)"#
);

const HIDDEN: &str = "***";

pub(crate) fn said(error: &anyhow::Error) -> String {
    redact(&format!("{error:#}")).into_owned()
}

pub(crate) fn redact(text: &str) -> Cow<'_, str> {
    let mut text = Cow::Borrowed(text);
    if text.contains('\u{1b}') {
        text = replaced(text, &COLOR, |_| String::new());
    }
    if text.contains("PRIVATE KEY") {
        text = replaced(text, &PRIVATE_KEY, |_| HIDDEN.to_owned());
    }
    if text.contains('@') {
        text = replaced(text, &PASSWORD, |found| {
            let password = &found[3];
            let past_digits = password.trim_start_matches(|c: char| c.is_ascii_digit());
            let port =
                past_digits.len() < password.len() && past_digits.starts_with(['/', '?', '#']);
            if port || !password.contains(['/', '?', '#', '<', '>']) {
                return found[0].to_owned();
            }
            format!("{}{HIDDEN}@{}", &found[1], &found[4])
        });
        text = replaced(text, &USER_INFO, |found| {
            if &found[2] == "git" {
                return found[0].to_owned();
            }
            format!("{}{HIDDEN}@", &found[1])
        });
        text = replaced(text, &BARE_LOGIN, |found| {
            format!("{}{HIDDEN}@{}", &found[1], &found[2])
        });
    }
    if text.contains('=') {
        for pattern in [&QUERY_SECRET, &ASSIGNED] {
            text = replaced(text, pattern, |found| format!("{}{HIDDEN}", &found[1]));
        }
    }
    if text.contains([':', '=']) {
        text = replaced(text, &COOKIE, |found| format!("{}{HIDDEN}", &found[1]));
        text = replaced(text, &HEADER, |found| {
            let value = &found[3];
            let token = value.len() >= 8 && value.bytes().any(|byte| byte.is_ascii_digit());
            if found[2].is_empty() && !token {
                return found[0].to_owned();
            }
            format!("{}{}{HIDDEN}", &found[1], &found[2])
        });
    }
    match crate::rules::mask_secrets(&text) {
        Cow::Borrowed(_) => text,
        Cow::Owned(masked) => Cow::Owned(masked),
    }
}

fn replaced<'a>(
    text: Cow<'a, str>,
    pattern: &LazyLock<Option<Regex>>,
    with: impl FnMut(&Captures<'_>) -> String,
) -> Cow<'a, str> {
    let Some(pattern) = pattern.as_ref() else {
        return text;
    };
    match pattern.replace_all(&text, with) {
        Cow::Borrowed(_) => text,
        Cow::Owned(changed) => Cow::Owned(changed),
    }
}

#[cfg(test)]
mod tests {
    use super::redact;

    const SECRET: &str = "S3cretValue9";

    #[test]
    fn credentials_in_urls_and_headers_are_hidden() {
        for (text, told) in [
            (
                "failed to fetch https://oauth2:S3cret@host.example/a.git",
                "failed to fetch https://***@host.example/a.git",
            ),
            (
                "`git+https://S3cret@host/a?rev=1#abc`",
                "`git+https://***@host/a?rev=1#abc`",
            ),
            (
                "ssh://git@github.com/a/b and ssh://user:p%40ss@h/c",
                "ssh://git@github.com/a/b and ssh://***@h/c",
            ),
            (
                "GET https://h/x?page=2&access_token=S3cret&sig=S3cret failed",
                "GET https://h/x?page=2&access_token=***&sig=*** failed",
            ),
            (
                "Authorization: Bearer S3cret.abc",
                "Authorization: Bearer ***",
            ),
            (
                "http://proxy.example:8080/a@b and mail a@b.example",
                "http://proxy.example:8080/a@b and mail a@b.example",
            ),
            (
                "go: https://proxy.example/x/@v/list and pkg@v1.2.3: authorization: required",
                "go: https://proxy.example/x/@v/list and pkg@v1.2.3: authorization: required",
            ),
            ("u:pa55w0rd@h.example:org/r.git", "***@h.example:org/r.git"),
        ] {
            assert_eq!(redact(text), told);
        }
    }

    #[test]
    fn a_secret_is_hidden_in_every_shape_a_tool_prints_it() {
        for shape in [
            "https://u:pa'S@h/r.git",
            "https://u:pa\\S@h/r.git",
            "https://u:pa<S@h/r.git",
            "https://u:pa/S@h/r.git",
            "https://u:pa#S@h/r.git",
            "https://u:pa?S@h/r.git",
            "https://u:S@ss@h/r.git",
            "authorization: 'Bearer S'",
            "\"Authorization\": \"Bearer S\"",
            "{'Authorization': 'token S'}",
            "Authorization: S",
            "Authorization: ApiKey S",
            "PRIVATE-TOKEN: S",
            "X-Api-Key: S",
            "Cookie: theme=a; session=S",
            "Authorization: AWS4-HMAC-SHA256 Credential=a/b, SignedHeaders=host, Signature=S",
            "?refresh_token=S",
            "&id_token=S",
            "?jwt=S",
            "?private-token=S",
            "?X-Goog-Signature=S",
            "?a=1&amp;token=S",
            "//registry.npmjs.org/:_authToken=S",
            "\u{1b}[36mhttps://\u{1b}[0mu:S@h/r",
            "?\u{1b}[1mtoken\u{1b}[0m=S",
            "Authorization: Bearer\u{1b}[0m S",
        ] {
            let text = shape
                .replace('S', SECRET)
                .replace("?X-Goog-SECRETignature", "?X-Goog-Signature");
            let text = if shape.contains("Signature=S") {
                shape.replace("=S", &format!("={}", "0123456789abcdef".repeat(4)))
            } else {
                text
            };
            let told = redact(&text).into_owned();
            assert!(
                !told.contains(SECRET) && !told.contains("0123456789abcdef"),
                "{shape}: {told}"
            );
        }
    }

    #[test]
    fn tokens_and_private_keys_are_masked_and_the_rest_of_the_error_stays() {
        let token = ["ghp", "_", &"a1".repeat(18)].concat();
        let told = redact(&format!("remote: bad token {token}")).into_owned();
        assert!(!told.contains(&token), "{told}");
        assert!(told.contains("ghp_"), "{told}");
        let body = "MIIEowIBAAKCAQEA".repeat(4);
        for text in [
            format!("-----BEGIN PRIVATE KEY-----\n{body}\nab12==\n-----END PRIVATE KEY-----"),
            format!("-----BEGIN RSA PRIVATE KEY-----\r\n{body}"),
            format!("-----BEGIN PRIVATE KEY-----\\n{body}\\n-----END PRIVATE KEY-----"),
        ] {
            let told = redact(&format!("{text}\n\nCaused by:\n  permission denied")).into_owned();
            assert!(!told.contains("MIIE") && !told.contains("ab12"), "{told}");
            assert!(told.contains("Caused by:\n  permission denied"), "{told}");
        }
    }

    #[test]
    fn a_very_large_error_is_redacted_quickly() {
        let token = ["ghp", "_", &"a1".repeat(18)].concat();
        let text = format!("{token} ").repeat(20_000);
        let started = std::time::Instant::now();
        let told = redact(&text).into_owned();
        assert!(!told.contains(&token));
        assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
    }
}
