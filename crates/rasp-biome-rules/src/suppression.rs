use biome_analyze::{AnalyzerSuppression, Suppression, to_analyzer_suppressions};
use biome_rowan::TextRange;
use biome_suppression::{SuppressionDiagnostic, SuppressionKind, parse_suppression_comment};

pub struct CommentSuppression;

impl Suppression for CommentSuppression {
    type Diagnostic = SuppressionDiagnostic;

    fn parse_comment<'a>(
        &self,
        text: &'a str,
        range: TextRange,
    ) -> Vec<Result<AnalyzerSuppression<'a>, Self::Diagnostic>> {
        let mut result = Vec::new();
        for suppression in parse_suppression_comment(text) {
            match suppression {
                Ok(suppression) => result.extend(
                    to_analyzer_suppressions(suppression, range)
                        .into_iter()
                        .map(Ok),
                ),
                Err(error) => result.push(Err(error)),
            }
        }
        result
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Silenced {
    Everything,
    Rules(Vec<&'static str>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    NextLine,
    File,
    Start,
    End,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ignore {
    pub reach: Reach,
    pub named: &'static str,
    pub silenced: Silenced,
}

pub fn ignores(comment: &str) -> Vec<Ignore> {
    let is_comment = ["//", "/*"].iter().any(|start| comment.starts_with(start));
    if !is_comment || !comment.contains("iome") {
        return Vec::new();
    }
    let mut ignores = Vec::new();
    for suppression in parse_suppression_comment(comment).flatten() {
        let reach = match suppression.kind {
            SuppressionKind::Classic => Reach::NextLine,
            SuppressionKind::All => Reach::File,
            SuppressionKind::RangeStart => Reach::Start,
            SuppressionKind::RangeEnd => Reach::End,
        };
        for (category, _, instance) in &suppression.categories {
            let named = category.name();
            let silenced = match named.strip_prefix("lint") {
                Some("") => Silenced::Everything,
                Some(rule) if instance.is_none() => {
                    Silenced::Rules(rules_for(rule.trim_start_matches('/')))
                }
                _ => continue,
            };
            ignores.push(Ignore {
                reach,
                named,
                silenced,
            });
        }
    }
    ignores
}

fn rules_for(of_biome: &str) -> Vec<&'static str> {
    crate::TABLE
        .lines()
        .filter(|line| {
            line.strip_prefix(of_biome)
                .is_some_and(|rest| rest.starts_with([' ', '/']))
        })
        .flat_map(|line| line.split(' ').skip(1))
        .filter_map(|word| word.strip_prefix(['=', '<', '>', '~']))
        .collect()
}
