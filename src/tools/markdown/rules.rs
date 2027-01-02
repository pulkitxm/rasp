use std::ops::Range;

use schemars::JsonSchema;
use serde::Deserialize;

use super::page::Page;
use super::remarks::Switches;
use super::{code, emphasis, headings, html, lines, links, lists, names, options, tables};
use crate::diagnostic::Severity;
use crate::tools::setting::Setting;

#[derive(Debug)]
pub(crate) struct Rule {
    pub(crate) id: &'static str,
    pub(crate) names: &'static [&'static str],
    pub(super) tags: &'static [&'static str],
    pub(super) about: &'static str,
}

impl Rule {
    pub(super) fn is_called(&self, name: &str) -> bool {
        self.id.eq_ignore_ascii_case(name)
            || self.names.iter().any(|own| own.eq_ignore_ascii_case(name))
    }

    pub(crate) fn is_meant_by(&self, name: &str) -> bool {
        self.is_called(name) || self.tags.iter().any(|tag| tag.eq_ignore_ascii_case(name))
    }
}

pub(crate) const REPORT_WHAT_FMT_WRITES: [&str; 5] = ["MD004", "MD009", "MD013", "MD030", "MD049"];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Set(u64);

impl Set {
    fn bit(rule: usize) -> u64 {
        let rule = u32::try_from(rule).ok();
        rule.and_then(|rule| 1_u64.checked_shl(rule))
            .unwrap_or_default()
    }

    pub(super) fn has(self, rule: usize) -> bool {
        self.0 & Self::bit(rule) != 0
    }

    pub(super) fn set(&mut self, rule: usize, is_on: bool) {
        if is_on {
            self.0 |= Self::bit(rule);
        } else {
            self.0 &= !Self::bit(rule);
        }
    }

    pub(super) const fn or(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub(super) const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Problem {
    pub(super) rule: usize,
    pub(super) line: usize,
    pub(super) column: usize,
    pub(super) end_column: usize,
    pub(super) detail: String,
}

pub(super) struct Out<'p> {
    page: &'p Page<'p>,
    switches: &'p Switches,
    rule: usize,
    problems: Vec<Problem>,
}

impl<'p> Out<'p> {
    pub(super) const fn new(page: &'p Page<'p>, switches: &'p Switches) -> Self {
        Self {
            page,
            switches,
            rule: 0,
            problems: Vec::new(),
        }
    }

    pub(super) fn into_problems(mut self) -> Vec<Problem> {
        self.problems
            .sort_by_key(|problem| (problem.line, problem.rule, problem.column));
        self.problems
    }

    pub(super) fn line(&mut self, line: usize, detail: impl Into<String>) {
        let text = self.page.written(line);
        let start = text.len().saturating_sub(text.trim_start().len());
        self.span(line, start..text.trim_end().len().max(start), detail);
    }

