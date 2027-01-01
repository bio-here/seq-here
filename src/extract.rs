use crate::error::e_println;
use crate::output::{StagedOutput, at, check_new, plan_outputs};
use crate::utils::{FileType, csv_error, fastq_error, open_input, require_inputs};
use bio::io::gff::GffType;
use bio::io::{fasta, fastq, gff};
use rayon::iter::ParallelIterator;
use rayon::iter::{IndexedParallelIterator, IntoParallelRefIterator};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::{fs, io};

/// Extract specific segments from biological sequence files
pub struct ExtractSegment;

impl ExtractSegment {
    /// Calls [`Self::try_extract_id`] and reports errors to stderr.
    #[deprecated(since = "0.3.0", note = "use try_extract_id to handle errors")]
    pub fn extract_id(
        paths: Vec<PathBuf>,
        id: String,
        output: PathBuf,
        start: Option<usize>,
        end: Option<usize>,
    ) {
        if let Err(e) = Self::try_extract_id(paths, id, output, start, end) {
            e_println("EXTRACT", &e.to_string());
        }
    }

    /// Extract sequences that match a single ID
    ///
    /// # Arguments
    /// * `paths` - Input sequence files (FASTA, FASTQ, GFF)
    /// * `id` - Sequence identifier to extract
    /// * `output` - Output file path
    /// * `start` - Optional start position (0-based) for the extracted segment
    /// * `end` - Optional end position (0-based, exclusive) for the extracted segment
    ///
    /// Inputs must share one supported format. Matches are written in input
    /// path and record order to a new file.
    /// Mixed or unknown formats return `InvalidInput`. Existing output is never replaced.
    ///
    /// For GFF3, each file ends at a standalone `##FASTA` line. Empty lines and
    /// lines starting with `#` are skipped. Every other line must have nine
    /// tab-separated columns and parse as one record, even if not selected.
    /// Matching uses the first decoded `ID` value, truncated at whitespace,
    /// `|` or `;` and then lowercased. Selected lines are copied verbatim,
    /// including LF or CRLF. A missing final newline is supplied as LF.
    /// An initial UTF-8 BOM is skipped per file. Bare CR is rejected.
    ///
    /// Only FASTA uses the range. Invalid ranges skip the affected record
    /// with a non-fatal warning on stderr. No matches is not an error.
    pub fn try_extract_id(
        paths: Vec<PathBuf>,
        id: String,
        output: PathBuf,
        start: Option<usize>,
        end: Option<usize>,
    ) -> io::Result<()> {
        let id_set = vec![Self::normalize_id(&id)].into_iter().collect();
        Self::process_files(&paths, &id_set, &output, start, end)
    }

    /// Calls [`Self::try_extract_id_files`] and reports errors to stderr.
    #[deprecated(since = "0.3.0", note = "use try_extract_id_files to handle errors")]
    pub fn extract_id_files(
        paths: Vec<PathBuf>,
        id_file: PathBuf,
        output: PathBuf,
        start: Option<usize>,
        end: Option<usize>,
    ) {
        if let Err(e) = Self::try_extract_id_files(paths, id_file, output, start, end) {
            e_println("EXTRACT", &e.to_string());
        }
    }

    /// Extract sequences matching IDs from a file
    ///
    /// # Arguments
    /// * `paths` - Input sequence files (FASTA, FASTQ, GFF)
    /// * `id_file` - File containing IDs to extract (one per line)
    /// * `output` - Output file path
    /// * `start` - Optional start position (0-based) for the extracted segment
    /// * `end` - Optional end position (0-based, exclusive) for the extracted segment
    ///
    /// The ID list must be UTF-8. Blank lines are ignored.
    /// Inputs must share one supported format. Matches are written in input
    /// path and record order to a new file.
    /// Mixed or unknown formats return `InvalidInput`. Existing output is never replaced.
    ///
    /// For GFF3, each file ends at a standalone `##FASTA` line. Empty lines and
    /// lines starting with `#` are skipped. Every other line must have nine
    /// tab-separated columns and parse as one record, even if not selected.
    /// Matching uses the first decoded `ID` value, truncated at whitespace,
    /// `|` or `;` and then lowercased. Selected lines are copied verbatim,
    /// including LF or CRLF. A missing final newline is supplied as LF.
    /// An initial UTF-8 BOM is skipped per file. Bare CR is rejected.
    ///
    /// Only FASTA uses the range. Invalid ranges skip the affected record
    /// with a non-fatal warning on stderr. No matches is not an error.
    pub fn try_extract_id_files(
        paths: Vec<PathBuf>,
        id_file: PathBuf,
        output: PathBuf,
        start: Option<usize>,
        end: Option<usize>,
    ) -> io::Result<()> {
        let id_set = Self::load_id_set(&id_file).map_err(|e| at(&id_file, e))?;
        Self::process_files(&paths, &id_set, &output, start, end)
    }

