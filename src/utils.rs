//! File helpers and format detection.

use crate::error::e_println;
use crate::output::{StagedOutput, at};
use bio::io::gff::GffType;
use bio::io::{fasta, fastq, gff};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::{fs, io};

pub(crate) fn require_inputs(paths: &[PathBuf]) -> io::Result<()> {
    if paths.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "No input files",
        ));
    }
    Ok(())
}

// Open before constructing a parser so missing and inaccessible files retain
// their OS error kind instead of being wrapped in a generic parser error.
pub(crate) fn open_input(path: &Path) -> io::Result<File> {
    if !path.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Not a regular file",
        ));
    }
    File::open(path)
}

pub(crate) fn fastq_error(e: fastq::ReadError) -> io::Error {
    match e {
        fastq::ReadError::Io(source) | fastq::ReadError::Open { source, .. } => source,
        other => io::Error::new(io::ErrorKind::InvalidData, other),
    }
}

pub(crate) fn csv_error(e: csv::Error) -> io::Error {
    match e.kind() {
        csv::ErrorKind::Io(source) => io::Error::new(source.kind(), e),
        _ => io::Error::new(io::ErrorKind::InvalidData, e),
    }
}

/// Enumeration of supported bioinformatics file types
/// Used for file type detection and handling
pub enum FileType {
    Fasta,   // FASTA sequence files (.fa, .fasta)
    Fastq,   // FASTQ sequence files (.fq, .fastq)
    Gff,     // GFF annotation files (.gff, .gff3)
    Unknown, // Unrecognized file format
}

impl FileType {
    /// Infers the biological file type based on the file extension.
    ///
    /// # Arguments
    /// * `path` - PathBuf pointing to the file to analyze
    ///
    /// # Returns
    /// * `FileType` enum representing the detected file type
    #[allow(
        clippy::ptr_arg,
        reason = "preserve the original public function signature"
    )]
    pub fn infer_file_type(path: &PathBuf) -> FileType {
        path.extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| match ext.to_lowercase().as_str() {
                "fa" | "fasta" | "pep" => FileType::Fasta, // DNA/protein sequence files
                "gff" | "gff3" => FileType::Gff,           // Gene feature format
                "fq" | "fastq" => FileType::Fastq,         // Sequence with quality scores
                _ => FileType::Unknown,
            })
            .unwrap_or(FileType::Unknown)
    }
}

/// Multiple format file writer based on the `bio` crate.
/// Provides a unified interface for writing different bioinformatics file formats.
pub struct MultiFormatWriter<G: Write = File> {
    pub fa: fasta::Writer<File>, // For writing FASTA format files
    pub fq: fastq::Writer<File>, // For writing FASTQ format files
    pub gff: gff::Writer<G>,     // For writing GFF/GTF format files
}

impl MultiFormatWriter {
    /// Creates a new live output, not a staged file. The caller is responsible
    /// for checking writes and flushing the selected writer.
    ///
    /// # Arguments
    /// * `path` - PathBuf indicating where to create the output file
    ///
    /// # Returns
    /// * `io::Result<Self>` - The writer instance or an IO error
    pub fn new(path: &PathBuf) -> io::Result<Self> {
        // This low-level API returns a live file. Make it visible only once
        // every handle has been acquired successfully.
        let temp = crate::output::new_temp(path)?;
        let clone = || temp.as_file().try_clone().map_err(|e| at(path, e));
        let writer = Self::from_file(clone()?, clone()?).map_err(|e| at(path, e))?;
        temp.persist_noclobber(path)
            .map_err(|e| at(path, e.error))?;
        Ok(writer)
    }
}

impl<G: Write> MultiFormatWriter<G> {
    pub(crate) fn from_file(file: File, gff: G) -> io::Result<Self> {
        Ok(Self {
            fa: fasta::Writer::new(file.try_clone()?),
            gff: gff::Writer::new(gff, GffType::GFF3), // Default to GFF3 format
            fq: fastq::Writer::new(file),
        })
    }
}

/// Determines file type based on file extension
///
/// # Arguments
/// * `file` - Path to the file to analyze
///
/// # Returns
/// * The format name, or a boxed `io::Error` (`InvalidInput`) for a missing,
///   non-UTF-8 or unsupported extension. This checks the path, not file contents.
pub fn try_file_type_ext(file: &Path) -> Result<String, Box<dyn std::error::Error>> {
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "Missing, non-UTF-8 or unknown extension: {}",
                file.display()
            ),
        )
    };
    let ext = file
        .extension()
        .and_then(|s| s.to_str())
        .ok_or_else(invalid)?;
    match ext {
        "fasta" | "fa" => Ok("fasta".to_string()), // FASTA sequence files
        "fastq" | "fq" => Ok("fastq".to_string()), // FASTQ sequence files
        "gff" | "gtf" => Ok("gff".to_string()),    // Gene annotation files
        "bed" => Ok("bed".to_string()),            // Browser Extensible Data format
        "sam" => Ok("sam".to_string()),            // Sequence Alignment/Map format
        "bam" => Ok("bam".to_string()),            // Binary version of SAM
        _ => Err(invalid().into()),
    }
}

