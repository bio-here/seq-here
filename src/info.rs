//! Human reports and structured CSV. Pass files in output order, not directories.
//! Import [`InfoFetcher`] for `try_info` and [`InfoOutput`] for `try_by_*`.
use crate::error::e_println;
use crate::output::{StagedOutput, at, check_new};
use crate::utils::{self, csv_error, fastq_error, open_input};
use bio::bio_types::strand::Strand;
use bio::io::gff::GffType;
use bio::io::{fasta, fastq, gff};
#[cfg(feature = "cli")]
use comfy_table::{ContentArrangement, Table, presets::NOTHING};
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Fetch human-readable information. Built-ins return an empty string and
/// report errors on stderr from `info`; use `try_info` to distinguish errors.
pub trait InfoFetcher {
    fn info(paths: Vec<PathBuf>, args: Vec<String>) -> String;

    /// The default wraps [`Self::info`] in `Ok` for existing text-only implementations.
    /// Override this method to propagate errors. Do not call it from `info`
    /// unless you also override it without calling back into `info`.
    fn try_info(paths: Vec<PathBuf>, args: Vec<String>) -> io::Result<String> {
        Ok(Self::info(paths, args))
    }
}

/// Output to stdout or to a new file in the process working directory (CWD). The `by_*`
/// compatibility methods report errors to stderr instead of returning them.
pub trait InfoOutput: InfoFetcher {
    /// Calls [`Self::try_by_file`] and reports errors to stderr.
    #[deprecated(since = "0.3.0", note = "use try_by_file to handle errors")]
    fn by_file(paths: Vec<PathBuf>, args: Vec<String>) {
        report(Self::try_by_file(paths, args));
    }
    /// Write the human report to a new `info_fetch.txt` in the CWD.
    fn try_by_file(paths: Vec<PathBuf>, args: Vec<String>) -> io::Result<()> {
        let path = PathBuf::from("info_fetch.txt");
        check_new(&path)?;
        utils::try_write_file(path, &Self::try_info(paths, args)?)
    }
    /// Calls [`Self::try_by_println`] and reports errors to stderr.
    #[deprecated(since = "0.3.0", note = "use try_by_println to handle errors")]
    fn by_println(paths: Vec<PathBuf>, args: Vec<String>) {
        report(Self::try_by_println(paths, args));
    }
    /// Write the formatted report to stdout and flush it.
    fn try_by_println(paths: Vec<PathBuf>, args: Vec<String>) -> io::Result<()> {
        let text = Self::try_info(paths, args)?;
        #[cfg(feature = "cli")]
        let text = format_table(text);
        write_report(&text, &mut io::stdout().lock())
    }
    /// Calls [`Self::try_by_csv`] and reports errors to stderr.
    #[deprecated(since = "0.3.0", note = "use try_by_csv to handle errors")]
    fn by_csv(paths: Vec<PathBuf>, args: Vec<String>) {
        report(Self::try_by_csv(paths, args));
    }
    /// Built-ins write a new `info_fetch.csv` in the CWD. Third-party fetchers
    /// must provide their own schema; the default returns `Unsupported`.
    fn try_by_csv(_paths: Vec<PathBuf>, _args: Vec<String>) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "No CSV schema for this fetcher",
        ))
    }
}

/// Write and flush a rendered report. Plain text keeps any existing final LF.
fn write_report(text: &str, out: &mut impl Write) -> io::Result<()> {
    out.write_all(text.as_bytes())?;
    if cfg!(feature = "cli") || !text.ends_with('\n') {
        writeln!(out)?;
    }
    out.flush()
}

fn report<T: Default>(result: io::Result<T>) -> T {
    result.unwrap_or_else(|e| {
        e_println("INFO", &e.to_string());
        T::default()
    })
}

#[derive(Default)]
struct Text {
    summaries: String,
    body: String,
}

// Only the text renderer receives headings and totals. CSV streams directly
// to the staging file, without holding the whole report or parsing display text.
enum Report<'a, 'sink> {
    Text(&'a mut Text),
    Csv(&'a mut csv::Writer<&'sink mut dyn Write>),
}

impl Report<'_, '_> {
    fn begin(&mut self, path: &Path, headings: &str) {
        if let Self::Text(text) = self {
            text.body.push_str(&format!("File: {path:?} \n{headings}"));
        }
    }

