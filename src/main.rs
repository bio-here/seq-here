use clap::{Args, Parser, Subcommand, ValueEnum};
use colored::Colorize;
use seq_here::error::ok_println;
use seq_here::extract::{self};
use seq_here::info::{self, InfoOutput};
use seq_here::process::{self};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "seq-here", next_line_help = true)]
#[command(author = "Zhixia Lau <zhixiaovo@gmail.com>")]
#[command(version, about, long_about)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

/// Commands List
///
#[derive(Subcommand)]
enum Commands {
    #[command(subcommand)]
    #[command(about = "Get basic information about the input sequence file(s).")]
    Info(InfoCmd),

    #[command(subcommand)]
    #[command(about = "Convert or process incoming sequence file(s).")]
    Process(ProcessCmd),

    #[command(subcommand)]
    #[command(about = "Extract specified sequence segments.")]
    Extract(ExtractCmd),
}

/// Info Subcommand
///
#[derive(Subcommand)]
enum InfoCmd {
    #[command(about = "Fasta file information.")]
    Fa(InfoArgs),

    #[command(about = "Fastq file information.")]
    Fq(InfoArgs),

    #[command(about = "GFF3 or GTF2 file information. GFF2 is not supported.")]
    Gff(InfoGffArgs),
}

#[derive(Args)]
struct InfoArgs {
    #[command(flatten)]
    input: InputFile,

    /// Output mode; files are new and in the working directory
    #[arg(value_enum, long, short = 'o', default_value = "println")]
    output_type: OutputType,
}

#[derive(Args)]
struct InfoGffArgs {
    #[command(flatten)]
    info: InfoArgs,

    /// Input format: gff3 or gtf (GTF2)
    #[arg(long = "type", short = 't', default_value = "gff3", value_parser = ["gff3", "gtf"])]
    format: String,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum OutputType {
    /// Human report in info_fetch.txt
    File,
    /// Human table on stdout
    Println,
    /// UTF-8 table with one header in info_fetch.csv
    Csv,
}

/// Process Subcommand
///
#[derive(Subcommand)]
enum ProcessCmd {
    #[command(
        about = "Concatenate files in argument order, sorting each directory by name. Default output: combined. Never overwrite."
    )]
    Combine(ProcessCombineArgs),
}

#[derive(Args)]
struct ProcessCombineArgs {
    #[command(flatten)]
    input: InputFile,

    #[command(flatten)]
    output: OutputFile,
}

/// Extract Subcommand
///
#[derive(Subcommand)]
enum ExtractCmd {
    #[command(
        about = "Select IDs (not patterns) in input order. Use one format per output. Default output: id_extracted_segment."
    )]
    Segment(ExtractSegmentArgs),

    #[command(about = "Extract from FASTA using GFF3 annotations.")]
    Explain(ExtractExplainArgs),
}

#[derive(Args)]
struct ExtractSegmentArgs {
    #[command(flatten)]
    input: InputFile,

    #[command(flatten)]
    id_options: InputOptions,

    #[arg(long)]
    #[arg(help = "FASTA only: start position (0-based)")]
    start: Option<usize>,

    #[arg(short, long)]
    #[arg(help = "FASTA only: end position (0-based, exclusive)")]
    end: Option<usize>,

    #[command(flatten)]
    output: OutputFile,
}

#[derive(Args)]
struct ExtractExplainArgs {
    #[arg(short = 's', long = "seq")]
    #[arg(required = true)]
    #[arg(
        help = "FASTA files or directories, comma-separated; each directory sorted by name, non-recursive"
    )]
    #[arg(value_name = "SEQ_FILES")]
    #[arg(value_delimiter = ',')]
    seq_files: Vec<PathBuf>,

    #[arg(short = 'g', long = "gff")]
    #[arg(required = true)]
    #[arg(
        help = "GFF3 files or directories, comma-separated; each directory sorted by name, non-recursive"
    )]
    #[arg(value_name = "GFF_FILES")]
    #[arg(value_delimiter = ',')]
    gff_files: Vec<PathBuf>,

    #[arg(short = 't', long = "type")]
    #[arg(help = "Comma-separated feature names, not the input format")]
    #[arg(value_name = "FEATURE_TYPES")]
    #[arg(value_delimiter = ',')]
    feature_types: Option<Vec<String>>,

    #[arg(short, long, default_value = "anno_extracted_segment")]
    #[arg(help = "Output directory; each --seq basename must be unique and new")]
    output: PathBuf,
}

/// I/O Options
///
#[derive(Args)]
#[group(required = true, multiple = false)]
struct InputOptions {
    #[arg(short = 's', long)]
    #[arg(help = "One ID")]
    #[arg(value_name = "String")]
    str: Option<String>,

    #[arg(short = 'f', long)]
    #[arg(help = "UTF-8 file of IDs, one per line")]
    #[arg(value_name = "File Path")]
    file: Option<PathBuf>,
}

#[derive(Args)]
struct InputFile {
    #[arg(required = true)]
    #[arg(
        help = "Files or directories, in argument order (commas also split paths); immediate regular files sorted by name per directory"
    )]
    #[arg(value_name = "FILES")]
    #[arg(value_delimiter = ',')]
    files: Vec<PathBuf>,
}

impl InputFile {
    fn get_files(&self) -> io::Result<Vec<PathBuf>> {
        expand_file_paths(&self.files)
    }
}

