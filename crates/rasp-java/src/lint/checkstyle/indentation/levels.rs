#[derive(Debug, Clone, Copy)]
pub(crate) struct Steps {
    pub basic: i32,
    pub brace: i32,
    pub case: i32,
    pub throws: i32,
    pub wrap: i32,
    pub array: i32,
    pub strict: bool,
}

impl Steps {
    pub(crate) const GOOGLE: Self = Self {
        basic: 2,
        brace: 2,
        case: 2,
        throws: 4,
        wrap: 4,
        array: 2,
        strict: false,
    };
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Levels(Vec<i32>);

impl Levels {
    pub(super) fn one(level: i32) -> Self {
        Self(vec![level])
    }

    pub(super) fn with(mut self, level: i32) -> Self {
        if let Err(at) = self.0.binary_search(&level) {
            self.0.insert(at, level);
        }
        self
    }

    pub(super) fn union(self, other: &Self) -> Self {
        other.0.iter().fold(self, |all, level| all.with(*level))
    }

    pub(super) fn plus(&self, step: i32) -> Self {
        Self(self.0.iter().map(|level| level + step).collect())
    }

    pub(super) fn min(&self) -> i32 {
        self.0.first().copied().unwrap_or_default()
    }

    pub(super) fn max(&self) -> i32 {
        self.0.last().copied().unwrap_or_default()
    }

    pub(super) fn has(&self, column: i32) -> bool {
        self.0.binary_search(&column).is_ok()
    }

    pub(super) const fn is_open(&self) -> bool {
        self.0.len() > 1
    }

    pub(super) fn body(&self, by: Steps) -> Self {
        let body = self.plus(by.basic);
        if self.is_open() {
            let wrapped = body.min() + by.wrap;
            body.with(wrapped)
        } else {
            body
        }
    }

    pub(super) fn describe(&self) -> String {
        let all: Vec<String> = self.0.iter().map(ToString::to_string).collect();
        all.join(" or ")
    }
}