    fn row(&mut self, path: &Path, fields: &[Option<&str>]) -> io::Result<()> {
        match self {
            Self::Text(text) => {
                for field in fields {
                    text.body.push_str(field.unwrap_or("None"));
                    text.body.push('\t');
                }
                text.body.push('\n');
            }
            Self::Csv(writer) => {
                let file = path.to_str().ok_or_else(|| {
                    at(
                        path,
                        io::Error::new(io::ErrorKind::InvalidInput, "CSV requires UTF-8 paths"),
                    )
                })?;
                let values = fields.iter().map(|f| f.unwrap_or_default());
                writer
                    .write_record(std::iter::once(file).chain(values))
                    .map_err(csv_error)?;
            }
        }
        Ok(())
    }

    fn total(&mut self, path: &Path, length: u64, count: u64) {
        if let Self::Text(text) = self {
            text.summaries.push_str(&format!(
                "File'{}' Total length/count : {length}/{count} \n",
                path.display()
            ));
        }
    }
}

trait BuiltIn {
    const HEADER: &'static [&'static str];
    fn collect(paths: &[PathBuf], args: &[String], out: &mut Report<'_, '_>) -> io::Result<()>;
}

impl<T: BuiltIn> InfoFetcher for T {
    fn info(paths: Vec<PathBuf>, args: Vec<String>) -> String {
        report(Self::try_info(paths, args))
    }

    fn try_info(paths: Vec<PathBuf>, args: Vec<String>) -> io::Result<String> {
        utils::require_inputs(&paths)?;
        let mut text = Text::default();
        Self::collect(&paths, &args, &mut Report::Text(&mut text))?;
        Ok(text.summaries + &text.body + "\n")
    }
}

impl<T: BuiltIn> InfoOutput for T {
    fn try_by_csv(paths: Vec<PathBuf>, args: Vec<String>) -> io::Result<()> {
        utils::require_inputs(&paths)?;
        StagedOutput::write(Path::new("info_fetch.csv"), |file| {
            write_csv(file, Self::HEADER, |out| Self::collect(&paths, &args, out))
        })?
        .publish()
    }
}

fn write_csv(
    file: &mut dyn Write,
    header: &[&str],
    collect: impl FnOnce(&mut Report<'_, '_>) -> io::Result<()>,
) -> io::Result<()> {
    let mut writer = csv::Writer::from_writer(file);
    writer.write_record(header).map_err(csv_error)?;
    collect(&mut Report::Csv(&mut writer))?;
    writer.flush()
}

/// CSV: `file,id,seq_type,description,length,gc_content` (one row per record).
/// Sequence classification may warn on stderr without failing the report.
pub struct InfoFa;
impl BuiltIn for InfoFa {
    const HEADER: &'static [&'static str] = &[
        "file",
        "id",
        "seq_type",
        "description",
        "length",
        "gc_content",
    ];

    fn collect(paths: &[PathBuf], _: &[String], out: &mut Report<'_, '_>) -> io::Result<()> {
        for path in paths {
            let reader = fasta::Reader::new(open_input(path).map_err(|e| at(path, e))?);
            out.begin(path, "ID\tSeq Type\tDescription\tLength\tGC content\t\n");
            let (mut count, mut total_len) = (0, 0);
            for record in reader.records() {
                let record = record.map_err(|e| at(path, e))?;
                let s_type = utils::try_seq_type_seq(record.seq());
                let gc = match s_type.as_str() {
                    "DNA" => bio::seq_analysis::gc::gc_content(record.seq()),
                    _ => 0.0,
                };
                out.row(
                    path,
                    &[
                        Some(record.id()),
                        Some(&s_type),
                        record.desc(),
                        Some(&record.seq().len().to_string()),
                        Some(&format!("{gc:.2}")),
                    ],
                )?;
                total_len += record.seq().len() as u64;
                count += 1;
            }
            out.total(path, total_len, count);
        }
        Ok(())
    }
}

