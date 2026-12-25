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

#[allow(dead_code)]
pub fn becomes(options: &str, name: &str, code: &str, wanted: &str) {
    let config = format!("BasedOnStyle: LLVM\n{options}");
    let result = formatted(&config, name, code, Limits::default());
    assert_eq!(
        result.map_err(|failure| failure.to_string()),
        Ok(wanted.to_owned()),
        "{code}"
    );
}

#[allow(dead_code)]
pub fn stays(options: &str, code: &str) {
    becomes(options, "x.cpp", code, code);
}
