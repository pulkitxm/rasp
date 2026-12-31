use std::collections::HashMap;

use anyhow::{Result, bail};

use crate::i18n::config::{Generate, Pathname};

pub(super) fn check(options: &Generate, locales: &[String]) -> Result<()> {
    let known = |setting: &str, locale: &String| {
        if !locales.contains(locale) {
            bail!("`{setting}` in [i18n.generate] names {locale}, which no locale file has");
        }
        Ok(())
    };
    for locale in options.prefixes.keys() {
        known("prefixes", locale)?;
    }
    for domain in &options.domains {
        for locale in std::iter::once(&domain.default_locale).chain(&domain.locales) {
            known("domains", locale)?;
        }
    }
    for (route, shown) in &options.pathnames {
        is_a_path(route)?;
        match shown {
            Pathname::Same(path) => fits(route, path)?,
            Pathname::Translated(paths) => {
                for (locale, path) in paths {
                    known("pathnames", locale)?;
                    fits(route, path)?;
                }
            }
        }
    }
    locales
        .iter()
        .try_for_each(|locale| are_apart(options, locale))
}

fn is_a_path(path: &str) -> Result<()> {
    if !path.starts_with('/') {
        bail!("`pathnames` in [i18n.generate] has {path}, and a path starts with /");
    }
    Ok(())
}

fn fits(route: &str, path: &str) -> Result<()> {
    is_a_path(path)?;
    if params(route) != params(path) {
        bail!("`pathnames` in [i18n.generate] shows {route} as {path}, which has other [params]");
    }
    Ok(())
}

fn params(path: &str) -> Vec<&str> {
    let mut found: Vec<&str> = path
        .split('[')
        .skip(1)
        .filter_map(|rest| Some(rest.split_once(']')?.0))
        .collect();
    found.sort_unstable();
    found
}

fn are_apart(options: &Generate, locale: &str) -> Result<()> {
    let mut seen: HashMap<String, &str> = HashMap::new();
    for (route, shown) in &options.pathnames {
        let path = match shown {
            Pathname::Same(path) => path,
            Pathname::Translated(paths) => paths.get(locale).unwrap_or(route),
        };
        if let Some(other) = seen.insert(shape(path), route) {
            bail!(
                "`pathnames` in [i18n.generate] gives {other} and {route} the same address in {locale}: {path}"
            );
        }
    }
    Ok(())
}

fn shape(path: &str) -> String {
    let mut shape = String::new();
    let mut is_name = false;
    for each in path.chars() {
        if each == ']' {
            is_name = false;
        }
        if !is_name || each == '.' {
            shape.push(each);
        }
        if each == '[' {
            is_name = true;
        }
    }
    shape
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checked(text: &str) -> String {
        let options: Generate = toml::from_str(text).unwrap();
        let locales = ["en".to_owned(), "de".to_owned()];
        check(&options, &locales).map_or_else(|error| error.to_string(), |()| String::new())
    }

    #[test]
    fn fitting_paths_and_domains_pass() {
        let text = "[pathnames]\n\"/\" = \"/\"\n\"/about\" = { de = \"/ueber\" }\n\"/shop/[id]\" = { de = \"/laden/[id]\" }\n\"/docs/[[...rest]]\" = { de = \"/hilfe/[[...rest]]\" }\n\n[[domains]]\ndomain = \"example.de\"\ndefault-locale = \"de\"\nlocales = [\"de\"]\n";
        assert_eq!(checked(text), "");
    }

    #[test]
    fn mistakes_are_named() {
        for (text, wanted) in [
            (
                "\"/a\" = { fr = \"/b\" }",
                "names fr, which no locale file has",
            ),
            ("\"/a\" = { de = \"b\" }", "has b, and a path starts with /"),
            ("\"a\" = \"/a\"", "has a, and a path starts with /"),
            (
                "\"/a/[id]\" = { de = \"/b/[name]\" }",
                "shows /a/[id] as /b/[name], which has other [params]",
            ),
            (
                "\"/a/[id]\" = { de = \"/b/[...id]\" }",
                "which has other [params]",
            ),
            (
                "\"/a/[id]\" = { de = \"/c/[id]\" }\n\"/b/[no]\" = { de = \"/c/[no]\" }",
                "gives /a/[id] and /b/[no] the same address in de: /c/[no]",
            ),
        ] {
            let error = checked(&format!("[pathnames]\n{text}\n"));
            assert!(error.contains(wanted), "{text}: {error}");
        }
        let domain = "[[domains]]\ndomain = \"x.fr\"\ndefault-locale = \"fr\"\nlocales = []\n";
        assert!(checked(domain).contains("`domains` in [i18n.generate] names fr"));
    }
}
