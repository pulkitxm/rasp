use rasp_cfamily::budget::Limits;
use rasp_cfamily::safe::{Failure, format};
use rasp_cfamily::tool::Outcome;

pub fn formatted(config: &str, name: &str, code: &str, limits: Limits) -> Result<String, Failure> {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(".clang-format"), config).unwrap();
    match format(&dir.path().join(name), code, limits)? {
        Outcome::Formatted(text) => Ok(text),
        Outcome::Ignored => panic!("ignored"),
    }
}
