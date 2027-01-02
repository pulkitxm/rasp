use biome_analyze::context::RuleContext;
use biome_analyze::{Ast, Rule, RuleDiagnostic, RuleSource, declare_lint_rule};
use biome_aria_metadata::{is_valid_country, is_valid_language, is_valid_script};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_html_syntax::T;
use biome_html_syntax::element_ext::AnyHtmlTagElement;
use biome_rowan::TextRange;
use biome_rule_options::use_valid_lang::UseValidLangOptions;

declare_lint_rule! {
    /// Require a supported language tag on the `<html>` element.
    ///
    /// For static values, the rule accepts a language code such as `en`, optionally followed by a
    /// script or region (`zh-Hant` or `en-GB`), or by both (`zh-Hant-TW`). A code of three letters
    /// is accepted for a language that has none of two letters, such as `haw`. The names of
    /// variants and extensions are not checked. Dynamic values are not evaluated.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```html,expect_diagnostic
    /// <html lang="lorem" />
    /// ```
    ///
    /// ```html,expect_diagnostic
    /// <html lang="eng" />
    /// ```
    ///
    /// ```html,expect_diagnostic
    /// <html lang="en-GB-typo" />
    /// ```
    ///
    /// ### Valid
    ///
    /// ```html
    /// <html lang="en-GB" />
    /// ```
    pub UseValidLang {
        version: "2.4.0",
        name: "useValidLang",
        language: "html",
        sources: &[RuleSource::EslintJsxA11y("lang").inspired()],
        recommended: true,
        severity: Severity::Error,
    }
}

enum InvalidKind {
    Language,
    Country,
    Script,
    Value,
}

pub struct UseValidLangState {
    invalid_kind: InvalidKind,
    attribute_range: TextRange,
}

impl Rule for UseValidLang {
    type Query = Ast<AnyHtmlTagElement>;
    type State = UseValidLangState;
    type Signals = Option<Self::State>;
    type Options = UseValidLangOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let node = ctx.query();

        if node.tag_name_kind().is_none_or(|tag| tag != T![html]) {
            return None;
        }

        let attribute = node.find_attribute_or_vue_binding("lang")?;
        let attribute_static_value = attribute.as_static_value()?;
        let attribute_text = attribute_static_value.text();
        if attribute_text.trim().is_empty() {
            return None;
        }
        Some(UseValidLangState {
            attribute_range: attribute_static_value.range(),
            invalid_kind: fault(attribute_text)?,
        })
    }

    fn diagnostic(_ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let mut diagnostic = RuleDiagnostic::new(
            rule_category!(),
            state.attribute_range,
            markup! {
                "Provide a valid value for the "<Emphasis>"lang"</Emphasis>" attribute."
            },
        )
        .note(markup! {
            "Screen readers use the language to choose how to pronounce the text. An invalid value can make them read the content with the wrong voice."
        });
        diagnostic = match state.invalid_kind {
            InvalidKind::Language => {
                let languages = biome_aria_metadata::languages();
                let languages = if languages.len() > 15 {
                    &languages[..15]
                } else {
                    languages
                };

                diagnostic.footer_list("Some of valid languages:", languages)
            }
            InvalidKind::Country => {
                let countries = biome_aria_metadata::countries();
                let countries = if countries.len() > 15 {
                    &countries[..15]
                } else {
                    countries
                };

                diagnostic.footer_list("Some of valid countries:", countries)
            }
            InvalidKind::Script => {
                let scripts = biome_aria_metadata::scripts();
                let scripts = if scripts.len() > 15 {
                    &scripts[..15]
                } else {
                    scripts
                };

                diagnostic.footer_list("Some of valid scripts:", scripts)
            }
            InvalidKind::Value => diagnostic.note(markup! {
                "Use a valid language tag, for example "<Emphasis>"en"</Emphasis>" or "<Emphasis>"en-US"</Emphasis>"."
            }),
        };
        Some(diagnostic)
    }
}

const MORE_LANGUAGES: [&str; 40] = [
    "ae", "ak", "av", "bm", "bs", "ce", "ch", "cr", "cu", "cv", "dv", "ee", "ff", "ho", "hz", "ig",
    "jw", "kg", "ki", "kj", "kr", "kv", "kw", "lb", "lg", "lu", "mh", "nd", "ng", "nr", "nv", "ny",
    "oj", "os", "pi", "sc", "se", "ty", "ve", "za",
];

