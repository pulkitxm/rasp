const NEAR: f64 = 0.85;
pub(super) const MAX_KNOWN: usize = 500;
const MAX_QUESTIONS: usize = 100;

#[derive(Debug, Default)]
pub(super) struct Names {
    asked: usize,
}

impl Names {
    pub(super) fn near<'n>(
        &mut self,
        name: &str,
        known: impl IntoIterator<Item = &'n str>,
    ) -> String {
        let known: Vec<&str> = known.into_iter().take(MAX_KNOWN + 1).collect();
        self.asked += 1;
        if self.asked > MAX_QUESTIONS || known.len() > MAX_KNOWN {
            return String::new();
        }
        known
            .into_iter()
            .filter(|known| *known != name && known.len() <= 2 * name.len() + 2)
            .map(|known| (strsim::jaro_winkler(name, known), known))
            .filter(|(score, _)| *score > NEAR)
            .max_by(|a, b| a.0.total_cmp(&b.0).then_with(|| b.1.cmp(a.1)))
            .map_or_else(String::new, |(_, known)| {
                format!(". Did you mean `{known}`?")
            })
    }
}
