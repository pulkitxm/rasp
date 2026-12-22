pub(super) const STEP: i32 = 2;
pub(super) const WRAP: i32 = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Levels(Vec<i32>);

impl Levels {
    pub fn one(level: i32) -> Self {
        Self(vec![level])
    }

    pub fn with(mut self, level: i32) -> Self {
        if let Err(at) = self.0.binary_search(&level) {
            self.0.insert(at, level);
        }
        self
    }

    pub fn union(self, other: &Self) -> Self {
        other.0.iter().fold(self, |all, level| all.with(*level))
    }

    pub fn plus(&self, step: i32) -> Self {
        Self(self.0.iter().map(|level| level + step).collect())
    }

    pub fn min(&self) -> i32 {
        self.0.first().copied().unwrap_or_default()
    }

    pub fn max(&self) -> i32 {
        self.0.last().copied().unwrap_or_default()
    }

    pub fn has(&self, column: i32) -> bool {
        self.0.binary_search(&column).is_ok()
    }

    pub fn is_open(&self) -> bool {
        self.0.len() > 1
    }

    pub fn body(&self) -> Self {
        let body = self.plus(STEP);
        if self.is_open() {
            let wrapped = body.min() + WRAP;
            body.with(wrapped)
        } else {
            body
        }
    }

    pub fn describe(&self) -> String {
        let all: Vec<String> = self.0.iter().map(ToString::to_string).collect();
        all.join(" or ")
    }
}