const HAS_TWO_LETTERS: [&str; 204] = [
    "aar", "abk", "afr", "aka", "alb", "amh", "ara", "arg", "arm", "asm", "ava", "ave", "aym",
    "aze", "bak", "bam", "baq", "bel", "ben", "bis", "bod", "bos", "bre", "bul", "bur", "cat",
    "ces", "cha", "che", "chi", "chu", "chv", "cor", "cos", "cre", "cym", "cze", "dan", "deu",
    "div", "dut", "dzo", "ell", "eng", "epo", "est", "eus", "ewe", "fao", "fas", "fij", "fin",
    "fra", "fre", "fry", "ful", "geo", "ger", "gla", "gle", "glg", "glv", "gre", "grn", "guj",
    "hat", "hau", "hbs", "heb", "her", "hin", "hmo", "hrv", "hun", "hye", "ibo", "ice", "ido",
    "iii", "iku", "ile", "ina", "ind", "ipk", "isl", "ita", "jav", "jpn", "kal", "kan", "kas",
    "kat", "kau", "kaz", "khm", "kik", "kin", "kir", "kom", "kon", "kor", "kua", "kur", "lao",
    "lat", "lav", "lim", "lin", "lit", "ltz", "lub", "lug", "mac", "mah", "mal", "mao", "mar",
    "may", "mkd", "mlg", "mlt", "mon", "mri", "msa", "mya", "nau", "nav", "nbl", "nde", "ndo",
    "nep", "nld", "nno", "nob", "nor", "nya", "oci", "oji", "ori", "orm", "oss", "pan", "per",
    "pli", "pol", "por", "pus", "que", "roh", "ron", "rum", "run", "rus", "sag", "san", "sin",
    "slk", "slo", "slv", "sme", "smo", "sna", "snd", "som", "sot", "spa", "sqi", "srd", "srp",
    "ssw", "sun", "swa", "swe", "tah", "tam", "tat", "tel", "tgk", "tgl", "tha", "tib", "tir",
    "ton", "tsn", "tso", "tuk", "tur", "twi", "uig", "ukr", "urd", "uzb", "ven", "vie", "vol",
    "wel", "wln", "wol", "xho", "yid", "yor", "zha", "zho", "zul",
];

const MORE_COUNTRIES: [&str; 18] = [
    "ax", "bq", "bv", "cw", "gf", "gg", "gp", "gs", "hm", "mq", "nf", "ps", "re", "ss", "sx", "tf",
    "um", "xk",
];

const MORE_SCRIPTS: [&str; 154] = [
    "adlm", "afak", "aghb", "ahom", "aran", "armi", "avst", "bali", "bamu", "bass", "batk", "bhks",
    "blis", "bopo", "brah", "brai", "bugi", "buhd", "cakm", "cans", "cari", "cham", "cher", "cirt",
    "copt", "cprt", "cyrs", "dsrt", "dupl", "egyd", "egyh", "egyp", "elba", "geok", "geor", "glag",
    "goth", "gran", "hanb", "hano", "hatr", "hluw", "hmng", "hrkt", "hung", "inds", "ital", "jamo",
    "java", "jpan", "jurc", "kali", "khar", "khoj", "kitl", "kits", "knda", "kore", "kpel", "kthi",
    "lana", "latf", "latg", "leke", "lepc", "limb", "lina", "linb", "lisu", "loma", "lyci", "lydi",
    "mahj", "mand", "mani", "marc", "maya", "mend", "merc", "mero", "modi", "mong", "moon", "mroo",
    "mtei", "mult", "narb", "nbat", "newa", "nkgb", "nkoo", "nshu", "ogam", "olck", "orkh", "osge",
    "osma", "palm", "pauc", "perm", "phag", "phli", "phlp", "phlv", "phnx", "piqd", "plrd", "prti",
    "qaaa", "qabx", "rjng", "roro", "runr", "samr", "sara", "sarb", "saur", "sgnw", "shaw", "shrd",
    "sidd", "sind", "sora", "sund", "sylo", "syrc", "syre", "syrj", "syrn", "tagb", "takr", "tale",
    "talu", "tang", "tavt", "teng", "tfng", "tglg", "thaa", "tirh", "ugar", "vaii", "visp", "wara",
    "wole", "xpeo", "xsux", "yiii", "zinh", "zmth", "zsye", "zsym", "zxxx", "zzzz",
];

fn fault(tag: &str) -> Option<InvalidKind> {
    let tag = tag.to_ascii_lowercase();
    let is_letters = |part: &str| part.bytes().all(|byte| byte.is_ascii_alphabetic());
    let mut parts = tag.split('-').peekable();
    let language = parts.next().unwrap_or_default();
    if matches!(language, "x" | "i") && parts.peek().is_some() {
        return None;
    }
    let is_known = match language.len() {
        2 => is_valid_language(language) || MORE_LANGUAGES.contains(&language),
        3 => is_letters(language) && !HAS_TWO_LETTERS.contains(&language),
        _ => false,
    };
    if !is_known {
        return Some(InvalidKind::Language);
    }
    while parts
        .next_if(|part| part.len() == 3 && is_letters(part))
        .is_some()
    {}
    if let Some(script) = parts.next_if(|part| part.len() == 4 && is_letters(part))
        && !is_valid_script(&with_capital(script))
        && !MORE_SCRIPTS.contains(&script)
    {
        return Some(InvalidKind::Script);
    }
    if let Some(country) = parts.next_if(|part| part.len() == 2 && is_letters(part))
        && !is_valid_country(&country.to_ascii_uppercase())
        && !MORE_COUNTRIES.contains(&country)
    {
        return Some(InvalidKind::Country);
    }
    _ = parts.next_if(|part| part.len() == 3 && part.bytes().all(|byte| byte.is_ascii_digit()));
    for part in parts {
        let starts_with_digit = part.starts_with(|first: char| first.is_ascii_digit());
        match part.len() {
            1 => return None,
            4 if starts_with_digit => {}
            5..=8 => {}
            _ => return Some(InvalidKind::Value),
        }
    }
    None
}

fn with_capital(script: &str) -> String {
    let (first, rest) = script.split_at(1);
    format!("{}{rest}", first.to_ascii_uppercase())
}
