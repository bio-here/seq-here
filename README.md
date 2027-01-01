# <img src="assets/mark.svg" width="52" height="52" align="absmiddle" alt=""> seq-here

[Bio-Here](https://github.com/bio-here/bio-here) · [Guide](https://bio-here.github.io/project/seq-here) · [Releases](https://github.com/bio-here/seq-here/releases) · [crates.io](https://crates.io/crates/seq-here) · [Rust API](https://docs.rs/seq-here)

A Rust library and CLI for file reports, byte-for-byte concatenation and extraction.
The published [0.2.0 release](https://github.com/bio-here/seq-here/releases/tag/v0.2.0) supports Rust 1.85.0. Run `seq-here --version` to check an installed CLI. See the [0.1.0 migration notes](CHANGELOG.md) for changes to CSV and file safety.

## Building the development checkout

Building this checkout requires Rust 1.87.0 or newer. Existing CLI binaries do not require a Rust toolchain.

**Rust library migration (planned for 0.3.0):** This checkout uses Rust-Bio 4.x. The public `fa`, `fq` and `gff` fields of `MultiFormatWriter` now use its writer types. If you name these types directly, align your `bio` dependency with `seq-here` (tested with 4.2.2). Rust-Bio 2.x writers are distinct types. This change does not apply to the published 0.2.0 release.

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
  or changing line endings. `info` processes files in the same order. Directory
  sorting does not guarantee record order in parallel multi-file extraction.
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

For an external project next to this checkout, add the following dependencies.
`tempfile` is for the example only.

```toml
[dependencies]
seq-here = { path = "../seq-here" }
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
  `io::Result<()>`. Only the last helper creates missing parent directories.
  `utils::try_file_type_ext` keeps its boxed error signature; missing, non-UTF-8
  and unknown extensions return a boxed `io::Error` with `InvalidInput`.
- Old unit-returning calls remain diagnostic wrappers; built-in `info` returns
  an empty string on failure. Prefer `try_*` to handle failures. No file API
  calls `error::e_exit`; that explicit process terminator is deprecated and
  retained only for source compatibility.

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
transaction. `utils::MultiFormatWriter::new` is a low-level exception: it returns
`io::Result<Self>` and exposes a live new file, not a staged output. The caller
owns subsequent writes and flushing.

## Cite seq-here

Lau, Z. (2026). *seq-here* (Version 0.2.0) [Computer software]. Bio-Here. [Release v0.2.0](https://github.com/bio-here/seq-here/releases/tag/v0.2.0).

Use the [citation file](CITATION.cff) or [download BibTeX](https://bio-here.github.io/citation#seq-here). For the Rust library, cite the `seq-here` version in your project’s `Cargo.lock`.

## Contributing and license

See [CONTRIBUTING.md](CONTRIBUTING.md) and the [MIT License](LICENSE).
