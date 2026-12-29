#[derive(Clone, Copy, Debug)]
pub(crate) struct FrontMatter<'a> {
    pub(crate) raw: &'a str,
    pub(crate) value: &'a str,
    pub(crate) explicit_language: &'a str,
    pub(crate) start_delimiter: &'a str,
    pub(crate) end_delimiter: &'a str,
}

const DELIMITER: usize = 3;

pub(crate) fn find(text: &str) -> Option<FrontMatter<'_>> {
    let start_delimiter = text.get(..DELIMITER)?;
    if !matches!(start_delimiter, "---" | "+++") {
        return None;
    }
    let first_line = text.find('\n')?;
    let explicit_language = text
        .get(DELIMITER..first_line)?
        .trim_matches(crate::text::is_js_space);
    let after = text.get(first_line..)?;
    let is_yaml = start_delimiter == "---" && matches!(explicit_language, "" | "yaml");
    let found = after
        .find(&format!("\n{start_delimiter}"))
        .or_else(|| after.find("\n...").filter(|_| is_yaml))?;
    let last_line = first_line + found;
    let end = last_line + 1 + DELIMITER;
    Some(FrontMatter {
        raw: text.get(..end)?,
        value: text.get(first_line + 1..last_line).unwrap_or_default(),
        explicit_language,
        start_delimiter,
        end_delimiter: text.get(last_line + 1..end)?,
    })
}

impl FrontMatter<'_> {
    pub(crate) fn is_yaml(&self) -> bool {
        self.start_delimiter == "---" && matches!(self.explicit_language, "" | "yaml")
            || self.explicit_language == "yaml"
    }

    pub(crate) fn is_known(&self) -> bool {
        matches!(self.explicit_language, "" | "yaml" | "toml")
    }

    pub(crate) fn blanked(&self, text: &str) -> String {
        let spaces = self
            .raw
            .bytes()
            .map(|byte| if byte == b'\n' { '\n' } else { ' ' });
        let mut out: String = spaces.collect();
        out.push_str(text.get(self.raw.len()..).unwrap_or_default());
        out
    }
}