    fn process_files(
        paths: &[PathBuf],
        id_set: &HashSet<String>,
        output: &Path,
        start: Option<usize>,
        end: Option<usize>,
    ) -> io::Result<()> {
        require_inputs(paths)?;
        // Report an existing destination first, without staging invalid input.
        check_new(output)?;
        let input_type = |path: &PathBuf| match FileType::infer_file_type(path) {
            FileType::Unknown => Err(at(
                path,
                io::Error::new(io::ErrorKind::InvalidInput, "Unsupported format"),
            )),
            format => Ok(format),
        };
        let format = input_type(&paths[0])?;
        for path in &paths[1..] {
            if input_type(path)? != format {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "mixed input formats: {} and {}; use a separate output for each format",
                        paths[0].display(),
                        path.display()
                    ),
                ));
            }
        }

        StagedOutput::write(output, |file| {
            Self::write_records(format, paths, id_set, start, end, file)
        })?
        .publish()
    }

    fn write_records(
        format: FileType,
        paths: &[PathBuf],
        ids: &HashSet<String>,
        start: Option<usize>,
        end: Option<usize>,
        output: impl io::Write,
    ) -> io::Result<()> {
        match format {
            FileType::Fasta => {
                let mut writer = fasta::Writer::new(output);
                for path in paths {
                    Self::process_fasta(path, ids, &mut writer, start, end)
                        .map_err(|e| at(path, e))?;
                }
                writer.flush()
            }
            FileType::Fastq => {
                let mut writer = fastq::Writer::new(output);
                for path in paths {
                    Self::process_fastq(path, ids, &mut writer).map_err(|e| at(path, e))?;
                }
                writer.flush()
            }
            FileType::Gff => {
                let mut writer = io::BufWriter::new(output);
                for path in paths {
                    Self::process_gff(path, ids, &mut writer).map_err(|e| at(path, e))?;
                }
                writer.flush()
            }
            FileType::Unknown => unreachable!("input formats were checked before staging"),
        }
    }

    /// Load sequence IDs from a file into a HashSet
    fn load_id_set(path: &Path) -> io::Result<HashSet<String>> {
        let file = open_input(path)?;

        let mut set = HashSet::new();
        for line in io::BufReader::new(file).lines() {
            let raw_id = line?.trim().to_string();
            if !raw_id.is_empty() {
                set.insert(Self::normalize_id(&raw_id));
            }
        }
        Ok(set)
    }

    /// Normalize sequence identifiers for consistent matching
    ///
    /// Takes the first part before any whitespace, pipe, or semicolon
    /// and converts to lowercase for case-insensitive matching
    fn normalize_id(raw_id: &str) -> String {
        raw_id
            .split(|c: char| c.is_whitespace() || c == '|' || c == ';')
            .next()
            .unwrap_or(raw_id)
            .to_lowercase()
    }

    /// Process FASTA format files to extract matching sequences
    fn process_fasta(
        path: &Path,
        ids: &HashSet<String>,
        writer: &mut fasta::Writer<impl io::Write>,
        start: Option<usize>,
        end: Option<usize>,
    ) -> io::Result<()> {
        let reader = fasta::Reader::new(open_input(path)?);

        for record in reader.records() {
            let record = record?;

            if ids.contains(&Self::normalize_id(record.id())) {
                // Apply start and end positions if specified
                if start.is_some() || end.is_some() {
                    let start_pos = start.unwrap_or(0);
                    let end_pos = end.unwrap_or(record.seq().len());

                    // Validate positions
                    if start_pos >= record.seq().len() {
                        e_println(
                            "RANGE-ERROR",
                            &format!(
                                "Start position {} out of range for sequence {} (length {})",
                                start_pos,
                                record.id(),
                                record.seq().len()
                            ),
                        );
                        continue;
                    }

                    if end_pos > record.seq().len() {
                        e_println(
                            "RANGE-ERROR",
                            &format!(
                                "End position {} out of range for sequence {} (length {})",
                                end_pos,
                                record.id(),
                                record.seq().len()
                            ),
                        );
                        continue;
                    }

                    if start_pos >= end_pos {
                        e_println(
                            "RANGE-ERROR",
                            &format!(
                                "Invalid range: start ({}) must be less than end ({})",
                                start_pos, end_pos
                            ),
                        );
                        continue;
                    }

                    // Create a new record with the extracted segment
                    let segment_seq = record.seq()[start_pos..end_pos].to_vec();
                    let description = match record.desc() {
                        Some(desc) => Some(format!("{} segment:{}..{}", desc, start_pos, end_pos)),
                        None => Some(format!("segment:{}..{}", start_pos, end_pos)),
                    };
                    // The upstream constructor assumes valid UTF-8.
                    std::str::from_utf8(&segment_seq)
                        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                    let segment_record = fasta::Record::with_attrs(
                        record.id(),
                        description.as_deref(),
                        &segment_seq,
                    );

                    writer.write_record(&segment_record)?;
                } else {
                    // Write the complete record if no positions specified
                    writer.write_record(&record)?;
                }
            }
        }
        Ok(())
    }

    /// Batch complete feature lines so the GFF parser is built once per batch.
    fn process_gff(path: &Path, ids: &HashSet<String>, writer: &mut impl Write) -> io::Result<()> {
        const BATCH_BYTES: usize = 64 * 1024;
        let mut input = io::BufReader::new(open_input(path)?);
        // A file-level BOM must not hide a directive or become part of a joined row.
        if input.fill_buf()?.starts_with(b"\xEF\xBB\xBF") {
            input.consume(3);
        }
        let mut batch = Vec::with_capacity(BATCH_BYTES);
        loop {
            let start = batch.len();
            if input.read_until(b'\n', &mut batch)? == 0 {
                break;
            }
            let raw = &batch[start..];
            let line = raw
                .strip_suffix(b"\r\n")
                .or_else(|| raw.strip_suffix(b"\n"))
                .unwrap_or(raw);
            // Reject bare CR before skipping comments: a CR-only file starting
            // with a comment could otherwise disappear without an error.
            if line.contains(&b'\r') {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "expected LF or CRLF in GFF input",
                ));
            }
            if line == b"##FASTA" {
                batch.truncate(start);
                break;
            }
            if line.is_empty() || line.starts_with(b"#") {
                batch.truncate(start);
                continue;
            }
            if line.split(|&b| b == b'\t').count() != 9 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "expected nine tab-separated GFF columns on one line",
                ));
            }
            if !raw.ends_with(b"\n") {
                batch.push(b'\n');
            }
            if batch.len() >= BATCH_BYTES {
                Self::write_gff_batch(&batch, ids, writer)?;
                batch.clear();
            }
        }
        Self::write_gff_batch(&batch, ids, writer)
    }

    fn write_gff_batch(
        batch: &[u8],
        ids: &HashSet<String>,
        writer: &mut impl Write,
    ) -> io::Result<()> {
        if batch.is_empty() {
            return Ok(());
        }
        // A quoted field can consume a newline and still parse at EOF. Give the
        // parser one extra row so that even a swallowed final newline is visible.
        const GUARD: &[u8] = b"0\t1\t2\t1\t1\t.\t.\t.\tNote=0\n";
        let mut reader = gff::Reader::new(batch.chain(GUARD), GffType::GFF3);
        let mut records = reader.records();
        let mismatch = || {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "expected exactly one GFF record per feature line",
            )
        };
        for line in batch.split_inclusive(|&b| b == b'\n') {
            let record = records.next().ok_or_else(mismatch)?.map_err(csv_error)?;
            if let Some(id) = record.attributes().get("ID") {
                if ids.contains(&Self::normalize_id(id)) {
                    writer.write_all(line)?;
                }
            }
        }
        // Only the extra row should remain. Never select or write it.
        records.next().ok_or_else(mismatch)?.map_err(csv_error)?;
        if records.next().transpose().map_err(csv_error)?.is_some() {
            return Err(mismatch());
        }
        Ok(())
    }

    /// Process FASTQ format files to extract matching sequences
    fn process_fastq(
        path: &Path,
        ids: &HashSet<String>,
        writer: &mut fastq::Writer<impl io::Write>,
    ) -> io::Result<()> {
        let reader = fastq::Reader::new(open_input(path)?);

        for record in reader.records() {
            let record = record.map_err(fastq_error)?;

            if ids.contains(&Self::normalize_id(record.id())) {
                writer.write_record(&record)?;
            }
        }
        Ok(())
    }
}