/// Determines the biological sequence type by analyzing its content
///
/// Uses a heuristic approach to check if the sequence conforms to DNA, RNA, or protein alphabets.
/// In case of ambiguity, prioritizes DNA > RNA > Protein classification.
///
/// # Arguments
/// * `seq` - Byte slice containing the sequence to analyze
///
/// # Returns
/// * `String` - The determined sequence type ("DNA", "RNA", "Protein", or "Unknown")
pub fn try_seq_type_seq(seq: &[u8]) -> String {
    if seq.is_empty() {
        let _ = writeln!(io::stderr().lock(), "Empty sequence");
    }

    // Track validity flags for each sequence type
    let (mut is_dna, mut is_rna, mut is_protein) = (true, true, true);

    for &c in seq {
        let c_upper = c.to_ascii_uppercase();
        let mut valid_in_any = false;

        // Check DNA validity - valid chars are A, T, C, G, N
        if is_dna {
            // N is commonly used as a placeholder for unknown nucleotides
            if matches!(c_upper, b'A' | b'T' | b'C' | b'G' | b'N') {
                valid_in_any = true;
            } else {
                is_dna = false;
            }
        }

        // Check RNA validity - valid chars are A, U, C, G
        if is_rna {
            if matches!(c_upper, b'A' | b'U' | b'C' | b'G') {
                valid_in_any = true;
            } else {
                is_rna = false;
            }
        }

        // Check Protein validity - standard amino acid codes
        if is_protein {
            if matches!(
                c_upper,
                b'A' | b'R'
                    | b'N'
                    | b'D'
                    | b'C'
                    | b'E'
                    | b'Q'
                    | b'G'
                    | b'H'
                    | b'I'
                    | b'L'
                    | b'K'
                    | b'M'
                    | b'F'
                    | b'P'
                    | b'S'
                    | b'T'
                    | b'W'
                    | b'Y'
                    | b'V'
                    | b'B'
                    | b'J'
                    | b'O'
                    | b'U'
                    | b'X'
                    | b'Z'
            ) {
                valid_in_any = true;
            } else {
                is_protein = false;
            }
        }

        // Early exit if invalid character
        if !valid_in_any {
            let _ = writeln!(io::stderr().lock(), "Invalid character: {}", c as char);
        }

        // Optimization: Early exit if only one type remains valid
        if only_one_true(is_dna, is_rna, is_protein) {
            break;
        }
    }

    // Determine result by priority: DNA > RNA > Protein
    // If sequence could be multiple types (e.g., is_dna && is_protein),
    // we classify as the highest priority type
    if is_dna {
        "DNA".into()
    } else if is_rna {
        "RNA".into()
    } else if is_protein {
        "Protein".into()
    } else {
        "Unknown sequence type".into()
    }
}

/// Utility function that returns true only if exactly one of the three boolean parameters is true
///
/// # Arguments
/// * `a`, `b`, `c` - Three boolean values to check
///
/// # Returns
/// * `bool` - True if exactly one parameter is true, false otherwise
fn only_one_true(a: bool, b: bool, c: bool) -> bool {
    (a as u8 + b as u8 + c as u8) == 1
}

/// Writes string content to a file at the specified path
///
/// # Arguments
/// * `path` - Path where the file should be written
/// * `content` - String content to write to the file
pub fn write_file<P: AsRef<Path>>(path: P, content: &str) {
    if let Err(e) = try_write_file(path, content) {
        e_println("FILE", &e.to_string());
    }
}

/// Write a new file without replacing any existing directory entry.
pub fn try_write_file<P: AsRef<Path>>(path: P, content: &str) -> io::Result<()> {
    StagedOutput::write(path.as_ref(), |file| file.write_all(content.as_bytes()))?.publish()
}

/// Determines if a path represents a directory
///
/// This function uses heuristics based on file extension to guess if the path
/// is meant to be a directory rather than actually checking the filesystem.
///
/// # Arguments
/// * `path` - PathBuf to analyze
///
/// # Returns
/// * `bool` - True if the path likely represents a directory, false otherwise
#[allow(
    clippy::ptr_arg,
    reason = "preserve the original public function signature"
)]
pub fn is_directory_path(path: &PathBuf) -> bool {
    path.extension().is_none_or(|ext| ext.is_empty())
}

/// Creates an empty file and ensures its parent directories exist
///
/// # Arguments
/// * `path` - Path where the file should be created
pub fn create_file_with_dir(path: &Path) {
    if let Err(e) = try_create_file_with_dir(path) {
        e_println("FILE", &e.to_string());
    }
}

/// Create parent directories and a new empty file, never truncating a file.
pub fn try_create_file_with_dir(path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| at(parent, e))?;
    }
    File::create_new(path).map(|_| ()).map_err(|e| at(path, e))
}
