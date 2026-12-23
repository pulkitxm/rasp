use crate::lint::checkstyle::project::Options;

#[expect(
    clippy::unused_peekable,
    reason = "the iterator is passed on as peekable"
)]
pub(crate) fn list(
    options: &mut Options<'_>,
    name: &'static str,
    default: &'static str,
) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut letters = options.text(name, default).chars().peekable();
    while let Some(letter) = letters.next() {
        let letter = match letter {
            ',' => {
                words.push(String::new());
                continue;
            }
            '\\' => letters.next().unwrap_or(letter),
            _ => letter,
        };
        if let Some(word) = words.last_mut() {
            word.push(letter);
        }
    }
    let words = words.iter().map(|word| word.trim());
    words
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}