/// Extract and explain annotated sequence features
pub struct ExtractExplain;

impl ExtractExplain {
    /// Calls [`Self::try_extract`] and reports errors to stderr.
    #[deprecated(since = "0.3.0", note = "use try_extract to handle errors")]
    pub fn extract(
        seq_files: Vec<PathBuf>,
        anno_files: Vec<PathBuf>,
        output: PathBuf,
        feature_types: Option<Vec<String>>,
    ) {
        if let Err(e) = Self::try_extract(seq_files, anno_files, output, feature_types) {
            e_println("EXTRACT", &e.to_string());
        }
    }

    /// Extract annotated features from sequences
    ///
    /// # Arguments
    /// * `seq_files` - FASTA files containing sequences
    /// * `anno_files` - GFF files containing annotations
    /// * `output` - Output directory for extracted features
    /// * `feature_types` - Optional set of feature types to extract (e.g., "CDS", "gene")
    ///
    /// Stage the batch before publishing. A late conflict can leave earlier
    /// completed files in the output directory. Annotation input is GFF3.
    /// Annotations missing a matching sequence in a FASTA file are skipped
    /// with a non-fatal warning on stderr. Invalid feature ranges return errors.
    pub fn try_extract(
        seq_files: Vec<PathBuf>,
        anno_files: Vec<PathBuf>,
        output: PathBuf,
        feature_types: Option<Vec<String>>,
    ) -> io::Result<()> {
        let outputs = plan_outputs(&output, &seq_files)?;
        require_inputs(&seq_files)?;
        require_inputs(&anno_files)?;
        fs::create_dir_all(&output).map_err(|e| at(&output, e))?;

        // Stage every file before publishing any of them. Never remove a
        // published name on a later conflict: it may already belong to someone else.
        let staged = seq_files
            .par_iter()
            .zip(outputs.par_iter())
            .map(|(seq_path, path)| {
                let seq_data = Self::load_sequences(seq_path).map_err(|e| at(seq_path, e))?;
                let annotations = anno_files
                    .par_iter()
                    .map(|anno_path| {
                        let anns =
                            Self::load_annotations(anno_path).map_err(|e| at(anno_path, e))?;
                        Ok(if let Some(types) = &feature_types {
                            anns.into_iter()
                                .filter(|ann| {
                                    types
                                        .iter()
                                        .any(|t| t.eq_ignore_ascii_case(ann.feature_type()))
                                })
                                .collect::<Vec<_>>()
                        } else {
                            anns
                        })
                    })
                    .collect::<io::Result<Vec<_>>>()?
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>();

                StagedOutput::write(path, |file| {
                    Self::generate_annotated_file(&seq_data, &annotations, file)
                })
            })
            .collect::<io::Result<Vec<_>>>()?;
        for file in staged {
            file.publish()?;
        }
        Ok(())
    }

