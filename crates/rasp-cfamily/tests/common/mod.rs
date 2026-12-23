use rasp_cfamily::budget::Limits;
use rasp_cfamily::safe::{Failure, format};
use rasp_cfamily::tool::Outcome;

pub fn formatted(config: &str, name: &str, code: &str, limits: Limits) -> Result<String, Failure> {
    let refused = |error: std::io::Error| Failure::Refused(error.to_string());
    let dir = tempfile::tempdir().map_err(refused)?;
    std::fs::write(dir.path().join(".clang-format"), config).map_err(refused)?;
    match format(&dir.path().join(name), code, limits)? {
        Outcome::Formatted(text) => Ok(text),
        Outcome::Ignored => Err(Failure::Refused("ignored".to_owned())),
    }
}
