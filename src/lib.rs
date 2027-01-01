//! File operations for seq-here. Pass individual files in order. CLI directory
//! expansion and default merge/extraction filenames are not library behavior.
//! Use fallible operations such as [`utils::try_write_file`] to handle I/O errors.
//! The deprecated unit-returning wrappers log failures instead. A successful
//! operation may still report warnings and skip individual items on stderr.
//! The host application decides when to exit.
//!
//! # Cargo features
//!
//! `cli` is on by default. It builds the `seq-here` executable and enables
//! terminal colors and table layout. Set `default-features = false` on the
//! dependency for a library-only build. The public functions still exist:
//! diagnostics use plain text and [`info::InfoOutput::try_by_println`] prints
//! the report without table layout. This does not silence warnings or change
//! the text and CSV files. Other dependencies can re-enable `cli`.
//!
//! # Ordinary files, including recovery after a conflict
//!
//! This runnable example uses `tempfile` for an isolated directory.
//!
//! ```
//! use seq_here::{process::ConvertCombine, utils::try_write_file};
//! use std::{fs, io};
//!
//! fn main() -> io::Result<()> {
//!     let dir = tempfile::tempdir()?;
//!     let a = dir.path().join("a.txt");
//!     let b = dir.path().join("b.txt");
//!     let out = dir.path().join("joined.txt");
//!     try_write_file(&a, "first\n")?;
//!     let err = try_write_file(&a, "replacement").unwrap_err();
//!     assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
//!     try_write_file(&b, "second")?;
//!     ConvertCombine::try_combine_all(vec![a, b], out.clone())?;
//!     assert_eq!(fs::read_to_string(out)?, "first\nsecond");
//!     Ok(())
//! }
//! ```
//!
//! # Reports
//!
//! Import the traits to call their associated functions. The following uses an
//! empty file, not an empty input list. `try_by_csv` creates `info_fetch.csv`
//! in the current directory; `try_info` returns human-readable text, not CSV.
//!
//! ```
//! use seq_here::info::{InfoFetcher, InfoGff};
//! # fn main() -> std::io::Result<()> {
//! let empty = tempfile::NamedTempFile::new()?;
//! let text = InfoGff::try_info(vec![empty.path().to_owned()], vec!["gtf".into()])?;
//! assert!(text.contains("Total count : 0"));
//! # Ok(())
//! # }
//! ```
//!
//! ```no_run
//! use seq_here::info::{InfoFa, InfoOutput};
//! use seq_here::extract::{ExtractExplain, ExtractSegment};
//! # fn main() -> std::io::Result<()> {
//! InfoFa::try_by_csv(vec!["input.fa".into()], vec![])?;
//! ExtractSegment::try_extract_id(
//!     vec!["input.fa".into()], "01".into(), "selected".into(), None, None,
//! )?;
//! ExtractExplain::try_extract(
//!     vec!["input.fa".into()], vec!["labels.gff3".into()], "results".into(), None,
//! )?;
//! # Ok(())
//! # }
//! ```
//!
//! # Migrating from 0.2.0
//!
//! `ExtractSegment` now requires a single input format per output file. Mixed
//! formats return [`std::io::ErrorKind::InvalidInput`]. Pass each format
//! separately with a new destination. Matches follow file order (including
//! repeated paths) and record order. Selected GFF3 rows retain attribute key
//! order, value order, duplicates, escapes and LF or CRLF. A missing final
//! newline becomes LF. Comments and embedded FASTA are not selected.
//!
//! The multi-format writer was removed. There is no public drop-in replacement
//! for its fields. The process exit helper has also been removed. Both imports
//! below intentionally fail to compile. Use the fallible file APIs above and
//! let your application decide when to exit.
//!
//! ```compile_fail
//! use seq_here::utils::MultiFormatWriter;
//! ```
//!
//! ```compile_fail
//! use seq_here::error::e_exit;
//! ```

pub mod error;
pub mod extract;
pub mod info;
mod output;
pub mod process;
pub mod utils;