    /// Load sequence data into memory (suitable for small to medium files)
    ///
    /// Returns a map of sequence IDs to FASTA records
    fn load_sequences(path: &Path) -> io::Result<HashMap<String, fasta::Record>> {
        let reader = fasta::Reader::new(open_input(path)?);
        let mut seq_map = HashMap::new();
        for record in reader.records() {
            let record = record?;
            seq_map.insert(record.id().to_string(), record);
        }
        Ok(seq_map)
    }

    /// Load GFF annotations
    ///
    /// Returns a vector of GFF records
    fn load_annotations(path: &Path) -> io::Result<Vec<gff::Record>> {
        let mut reader = gff::Reader::new(open_input(path)?, GffType::GFF3);
        reader.records().map(|r| r.map_err(csv_error)).collect()
    }

    /// Generate annotated sequence files
    ///
    /// Extracts sequence segments based on annotations and writes to output file
    fn generate_annotated_file(
        seq_data: &HashMap<String, fasta::Record>,
        annotations: &[gff::Record],
        output: &mut File,
    ) -> io::Result<()> {
        let mut writer = fasta::Writer::new(output);

        // Generate feature sequences for each annotation
        for ann in annotations {
            let seq_id = ann.seqname();
            let Some(seq) = seq_data.get(seq_id) else {
                e_println("ANN-SKIP", &format!("Sequence not found: {}", seq_id));
                continue;
            };

            // Extract sequence for the annotated region
            let feature_seq = Self::extract_feature(seq, ann)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;

            // Generate description
            let description = format!(
                "{}:{}-{} {}",
                ann.feature_type(),
                ann.start(),
                ann.end(),
                ann.attributes().get("ID").unwrap_or(&"unknown".to_string())
            );

            // Write new record
            std::str::from_utf8(&feature_seq)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
            let new_record = fasta::Record::with_attrs(
                ann.attributes()
                    .get("ID")
                    .unwrap_or(&ann.seqname().to_string()),
                Some(&description),
                &feature_seq,
            );
            writer.write_record(&new_record)?;
        }
        writer.flush()
    }

