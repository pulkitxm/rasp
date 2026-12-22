use crate::config::Value;
use crate::cop::Cx;

const TYPES: &[&str] = &["%", "%i", "%I", "%q", "%Q", "%r", "%s", "%w", "%W", "%x"];

#[must_use]
pub fn preferred_delimiters(cx: &Cx<'_>, literal_type: &str) -> Option<(char, char)> {
    let config = cx
        .all
        .for_cop("Style/PercentLiteralDelimiters")
        .map("PreferredDelimiters")?;
    if config
        .keys()
        .any(|key| key != "default" && !TYPES.contains(&key.as_str()))
    {
        return None;
    }
    let mut delimiters = config
        .get(literal_type)
        .filter(|value| value.truthy())
        .or_else(|| config.get("default"))
        .and_then(Value::as_str)?
        .chars();
    delimiters.next().zip(delimiters.next())
}
