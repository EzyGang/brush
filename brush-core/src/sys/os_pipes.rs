//! Anonymous pipes backed by the operating system.

use std::io::{Seek as _, Write as _};

use crate::openfiles::OpenFile;

pub(crate) use std::io::{PipeReader, PipeWriter, pipe};

/// Opens a file to read `contents` from.
///
/// This never waits for a reader. Contents that fit in every pipe go through
/// one. Longer contents go to a temporary file, which only this handle and its
/// duplicates can reach and which the system deletes with the last of them. A
/// thread that writes to a pipe instead would stay behind for as long as any
/// process holds the read end without reading from it.
///
/// # Arguments
///
/// * `contents` - What the file reads as.
pub(crate) fn open_with_contents(contents: &[u8]) -> std::io::Result<OpenFile> {
    // Every pipe holds this much: it's the default size on Windows, and one page
    // is the least that Linux gives a pipe once a user has too many.
    if contents.len() <= 4096 {
        let (reader, mut writer) = pipe()?;
        writer.write_all(contents)?;
        return Ok(reader.into());
    }

    let mut file = tempfile::tempfile()?;
    file.write_all(contents)?;
    file.rewind()?;
    Ok(file.into())
}

#[cfg(test)]
#[allow(clippy::panic_in_result_fn, reason = "assertions in a fallible test")]
mod tests {
    use std::io::Read as _;

    use super::*;

    #[test]
    fn contents_of_any_size_read_back_without_a_waiting_reader() -> std::io::Result<()> {
        for size in [0, 1, 4096, 4097, 3_000_000] {
            let contents: Vec<u8> = (b'a'..=b'z').cycle().take(size).collect();

            let mut read = vec![];
            open_with_contents(&contents)?.read_to_end(&mut read)?;

            assert!(read == contents, "{size} bytes should read back unchanged");
        }
        Ok(())
    }
}