    /// Extract sequence segment for a feature
    ///
    /// Extracts the subsequence corresponding to the annotation coordinates
    fn extract_feature(seq: &fasta::Record, ann: &gff::Record) -> Result<Vec<u8>, String> {
        // Convert from 1-based GFF coordinates to 0-based index
        let start = ann.start().saturating_sub(1).to_owned();
        let end = ann.end().to_owned();

        // Validate coordinates
        if start >= seq.seq().len() as u64 || end > seq.seq().len() as u64 {
            return Err(format!(
                "Invalid range: {}-{} (sequence length: {})",
                ann.start(),
                ann.end(),
                seq.seq().len()
            ));
        }

        seq.seq()
            .get(start as usize..end as usize)
            .map(<[u8]>::to_vec)
            .ok_or_else(|| format!("Invalid range: {}-{}", ann.start(), ann.end()))
    }
}

#[cfg(test)]
mod tests {
    use super::{ExtractSegment, FileType, StagedOutput};
    use std::collections::HashSet;
    use std::fs::{self, File};
    use std::io::{self, ErrorKind, Write};

    struct FaultWriter<'a> {
        file: &'a mut File,
        remaining: usize,
        fail_flush: bool,
    }

    impl Write for FaultWriter<'_> {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if self.remaining == 0 {
                return Err(io::Error::new(
                    ErrorKind::BrokenPipe,
                    "injected write error",
                ));
            }
            let n = self.file.write(&buf[..buf.len().min(self.remaining)])?;
            self.remaining -= n;
            Ok(n)
        }

        fn flush(&mut self) -> io::Result<()> {
            // Fail only once: a later successful flush must not hide this error.
            if std::mem::take(&mut self.fail_flush) {
                return Err(io::Error::other("injected flush error"));
            }
            self.file.flush()
        }
    }

    fn assert_stage_failure(limit: usize, fail_flush: bool, expected: ErrorKind) {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("input.txt");
        let out_dir = dir.path().join("out");
        fs::create_dir(&out_dir).unwrap();
        let output = out_dir.join("result.txt");
        let ids = HashSet::from([String::from("item")]);

        for (format, text) in [
            (FileType::Fasta, ">item\n0123\n"),
            (FileType::Fastq, "@item\n0123\n+\n!!!!\n"),
            (FileType::Gff, "row\t.\tlabel\t1\t2\t.\t.\t.\tID=item\n"),
        ] {
            fs::write(&input, text).unwrap();
            let result = StagedOutput::write(&output, |file| {
                let sink = FaultWriter {
                    file,
                    remaining: limit,
                    fail_flush,
                };
                let paths = std::slice::from_ref(&input);
                let result = ExtractSegment::write_records(format, paths, &ids, None, None, sink);
                assert!(file.metadata()?.len() > 0, "{format:?}");
                result
            })
            .and_then(StagedOutput::publish);
            assert_eq!(result.unwrap_err().kind(), expected, "{format:?}");
            assert!(!output.exists(), "{format:?}");
            assert_eq!(out_dir.read_dir().unwrap().count(), 0, "{format:?}");
        }
    }

    #[test]
    fn error_after_short_write_discards_staged_output() {
        assert_stage_failure(2, false, ErrorKind::BrokenPipe);
    }

    #[test]
    fn flush_only_error_discards_staged_output() {
        assert_stage_failure(usize::MAX, true, ErrorKind::Other);
    }

    #[test]
    fn gff_flush_reports_write_zero() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("1.gff3");
        fs::write(&input, b"01\t1\t2\t1\t1\t.\t.\t.\tID=1\n").unwrap();
        let ids = HashSet::from([String::from("1")]);
        let mut storage = [0u8; 2];
        let result = ExtractSegment::write_records(
            FileType::Gff,
            &[input],
            &ids,
            None,
            None,
            &mut storage[..],
        );
        assert_eq!(result.unwrap_err().kind(), ErrorKind::WriteZero);
        assert_eq!(&storage, b"01");
    }
}