    pub(super) fn span(&mut self, line: usize, span: Range<usize>, detail: impl Into<String>) {
        let in_file = line.saturating_add(self.page.front.len());
        if !self.switches.has(self.rule, in_file) {
            return;
        }
        let text = self.page.written(line);
        let column = |byte: usize| {
            let before = text.get(..byte).unwrap_or(text);
            before.chars().count().saturating_add(1)
        };
        let (column, end_column) = (column(span.start), column(span.end));
        self.problems.push(Problem {
            rule: self.rule,
            line: in_file,
            column,
            end_column: end_column.max(column),
            detail: detail.into(),
        });
    }
}

macro_rules! rules {
    ($($field:ident: $options:ty = $id:literal, [$($name:literal),*], [$($tag:literal),*],
        $about:literal, $module:ident::$check:ident;)*) => {
        #[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
        #[serde(default, deny_unknown_fields, rename_all = "UPPERCASE")]
        pub(crate) struct Rules {
            $($field: Setting<$options>,)*
        }

        pub(crate) const IDS: &[&str] = &[$(concat!("markdown/", $id),)*];

        pub(crate) const RULES: &[Rule] = &[$(Rule {
            id: $id,
            names: &[$($name),*],
            tags: &[$($tag),*],
            about: $about,
        },)*];

        impl Rules {
            pub(super) fn levels(&self) -> Vec<Option<Severity>> {
                vec![$(self.$field.level,)*]
            }

            pub(super) fn read(&mut self, id: &str, value: serde_json::Value) {
                match id {
                    $($id => self.$field.options = serde_json::from_value(value).unwrap_or_default(),)*
                    _ => {}
                }
            }

            pub(super) fn run(&self, page: &Page<'_>, on: Set, out: &mut Out<'_>) {
                for (rule, known) in RULES.iter().enumerate() {
                    if on.has(rule) {
                        out.rule = rule;
                        match known.id {
                            $($id => $module::$check(page, &self.$field.options, out),)*
                            _ => {}
                        }
                    }
                }
            }
        }
    };
}

rules! {
    md001: options::Title = "MD001", ["heading-increment"], ["headings"],
        "Heading levels should only increment by one level at a time", headings::md001;
    md003: options::HeadingStyle = "MD003", ["heading-style"], ["headings"],
        "Heading style", headings::md003;
    md004: options::BulletStyle = "MD004", ["ul-style"], ["bullet", "ul"],
        "Unordered list style", lists::md004;
    md005: options::NoOptions = "MD005", ["list-indent"], ["bullet", "ul", "indentation"],
        "Inconsistent indentation for list items at the same level", lists::md005;
    md007: options::BulletIndent = "MD007", ["ul-indent"], ["bullet", "ul", "indentation"],
        "Unordered list indentation", lists::md007;
    md009: options::TrailingSpaces = "MD009", ["no-trailing-spaces"], ["whitespace"],
        "Trailing spaces", lines::md009;
    md010: options::HardTabs = "MD010", ["no-hard-tabs"], ["whitespace", "hard_tab"],
        "Hard tabs", lines::md010;
    md011: options::NoOptions = "MD011", ["no-reversed-links"], ["links"],
        "Reversed link syntax", links::md011;
    md012: options::MultipleBlanks = "MD012", ["no-multiple-blanks"], ["whitespace", "blank_lines"],
        "Multiple consecutive blank lines", lines::md012;
    md013: options::LongLines = "MD013", ["line-length"], ["line_length"],
        "Line length", lines::md013;
    md014: options::NoOptions = "MD014", ["commands-show-output"], ["code"],
        "Dollar signs used before commands without showing output", code::md014;
    md018: options::NoOptions = "MD018", ["no-missing-space-atx"], ["headings", "atx", "spaces"],
        "No space after hash on atx style heading", headings::md018;
    md019: options::NoOptions = "MD019", ["no-multiple-space-atx"], ["headings", "atx", "spaces"],
        "Multiple spaces after hash on atx style heading", headings::md019;
    md020: options::NoOptions = "MD020", ["no-missing-space-closed-atx"], ["headings", "atx_closed", "spaces"],
        "No space inside hashes on closed atx style heading", headings::md020;
    md021: options::NoOptions = "MD021", ["no-multiple-space-closed-atx"], ["headings", "atx_closed", "spaces"],
        "Multiple spaces inside hashes on closed atx style heading", headings::md021;
    md022: options::HeadingBlanks = "MD022", ["blanks-around-headings"], ["headings", "blank_lines"],
        "Headings should be surrounded by blank lines", headings::md022;
    md023: options::NoOptions = "MD023", ["heading-start-left"], ["headings", "spaces"],
        "Headings must start at the beginning of the line", headings::md023;
    md024: options::DuplicateHeading = "MD024", ["no-duplicate-heading"], ["headings"],
        "Multiple headings with the same content", headings::md024;
    md025: options::SingleTitle = "MD025", ["single-title", "single-h1"], ["headings"],
        "Multiple top-level headings in the same document", headings::md025;
    md026: options::HeadingPunctuation = "MD026", ["no-trailing-punctuation"], ["headings"],
        "Trailing punctuation in heading", headings::md026;
    md027: options::ListItems = "MD027", ["no-multiple-space-blockquote"], ["blockquote", "whitespace", "indentation"],
        "Multiple spaces after blockquote symbol", lines::md027;
    md028: options::NoOptions = "MD028", ["no-blanks-blockquote"], ["blockquote", "whitespace"],
        "Blank line inside blockquote", lines::md028;
    md029: options::NumberStyle = "MD029", ["ol-prefix"], ["ol"],
        "Ordered list item prefix", lists::md029;
    md030: options::MarkerSpace = "MD030", ["list-marker-space"], ["ol", "ul", "whitespace"],
        "Spaces after list markers", lists::md030;
    md031: options::ListItems = "MD031", ["blanks-around-fences"], ["code", "blank_lines"],
        "Fenced code blocks should be surrounded by blank lines", code::md031;
    md032: options::NoOptions = "MD032", ["blanks-around-lists"], ["bullet", "ul", "ol", "blank_lines"],
        "Lists should be surrounded by blank lines", lists::md032;
    md033: options::InlineHtml = "MD033", ["no-inline-html"], ["html"],
        "Inline HTML", html::md033;
    md034: options::NoOptions = "MD034", ["no-bare-urls"], ["links", "url"],
        "Bare URL used", links::md034;
    md035: options::RuleStyle = "MD035", ["hr-style"], ["hr"],
        "Horizontal rule style", lines::md035;
    md036: options::EmphasisHeading = "MD036", ["no-emphasis-as-heading"], ["headings", "emphasis"],
        "Emphasis used instead of a heading", emphasis::md036;
    md037: options::NoOptions = "MD037", ["no-space-in-emphasis"], ["whitespace", "emphasis"],
        "Spaces inside emphasis markers", emphasis::md037;
    md038: options::NoOptions = "MD038", ["no-space-in-code"], ["whitespace", "code"],
        "Spaces inside code span elements", code::md038;
    md039: options::NoOptions = "MD039", ["no-space-in-links"], ["whitespace", "links"],
        "Spaces inside link text", links::md039;
    md040: options::CodeLanguage = "MD040", ["fenced-code-language"], ["code", "language"],
        "Fenced code blocks should have a language specified", code::md040;
    md041: options::FirstHeading = "MD041", ["first-line-heading", "first-line-h1"], ["headings"],
        "First line in a file should be a top-level heading", headings::md041;
    md042: options::NoOptions = "MD042", ["no-empty-links"], ["links"],
        "No empty links", links::md042;
    md043: options::RequiredHeadings = "MD043", ["required-headings"], ["headings"],
        "Required heading structure", headings::md043;
    md044: options::ProperNames = "MD044", ["proper-names"], ["spelling"],
        "Proper names should have the correct capitalization", names::md044;
    md045: options::NoOptions = "MD045", ["no-alt-text"], ["accessibility", "images"],
        "Images should have alternate text (alt text)", links::md045;
    md046: options::CodeStyle = "MD046", ["code-block-style"], ["code"],
        "Code block style", code::md046;
    md047: options::NoOptions = "MD047", ["single-trailing-newline"], ["blank_lines"],
        "Files should end with a single newline character", lines::md047;
    md048: options::FenceStyle = "MD048", ["code-fence-style"], ["code"],
        "Code fence style", code::md048;
    md049: options::EmphasisStyle = "MD049", ["emphasis-style"], ["emphasis"],
        "Emphasis style", emphasis::md049;
    md050: options::EmphasisStyle = "MD050", ["strong-style"], ["emphasis"],
        "Strong style", emphasis::md050;
    md051: options::LinkFragments = "MD051", ["link-fragments"], ["links"],
        "Link fragments should be valid", links::md051;
    md052: options::DefinedReferences = "MD052", ["reference-links-images"], ["images", "links"],
        "Reference links and images should use a label that is defined", links::md052;
    md053: options::NeededDefinitions = "MD053", ["link-image-reference-definitions"], ["images", "links"],
        "Link and image reference definitions should be needed", links::md053;
    md054: options::LinkStyle = "MD054", ["link-image-style"], ["images", "links"],
        "Link and image style", links::md054;
    md055: options::PipeStyle = "MD055", ["table-pipe-style"], ["table"],
        "Table pipe style", tables::md055;
    md056: options::NoOptions = "MD056", ["table-column-count"], ["table"],
        "Table column count", tables::md056;
    md058: options::NoOptions = "MD058", ["blanks-around-tables"], ["table"],
        "Tables should be surrounded by blank lines", tables::md058;
    md059: options::DescriptiveText = "MD059", ["descriptive-link-text"], ["accessibility", "links"],
        "Link text should be descriptive", links::md059;
    md060: options::ColumnStyle = "MD060", ["table-column-style"], ["table"],
        "Table column style", tables::md060;
}
