use crate::Error;

pub fn format(_text: &str) -> Result<String, Error> {
    Err(Error {
        line: 1,
        column: 1,
        message: "not supported yet".to_owned(),
    })
}
