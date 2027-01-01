use crate::error::{e_println, ok_println};
use crate::output::{StagedOutput, at};
use crate::utils::{open_input, require_inputs};
#[cfg(test)]
use std::fs::File;
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

/// Handles conversion and combining operations for files.
pub struct ConvertCombine;

impl ConvertCombine {
    /// Calls [`Self::try_combine_all`], printing success to stdout or errors to stderr.
    #[deprecated(since = "0.3.0", note = "use try_combine_all to handle errors")]
    pub fn combine_all(paths: Vec<PathBuf>, output: PathBuf) {
        match Self::try_combine_all(paths, output) {
            Ok(()) => ok_println("MERGE_COMPLETE", ""),
            Err(e) => e_println("PROCESS_ERROR", &e.to_string()),
        }
    }

    /// Concatenate regular files in the supplied order, without separators.
    /// The destination must be new and its parent directory must exist.
    pub fn try_combine_all(paths: Vec<PathBuf>, output: PathBuf) -> io::Result<()> {
        require_inputs(&paths)?;
        StagedOutput::write(&output, |file| {
            copy_inputs(
                &paths,
                open_input,
                BufWriter::with_capacity(128 * 1024, file),
            )
        })?
        .publish()
    }
}

fn copy_inputs<R: Read>(
    paths: &[PathBuf],
    open: impl Fn(&Path) -> io::Result<R>,
    mut writer: impl Write,
) -> io::Result<()> {
    for path in paths {
        let mut input = open(path).map_err(|e| at(path, e))?;
        io::copy(&mut input, &mut writer).map_err(|e| at(path, e))?;
    }
    writer.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct BrokenReader;

    impl Read for BrokenReader {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("read failed"))
        }
    }

    struct BrokenWriter<'a> {
        file: &'a mut File,
        fail_on_flush: bool,
    }

    impl Write for BrokenWriter<'_> {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            if self.fail_on_flush {
                self.file.write(data)
            } else {
                Err(io::Error::other("write failed"))
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::other("flush failed"))
        }
    }

    #[test]
    fn read_write_and_final_flush_errors_discard_staged_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("out");
        let inputs = [PathBuf::from("01.txt")];
        for failure in ["read failed", "write failed", "flush failed"] {
            let result = StagedOutput::write(&output, |file| {
                let text = &b"01 ordinary text"[..];
                if failure == "read failed" {
                    copy_inputs(&inputs, |_| Ok(text.chain(BrokenReader)), file)
                } else {
                    let writer = BrokenWriter {
                        file,
                        fail_on_flush: failure == "flush failed",
                    };
                    copy_inputs(&inputs, |_| Ok(text), BufWriter::with_capacity(4, writer))
                }
            })
            .and_then(StagedOutput::publish);
            assert!(result.unwrap_err().to_string().contains(failure));
            assert_eq!(dir.path().read_dir().unwrap().count(), 0);
        }
    }
}
