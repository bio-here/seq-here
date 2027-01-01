# <img src="assets/mark.svg" width="52" height="52" align="absmiddle" alt=""> seq-here

[Bio-Here](https://github.com/bio-here/bio-here) · [Guide](https://bio-here.github.io/project/seq-here) · [Releases](https://github.com/bio-here/seq-here/releases) · [crates.io](https://crates.io/crates/seq-here) · [Rust API](https://docs.rs/seq-here)

A Rust library and CLI for file reports, byte-for-byte concatenation and extraction.
The published [0.2.0 release](https://github.com/bio-here/seq-here/releases/tag/v0.2.0) supports Rust 1.85.0. Run `seq-here --version` to check an installed CLI. See the [0.1.0 migration notes](CHANGELOG.md) for changes to CSV and file safety.

## Building the development checkout

Building this checkout requires Rust 1.87.0 or newer. Existing CLI binaries do not require a Rust toolchain.

**Unreleased changes for Rust callers:** [Migrating from 0.2.0](#migrating-from-020) describes the API planned for 0.3.0. These changes are not in the published 0.2.0 package.

Build from the repository root with stable Rust:

```sh
rustup run stable cargo build --release --locked
rustup run stable cargo test --locked
rustup run stable cargo doc --locked --no-deps
```

Use `target/release/seq-here` (`.exe` on Windows), or install this checkout with
`rustup run stable cargo install --locked --path .` to use `seq-here` on PATH. See
`seq-here --help` and `seq-here <command> <subcommand> --help` for options.

## Try it with ordinary files

Run in a fresh directory with the CLI on PATH (POSIX shell or Git Bash):

```sh
mkdir parts
printf 'first\n' > start.txt
printf 'third' > parts/z.txt
printf 'second\n' > parts/a.txt
seq-here process combine start.txt,parts -o joined.txt
printf 'first\nsecond\nthird' | cmp - joined.txt
```

Repeating the merge returns a nonzero status and leaves `joined.txt` intact.
An empty file is enough to check the CSV header without any records:

```sh
: > empty.txt
seq-here info gff empty.txt --type gtf --output-type csv
printf 'file,field,value,count\n' | cmp - info_fetch.csv
```

## CLI contract

- Positional `FILES` accept files and directories, separated by spaces or commas.
  `extract explain` takes comma-separated paths per `--seq` or `--gff` option.
  Commas split these arguments even inside shell quotes. For a literal comma in
  an input name, use directory expansion or the library with individual paths.
- Each directory expands **in place** to its immediate regular files in ascending
  Rust path order by name, not numeric or locale order. No recursion or extension
  filtering. Metadata follows links. Keep unrelated files and old results outside
  input directories. Explicit files retain order and repeats. An empty file is
  valid; a list with no files after expansion is an error.
- `process combine` concatenates bytes in that order without inserting separators
  or changing line endings. `info` processes files in the same order.
- In this development checkout, `extract segment` writes matches in input order,
  including repeated paths. Within each file, matches retain record order.
  Use one format per output: FASTA (`.fa`, `.fasta`, `.pep`), FASTQ (`.fq`,
  `.fastq`) or GFF3 (`.gff`, `.gff3`). Extensions are case-insensitive.
  Mixing formats, including through directory expansion, fails before staging
  the result.
- GFF3 selection in this checkout uses the first decoded `ID` value. As before,
  matching stops at whitespace, `|` or `;` and ignores case. A missing ID does not
  match. The planned `0.3.0` contract for `extract segment` and both
  `ExtractSegment::try_*` methods preserves each selected row, including
  attribute key order, value order, duplicates, escapes and LF or CRLF. A
  final row without a newline gets LF so the next file starts on a new line.
- This selects records, not whole documents. An initial UTF-8 BOM, empty lines
  and lines starting with `#` are omitted. A standalone `##FASTA` ends the feature
  section of that file. Every feature row, even an unmatched one, must have
  nine tab-separated columns and parse as one record. Bare CR is rejected.
  These checks are not a full GFF3 conformance test.
- `process combine` and `extract segment` accept `-o, --output` as a **new file**
  (even without an extension) or **existing directory**. The parent must exist.
  The default names are `combined` and `id_extracted_segment` respectively, in
  the current directory or the specified existing directory.
- `extract segment FILES` requires exactly one of `-s, --str ID` or `-f, --file PATH`
  (UTF-8, one ID per line), not a pattern. Inputs are selected by extension:
  `.fa`, `.fasta`, `.pep`, `.fq`, `.fastq`, `.gff`, `.gff3`. Optional `--start`
  and `-e, --end` are zero-based, end exclusive, and apply only to FASTA.
- `extract explain -s FILES -g FILES` uses FASTA (`--seq`) and GFF3 (`--gff`).
  `-t, --type` filters comma-separated feature names, **not** the input format.
  `-o, --output DIR` creates the directory if needed (default
  `anno_extracted_segment`). Each output uses its `--seq` basename. Duplicate
  basenames and existing targets are rejected before writing the batch.
- `info fa`, `info fq` and `info gff` take `-o, --output-type` as a **mode**, not a path:
  `println` (default, human table on stdout), `file` (human `info_fetch.txt`), or
  `csv` (`info_fetch.csv`). Both files are in the working directory. Only
  `info gff` accepts `-t, --type gff3` (default) or `gtf` (GTF2). Other values,
  including `gff2`, are rejected. Extraction still uses GFF3 for annotations.

## CSV schema

`-o csv` now writes a UTF-8 comma-delimited table with LF record terminators,
not the old display text. One header per invocation, no file banners, totals,
progress, or diagnostics. Fields with commas, double quotes or line breaks are
quoted; embedded `"` becomes `""`. Read with a CSV parser, not line splitting.
Absent values are empty cells, not `None`. Literal text `None` is preserved.
`file` is the input path as supplied or expanded, not just the basename.
A non-UTF-8 path cannot be represented in a data row and returns `InvalidInput`
rather than silently substituting characters. Repeated paths repeat their rows;
there is no separate occurrence number. Files with no records contribute no
rows; all-empty inputs yield just the header.

| Command | Exact header | Row meaning |
| --- | --- | --- |
| `info fa` | `file,id,seq_type,description,length,gc_content` | One row per record in input order. Length in bytes; GC uses the existing display calculation and two-decimal formatting, not a percentage. |
| `info fq` | `file,id,description,length,quality_length` | One row per record in input order. Both lengths are byte counts; no quality scores are exported. |
| `info gff` | `file,field,value,count` | One row per distinct value of each existing display field, counted separately for each input. Not one row per annotation. |

GFF/GTF field order: `seq_id`, `source`, `feature_type`, `score`, `strand`.
Text values sort in ascending Rust string order. Scores use the existing
unsigned-integer accessor: missing or unrepresentable values share the empty
bucket first, then numeric order. Unknown strand is `.`. Counts across different
fields refer to the same records; do not sum all fields into a grand total.

## Rust library

### Library-only builds

This checkout enables the `cli` feature by default. The usual build and install
commands still produce the executable. To depend on the library alone, set
`default-features = false` as shown below. This option is for the development
checkout, not the published 0.2.0 package.

Without `cli`, `seq-here` does not build its binary or depend on `clap`,
`colored` or `comfy-table`. The Rust API and minimum Rust version are the same.
Diagnostics still go to their original streams, without added color.
`InfoOutput::try_by_println` prints the report as plain text, preserving tabs
and existing newlines. It adds a final newline if missing. File and CSV output
are unchanged. Disabling the CLI does not silence warnings.

Cargo combines features. If another dependency enables `seq-here/cli`, the
combined build uses the CLI display behavior. Check the resolved graph with
`cargo tree -e features -i seq-here` in the consuming project.

### Example

For an external project next to this checkout, add the following dependencies.
`tempfile` is for the example only. Omit `default-features = false` to keep the
default display behavior.

```toml
[dependencies]
seq-here = { path = "../seq-here", default-features = false }
tempfile = "3.15"
```

```rust
use seq_here::{process::ConvertCombine, utils::try_write_file};
use std::{fs, io};

fn main() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let a = dir.path().join("a.txt");
    let b = dir.path().join("b.txt");
    let out = dir.path().join("joined.txt");
    try_write_file(&a, "first\n")?;
    let err = try_write_file(&a, "replacement").unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    try_write_file(&b, "second")?;
    ConvertCombine::try_combine_all(vec![a, b], out.clone())?;
    assert_eq!(fs::read_to_string(out)?, "first\nsecond");
    Ok(())
}
```

Pass nonempty lists of individual files, not directories or comma-joined strings.
For merge and segment pass the actual output filename. Import the traits from
`seq_here::info` to call their methods on `InfoFa`, `InfoFq` or `InfoGff`.
Use `vec![]` as the second argument for FA/FQ; for GFF pass `vec!["gff3".into()]`
or `vec!["gtf".into()]` explicitly. The CLI supplies its own default.

- `InfoFetcher::try_info` returns `io::Result<String>` (human text).
  `InfoOutput::try_by_println`, `try_by_file` and `try_by_csv` return
  `io::Result<()>` and use the same destinations as the CLI. Third-party
  text-only fetchers still compile; without a CSV implementation `try_by_csv`
  returns `Unsupported` rather than saving arbitrary text.
- `process::ConvertCombine::try_combine_all`, `extract::ExtractSegment::try_extract_id`
  / `try_extract_id_files`, `extract::ExtractExplain::try_extract`,
  `utils::try_write_file` and `utils::try_create_file_with_dir` return
  `io::Result<()>`. `try_write_file` needs an existing parent directory.
  `try_create_file_with_dir` creates missing parents and a new **empty file**.
  Do not call it before `try_write_file` on the same path: the latter refuses
  to overwrite the empty file. Batch output may create its own directory.
- Built-in `info` logs errors and returns an empty string on failure. Use
  `try_info` to distinguish errors from empty results. Existing third-party
  implementations only need to implement `info`. To propagate failures,
  override `try_info` as well: the default wraps `info` in `Ok`.
- The built-in `try_by_file` and `try_by_csv` use `info_fetch.txt` and
  `info_fetch.csv` in the process working directory. Concurrent callers may
  compete for the same name. Avoid changing the process directory from a worker.

## Migrating from 0.2.0

These changes apply to the development checkout, not the [published 0.2.0 API](https://docs.rs/seq-here/0.2.0/seq_here/). This checkout uses Rust-Bio 4.x internally.

- In 0.2.0, `extract segment` can silently drop all but the first value of a
  GFF3 attribute, even with one input. Compare old results with the original
  records, not with another run of 0.2.0. Separate output files per format
  do not prevent this loss. See the [development CLI contract](#cli-contract).
- In 0.2.0, `extract segment` can silently corrupt records when different
  formats share an output. Verify past mixed-format results against separate
  runs for each format. This issue does not affect `process combine`.
  In this checkout, use a separate output for each format. Both
  `ExtractSegment::try_extract_id` and `ExtractSegment::try_extract_id_files`
  reject mixed inputs with `InvalidInput` instead of producing a mixed file.
- `utils::MultiFormatWriter` and its fields were removed, along with its
  constructor. There is no equivalent public multi-format writer.
  For complete text, use `utils::try_write_file`. If your application requires
  direct access to a specific writer, manage that dependency in the application.
- `error::e_exit` was removed. Return errors to your caller and choose the exit
  status in the application entry point.
- The following calls still compile but are deprecated. Migrate before turning
  deprecation warnings into errors. The nine `try_*` alternatives below return
  `io::Result<()>`; propagate errors with `?` or handle them explicitly.

| Old call | Replacement |
| --- | --- |
| `utils::write_file` | `utils::try_write_file` |
| `utils::create_file_with_dir` | `utils::try_create_file_with_dir` |
| `ConvertCombine::combine_all` | `ConvertCombine::try_combine_all` |
| `ExtractSegment::extract_id` | `ExtractSegment::try_extract_id` |
| `ExtractSegment::extract_id_files` | `ExtractSegment::try_extract_id_files` |
| `ExtractExplain::extract` | `ExtractExplain::try_extract` |
| `InfoOutput::by_file` | `InfoOutput::try_by_file` |
| `InfoOutput::by_println` | `InfoOutput::try_by_println` |
| `InfoOutput::by_csv` | `InfoOutput::try_by_csv` |
| `utils::is_directory_path` | Use `Path::is_dir()` for an existing directory. For a new path, specify the intended kind instead of guessing from its extension. |

`utils::try_file_type_ext` now ignores ASCII case. For example, `.FA` maps to
`fasta`, and both `.gff3` and `.GFF3` map to `gff`. It checks names only.
Missing, non-UTF-8 and unknown extensions still return a boxed `io::Error`
with `InvalidInput`. `FileType::infer_file_type` keeps its original signature
and recognition rules. For example, `.gtf` maps to the label `gff` in the
first helper but remains `FileType::Unknown` in the second. A recognized label
does not imply parser support.
`utils::try_seq_type_seq` still returns a `String`, not a `Result`, and may
write diagnostics to stderr.

## File safety and errors

New destinations only: inputs, old outputs and links are never replaced.
Check `io::Error::kind()` (e.g. `NotFound`, `AlreadyExists`, `InvalidInput`)
and display the message for path/context. The CLI reports errors on stderr
and returns 1 for operation failures or 2 for invalid arguments. Merge success
is printed only after publication. Existing per-record warnings and skips are
not converted into file errors.

High-level writers stage files beside the destination, check writes and flushes,
then publish without replacement. A failed batch can leave a created directory
or earlier **complete** files on a late publication conflict; it is not a single
transaction. The empty-file helper creates a visible file immediately. Use it
only when an empty file is the intended result.

## Cite seq-here

Lau, Z. (2026). *seq-here* (Version 0.2.0) [Computer software]. Bio-Here. [Release v0.2.0](https://github.com/bio-here/seq-here/releases/tag/v0.2.0).

Use the [citation file](CITATION.cff) or [download BibTeX](https://bio-here.github.io/citation#seq-here). For the Rust library, cite the `seq-here` version in your project’s `Cargo.lock`.

## Contributing and license

See [CONTRIBUTING.md](CONTRIBUTING.md) and the [MIT License](LICENSE).
