//! Shared no-clobber policy. Preflight gives early diagnostics; publication
//! must still refuse a destination created while we were writing.
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use tempfile::{NamedTempFile, TempPath};

pub(crate) fn at(path: &Path, error: io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

pub(crate) fn check_new(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err(io::Error::new(
            ErrorKind::AlreadyExists,
            format!("Refusing to overwrite {}", path.display()),
        )),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(at(path, e)),
    }
}

/// Check the entire batch before creating the directory or any output.
pub(crate) fn plan_outputs(dir: &Path, inputs: &[PathBuf]) -> io::Result<Vec<PathBuf>> {
    let mut seen = HashSet::new();
    let mut outputs = Vec::with_capacity(inputs.len());
    for input in inputs {
        let name = input.file_name().ok_or_else(|| {
            io::Error::new(
                ErrorKind::InvalidInput,
                format!("Missing filename: {}", input.display()),
            )
        })?;
        let path = dir.join(name);
        #[cfg(any(windows, target_os = "macos"))]
        let key = name.to_string_lossy().to_lowercase();
        #[cfg(not(any(windows, target_os = "macos")))]
        let key = name;
        if !seen.insert(key) {
            return Err(io::Error::new(
                ErrorKind::AlreadyExists,
                format!("Duplicate output: {}", path.display()),
            ));
        }
        check_new(&path)?;
        outputs.push(path);
    }
    Ok(outputs)
}

pub(crate) fn new_temp(path: &Path) -> io::Result<NamedTempFile> {
    check_new(path)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    NamedTempFile::new_in(parent).map_err(|e| at(path, e))
}

pub(crate) struct StagedOutput {
    temp: TempPath,
    destination: PathBuf,
}

impl StagedOutput {
    /// Buffered producers must flush their own buffers before returning.
    pub(crate) fn write(
        path: &Path,
        produce: impl FnOnce(&mut File) -> io::Result<()>,
    ) -> io::Result<Self> {
        let mut temp = new_temp(path)?;
        produce(temp.as_file_mut()).map_err(|e| at(path, e))?;
        temp.flush().map_err(|e| at(path, e))?;
        temp.as_file().sync_all().map_err(|e| at(path, e))?;
        Ok(Self {
            temp: temp.into_temp_path(),
            destination: path.to_path_buf(),
        })
    }

    pub(crate) fn publish(self) -> io::Result<()> {
        self.temp
            .persist_noclobber(&self.destination)
            .map_err(|e| at(&self.destination, e.error))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destination_created_after_preflight_wins() {
        let dir = tempfile::tempdir_in(concat!(env!("CARGO_MANIFEST_DIR"), "/target")).unwrap();
        let output = dir.path().join("target.txt");
        let staged = StagedOutput::write(&output, |f| f.write_all(b"01 staged")).unwrap();
        assert!(!output.exists());
        fs::write(&output, b"02 other writer").unwrap();
        assert!(staged.publish().is_err());
        assert_eq!(fs::read(output).unwrap(), b"02 other writer");
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    }
}