/// CSV: `file,id,description,length,quality_length` (quality length, not scores).
pub struct InfoFq;
impl BuiltIn for InfoFq {
    const HEADER: &'static [&'static str] =
        &["file", "id", "description", "length", "quality_length"];

    fn collect(paths: &[PathBuf], _: &[String], out: &mut Report<'_, '_>) -> io::Result<()> {
        for path in paths {
            let reader = fastq::Reader::new(open_input(path).map_err(|e| at(path, e))?);
            out.begin(path, "ID\tDescription\tLength\tQuality\t\n");
            let (mut count, mut total_len) = (0, 0);
            for record in reader.records() {
                let record = record.map_err(|e| at(path, fastq_error(e)))?;
                out.row(
                    path,
                    &[
                        Some(record.id()),
                        record.desc(),
                        Some(&record.seq().len().to_string()),
                        Some(&record.qual().len().to_string()),
                    ],
                )?;
                total_len += record.seq().len() as u64;
                count += 1;
            }
            out.total(path, total_len, count);
        }
        Ok(())
    }
}

/// Pass `vec!["gff3".into()]` or `vec!["gtf".into()]` (GTF2).
/// CSV: `file,field,value,count` (one row per distinct value per field per file).
pub struct InfoGff;
impl BuiltIn for InfoGff {
    const HEADER: &'static [&'static str] = &["file", "field", "value", "count"];

    fn collect(paths: &[PathBuf], args: &[String], out: &mut Report<'_, '_>) -> io::Result<()> {
        let gff_type = match args.first().map(String::as_str) {
            Some("gff3") => GffType::GFF3,
            Some("gtf") => GffType::GTF2,
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Expected gff3 or gtf",
                ));
            }
        };
        for path in paths {
            let mut reader = gff::Reader::new(open_input(path).map_err(|e| at(path, e))?, gff_type);
            out.begin(path, "");
            let mut counts = Counts::default();
            for record in reader.records() {
                let record = record.map_err(|e| at(path, csv_error(e)))?;
                *counts
                    .seq_id
                    .entry(record.seqname().to_owned())
                    .or_default() += 1;
                *counts.source.entry(record.source().to_owned()).or_default() += 1;
                *counts
                    .feature_type
                    .entry(record.feature_type().to_owned())
                    .or_default() += 1;
                *counts.score.entry(record.score()).or_default() += 1;
                let strand = match record.strand().unwrap_or(Strand::Unknown) {
                    Strand::Forward => "+",
                    Strand::Reverse => "-",
                    Strand::Unknown => ".",
                };
                *counts.strand.entry(strand.to_owned()).or_default() += 1;
                counts.total += 1;
            }
            counts.render(path, out)?;
        }
        Ok(())
    }
}

#[derive(Default)]
struct Counts {
    seq_id: BTreeMap<String, u64>,
    source: BTreeMap<String, u64>,
    feature_type: BTreeMap<String, u64>,
    score: BTreeMap<Option<u64>, u64>,
    strand: BTreeMap<String, u64>,
    total: u64,
}

impl Counts {
    fn render(&self, path: &Path, out: &mut Report<'_, '_>) -> io::Result<()> {
        if let Report::Text(text) = out {
            text.summaries.push_str(&format!(
                "File'{}' Total count : {} \n",
                path.display(),
                self.total
            ));
            text.body.push_str(&format!(
                "Seq ID: \n  {:?}\nSource: \n  {:?}\nFeature Type: \n  {:?}\nScore: \n  {:?}\nStrand: \n  {:?}\nCount: \n  {}\n",
                self.seq_id, self.source, self.feature_type, self.score, self.strand, self.total
            ));
            return Ok(());
        }
        for (field, values) in [
            ("seq_id", &self.seq_id),
            ("source", &self.source),
            ("feature_type", &self.feature_type),
        ] {
            for (value, n) in values {
                out.row(path, &[Some(field), Some(value), Some(&n.to_string())])?;
            }
        }
        for (value, n) in &self.score {
            let score = value.map(|v| v.to_string());
            out.row(
                path,
                &[Some("score"), score.as_deref(), Some(&n.to_string())],
            )?;
        }
        for (value, n) in &self.strand {
            out.row(path, &[Some("strand"), Some(value), Some(&n.to_string())])?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;

#[cfg(feature = "cli")]
fn format_table(input: String) -> String {
    let rows: Vec<Vec<&str>> = input
        .split('\n')
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.split('\t').collect())
        .collect();

    let mut table = Table::new();
    table
        .load_preset(NOTHING)
        .set_content_arrangement(ContentArrangement::Dynamic);

    if let Some(headers) = rows.first() {
        table.set_header(headers);
    }
    for row in rows.iter().skip(1) {
        table.add_row(row);
    }

    table.to_string()
}