#[derive(Args)]
struct OutputFile {
    #[arg(short = 'o', long)]
    #[arg(help = "New file path or existing directory for the default file; never overwrite")]
    #[arg(value_name = "OutputFile")]
    output: Option<PathBuf>,
}

impl OutputFile {
    fn get_file(&self, default: &str) -> PathBuf {
        match &self.output {
            Some(path) if path.is_dir() => path.join(default),
            Some(path) => path.clone(),
            None => PathBuf::from(default),
        }
    }
}

fn path_error(path: &Path, e: io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("{}: {e}", path.display()))
}

// Sort each directory in place in the argument list; never reorder explicit inputs.
fn expand_file_paths(paths: &[PathBuf]) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for path in paths {
        let metadata = fs::metadata(path).map_err(|e| path_error(path, e))?;
        if metadata.is_dir() {
            let start = files.len();
            for entry in fs::read_dir(path).map_err(|e| path_error(path, e))? {
                let entry = entry.map_err(|e| path_error(path, e))?.path();
                if fs::metadata(&entry)
                    .map_err(|e| path_error(&entry, e))?
                    .is_file()
                {
                    files.push(entry);
                }
            }
            files[start..].sort();
        } else if metadata.is_file() {
            files.push(path.clone());
        } else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("Not a regular file or directory: {}", path.display()),
            ));
        }
    }
    if files.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "No input files",
        ));
    }
    Ok(files)
}

// 处理信息输出的通用函数
fn handle_info_output<T: InfoOutput>(
    files: Vec<PathBuf>,
    output_type: OutputType,
    extra_args: Vec<String>,
) -> io::Result<()> {
    match output_type {
        OutputType::File => T::try_by_file(files, extra_args),
        OutputType::Println => T::try_by_println(files, extra_args),
        OutputType::Csv => T::try_by_csv(files, extra_args),
    }
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(io::stderr().lock(), "Error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Cli) -> io::Result<()> {
    match args.command {
        Commands::Info(info_cmd) => match info_cmd {
            InfoCmd::Fa(args) => {
                let files = args.input.get_files()?;
                handle_info_output::<info::InfoFa>(files, args.output_type, vec![])?;
            }

            InfoCmd::Fq(args) => {
                let files = args.input.get_files()?;
                handle_info_output::<info::InfoFq>(files, args.output_type, vec![])?;
            }

            InfoCmd::Gff(args) => {
                let files = args.info.input.get_files()?;
                handle_info_output::<info::InfoGff>(
                    files,
                    args.info.output_type,
                    vec![args.format],
                )?;
            }
        },

        Commands::Process(process_cmd) => match process_cmd {
            ProcessCmd::Combine(args) => {
                let files = args.input.get_files()?;
                let out = args.output.get_file("combined");
                writeln!(
                    io::stdout().lock(),
                    "{} {:?}",
                    "Input files:".green().bold(),
                    files
                )?;
                writeln!(
                    io::stdout().lock(),
                    "{} {:?}",
                    "Output file:".green().bold(),
                    out
                )?;
                process::ConvertCombine::try_combine_all(files, out)?;
                ok_println("MERGE_COMPLETE", "");
            }
        },

        Commands::Extract(extract_cmd) => match extract_cmd {
            ExtractCmd::Segment(args) => {
                let seq_files = args.input.get_files()?;
                let out = args.output.get_file("id_extracted_segment");
                writeln!(
                    io::stdout().lock(),
                    "{} {:?}",
                    "Input files:".green().bold(),
                    seq_files
                )?;

                // Display position range if specified
                if args.start.is_some() || args.end.is_some() {
                    writeln!(
                        io::stdout().lock(),
                        "{} {}..{}",
                        "Position range:".yellow().bold(),
                        args.start.map_or("start".to_string(), |s| s.to_string()),
                        args.end.map_or("end".to_string(), |e| e.to_string())
                    )?;
                }

                match (args.id_options.file, args.id_options.str) {
                    (None, Some(id)) => {
                        writeln!(
                            io::stdout().lock(),
                            "{} {:?}",
                            "Input ID:".yellow().bold(),
                            id
                        )?;
                        extract::ExtractSegment::try_extract_id(
                            seq_files, id, out, args.start, args.end,
                        )?;
                    }
                    (Some(path), None) => {
                        writeln!(
                            io::stdout().lock(),
                            "{} {:?}",
                            "Input path:".yellow().bold(),
                            path
                        )?;
                        extract::ExtractSegment::try_extract_id_files(
                            seq_files, path, out, args.start, args.end,
                        )?;
                    }
                    _ => {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "Expected --str or --file",
                        ));
                    }
                };
            }

            ExtractCmd::Explain(args) => {
                let seq_files = expand_file_paths(&args.seq_files)?;
                let gff_files = expand_file_paths(&args.gff_files)?;

                writeln!(
                    io::stdout().lock(),
                    "{} {:?}\n{} {:?}",
                    "Input sequence files:".green().bold(),
                    seq_files,
                    "Input annotation files:".yellow().bold(),
                    gff_files
                )?;

                if let Some(types) = &args.feature_types {
                    writeln!(
                        io::stdout().lock(),
                        "{} {:?}",
                        "Feature types filter:".yellow().bold(),
                        types
                    )?;
                }

                extract::ExtractExplain::try_extract(
                    seq_files,
                    gff_files,
                    args.output,
                    args.feature_types,
                )?;
            }
        },
    }
    Ok(())
}
