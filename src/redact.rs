use std::borrow::Cow;
use std::sync::LazyLock;

use regex::{Captures, Regex};

static USER_INFO: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"(\b[A-Za-z][A-Za-z0-9+.-]*://)([^\s/?#'"`<>\\]+)@"#).ok());

static QUERY_SECRET: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)([?&#](?:access_token|private_token|oauth_token|auth_token|token|auth|api_key|apikey|key|password|passwd|client_secret|secret|sig|signature|x-amz-signature|x-amz-credential|x-amz-security-token)=)[^&\s'"`<>#]+"#,
    )
    .ok()
});

static AUTHORIZATION: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r#"(?i)(\bauthorization:\s*(?:basic|bearer|token)\s+)[^\s'"`]+"#).ok()
});

const HIDDEN: &str = "***";

pub(crate) fn redact(text: &str) -> Cow<'_, str> {
    let mut text = Cow::Borrowed(text);
    if text.contains("://") {
        text = replaced(text, &USER_INFO, |found| {
            if &found[2] == "git" {
                return found[0].to_owned();
            }
            format!("{}{HIDDEN}@", &found[1])
        });
    }
    if text.contains('=') {
        text = replaced(text, &QUERY_SECRET, |found| {
            format!("{}{HIDDEN}", &found[1])
        });
    }
    if text.contains(':') {
        text = replaced(text, &AUTHORIZATION, |found| {
            format!("{}{HIDDEN}", &found[1])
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

    #[test]
    fn credentials_in_urls_and_headers_are_hidden() {
        let token = ["ghp", "_", &"a1".repeat(18)].concat();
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
        ] {
            assert_eq!(redact(text), told);
        }
        let told = redact(&format!("remote: bad token {token}")).into_owned();
        assert!(!told.contains(&token), "{told}");
        assert!(told.contains("ghp_"), "{told}");
    }
}
