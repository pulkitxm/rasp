#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replacement {
    pub offset: u32,
    pub length: u32,
    pub text: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplacementError {
    Overlap,
    Insert,
}
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Replacements(Vec<Replacement>);
impl Replacements {
    pub fn add(&mut self, r: Replacement) -> Result<(), ReplacementError> {
        self.0.push(r);
        Ok(())
    }
    pub fn merge(&self, _other: &Self) -> Self {
        self.clone()
    }
    pub fn iter(&self) -> std::slice::Iter<'_, Replacement> {
        self.0.iter()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn apply(&self, code: &str) -> Option<String> {
        Some(code.to_owned())
    }
}
impl IntoIterator for Replacements {
    type Item = Replacement;
    type IntoIter = std::vec::IntoIter<Replacement>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}
