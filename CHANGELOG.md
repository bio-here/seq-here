# Changelog

**Unreleased (planned for 0.3.0).** This checkout requires Rust 1.87.0 and uses Rust-Bio 4.x. `MultiFormatWriter` and `error::e_exit` have been removed. Nine logging wrappers and `is_directory_path` are deprecated but still callable. `try_file_type_ext` now accepts ASCII case variants and maps `gff3` to `gff`. See the [Rust migration guide](README.md#migrating-from-020) for the affected calls and their alternatives.

**Breaking change:** `extract segment` and both `ExtractSegment::try_*` methods now reject mixed input formats for a single output. Use a separate destination for each format. Matches follow input path order (including repeats) and record order within each file. The CLI expands each directory in place by name.

**GFF3 data integrity:** `extract segment` and both `ExtractSegment::try_*` methods preserve attribute key order, value order, duplicates and escapes in selected feature rows. LF and CRLF are retained. A missing final newline becomes LF. Feature rows must have nine columns and parse as one record. Bare CR is rejected. Each file stops at a standalone `##FASTA`.

Check [0.2.0](https://github.com/bio-here/seq-here/releases/tag/v0.2.0) mixed-format results against separate runs per format. For GFF3, compare all attributes directly with the original records, even for single-file runs.

The new `cli` feature is enabled by default. [Library-only builds](README.md#library-only-builds) can opt out of the executable, colored diagnostics and table layout without losing public methods.

## 0.2.0

These changes are relative to [0.1.0](https://github.com/bio-here/seq-here/releases/tag/v_0.1.0). The published 0.1.0 binaries do not include them.

### Upgrade notes

- Outputs must be new. Choose a different name or working directory before repeating a command. This includes `info_fetch.txt` and `info_fetch.csv`. Duplicate batch destinations fail before writing. A later conflict can leave earlier completed files in place.
- `process combine` preserves argument order and repeats. Directory arguments expand to immediate files in name order. Concatenation does not insert newlines. Keep old results outside input directories.
- For single-file outputs, an existing directory selects the default filename. A new extensionless path is a file. Its parent must exist. `extract explain -o DIR` uses that directory directly.
- `info ... -o csv` writes a UTF-8 comma-separated table with one header. It no longer writes a human report with a `.csv` suffix. Update importers to use the [new columns](README.md#csv-schema) or use `-o file` for a text report. Empty inputs contribute no data rows.
- `info gff --type` accepts `gff3` or `gtf`. Other values are rejected. `extract explain --type` remains a filter, not a format selector.

### Rust callers

- Prefer [the fallible file APIs](README.md#rust-library). They let the caller inspect errors, report the path and continue running. The old unit-returning methods still log errors. `error::e_exit` is deprecated and is not used by file operations.
- A custom text-only `InfoFetcher` must provide CSV support before exporting a table. Otherwise the fallible export returns `Unsupported`.
- The CLI reports operation failures with exit status 1 and invalid arguments with status 2. Check the exit code before consuming output.
