use std::fs::{File, OpenOptions};
use std::io::{Error, Read as _, Result, Seek as _, Write as _};
use std::path::Path;

pub(crate) fn overwrite(path: &Path, text: &str) -> Result<()> {
    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    let mut before = Vec::new();
    _ = file.read_to_end(&mut before)?;
    let (head, tail) = text.as_bytes().split_at(before.len().min(text.len()));
    if let Err(error) = file.write_all(tail) {
        file.set_len(length(&before)?)?;
        return Err(error);
    }
    replace_from_start(&mut file, head, text.as_bytes()).map_err(|error| {
        match replace_from_start(&mut file, &before, &before) {
            Ok(()) => error,
            Err(_) => Error::other(format!("{error}, and its text could not be put back")),
        }
    })
}

fn replace_from_start(file: &mut File, bytes: &[u8], whole: &[u8]) -> Result<()> {
    file.rewind()?;
    file.write_all(bytes)?;
    file.set_len(length(whole)?)
}

fn length(bytes: &[u8]) -> Result<u64> {
    u64::try_from(bytes.len()).map_err(Error::other)
}

#[cfg(test)]
mod tests {
    use super::overwrite;

    #[test]
    fn longer_shorter_and_equal_texts_replace_the_whole_file() {
        let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
        let path = dir.path().join("a.txt");
        for (before, after) in [
            ("short\n", "a much longer text\n"),
            ("a much longer text\n", "short\n"),
            ("same\n", "size\n"),
            ("", "text\n"),
            ("text\n", ""),
        ] {
            std::fs::write(&path, before)
                .and_then(|()| overwrite(&path, after))
                .unwrap_or_else(|error| panic!("{error}"));
            let written = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{error}"));
            assert_eq!(written, after, "{before:?} became {written:?}");
        }
    }
}
