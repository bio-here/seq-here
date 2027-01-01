use super::*;
use std::fs;

#[cfg(not(feature = "cli"))]
#[test]
fn plain_report_preserves_bytes_and_adds_only_missing_lf() {
    for (text, expected) in [
        ("", "\n"),
        ("hello", "hello\n"),
        ("hello\n", "hello\n"),
        ("中文\t备注", "中文\t备注\n"),
        ("one\n\ntwo\n\n", "one\n\ntwo\n\n"),
        ("one\r\ntwo\r\n", "one\r\ntwo\r\n"),
    ] {
        let mut out = Vec::new();
        write_report(text, &mut out).unwrap();
        assert_eq!(out, expected.as_bytes(), "input: {text:?}");
    }
}

#[test]
fn report_propagates_short_write_and_newline_errors() {
    // The first report runs out of space mid-body, the second at the added LF.
    for text in ["hello", "h"] {
        let mut storage = [0; 1];
        let error = write_report(text, &mut &mut storage[..]).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::WriteZero, "input: {text:?}");
        assert_eq!(&storage, b"h");
    }
}

#[test]
fn report_propagates_flush_error_after_successful_writes() {
    struct FailFlush(Vec<u8>);

    impl Write for FailFlush {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.write(buf)
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
    }

    let mut out = FailFlush(Vec::new());
    let error = write_report("hello", &mut out).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
    assert_eq!(out.0, b"hello\n");
}

// Synthetic table cells only. Use the same writer, flush and publication path
// as the CLI and reopen the resulting file with a strict tabular reader.
fn table<T: BuiltIn>(emit: impl FnOnce(&mut Report<'_, '_>) -> io::Result<()>) -> Vec<Vec<String>> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("info_fetch.csv");
    StagedOutput::write(&path, |file| write_csv(file, T::HEADER, emit))
        .unwrap()
        .publish()
        .unwrap();
    let bytes = fs::read(&path).unwrap();
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .from_reader(bytes.as_slice());
    reader
        .records()
        .map(|row| row.unwrap().iter().map(str::to_owned).collect())
        .collect()
}

#[test]
fn quoted_cells_missing_values_and_multiple_files_round_trip() {
    let first = Path::new("目录,01/表.txt");
    let second = Path::new("02.txt");
    let note = "  备注,\"引号\"\r\n第二行\n末尾\t ";
    let rows = table::<InfoFa>(|out| {
        out.begin(first, "human heading");
        out.row(
            first,
            &[
                Some("01"),
                Some("item"),
                Some(note),
                Some("12"),
                Some("0.25"),
            ],
        )?;
        out.total(first, 12, 1);
        out.begin(second, "human heading");
        out.row(
            second,
            &[Some("02"), Some("box"), None, Some("0"), Some("0.00")],
        )
    });
    assert_eq!(
        rows,
        [
            [
                "file",
                "id",
                "seq_type",
                "description",
                "length",
                "gc_content"
            ],
            ["目录,01/表.txt", "01", "item", note, "12", "0.25"],
            ["02.txt", "02", "box", "", "0", "0.00"],
        ]
    );
    let rows = table::<InfoFq>(|out| {
        out.row(
            second,
            &[Some("\"03\""), Some("None"), Some("7"), Some("5")],
        )
    });
    assert_eq!(
        rows,
        [
            ["file", "id", "description", "length", "quality_length"],
            ["02.txt", "\"03\"", "None", "7", "5"],
        ]
    );
}

#[test]
fn count_table_has_stable_field_and_value_order_without_totals() {
    let mut counts = Counts::default();
    counts.seq_id.insert("row,2".into(), 2);
    counts.seq_id.insert("row,1".into(), 1);
    counts.source.insert("甲\n\"乙\"".into(), 3);
    counts.feature_type.insert("label".into(), 3);
    counts.score.insert(Some(10), 1);
    counts.score.insert(Some(2), 1);
    counts.score.insert(None, 1);
    counts.strand.insert(".".into(), 3);
    counts.total = 3;
    let rows = table::<InfoGff>(|out| counts.render(Path::new("03"), out));
    assert_eq!(
        rows,
        [
            ["file", "field", "value", "count"],
            ["03", "seq_id", "row,1", "1"],
            ["03", "seq_id", "row,2", "2"],
            ["03", "source", "甲\n\"乙\"", "3"],
            ["03", "feature_type", "label", "3"],
            ["03", "score", "", "1"],
            ["03", "score", "2", "1"],
            ["03", "score", "10", "1"],
            ["03", "strand", ".", "3"],
        ]
    );
}

#[test]
fn csv_flush_error_is_not_swallowed() {
    let mut storage = [0; 1];
    let error = write_csv(&mut &mut storage[..], InfoFa::HEADER, |_| Ok(())).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::WriteZero);
}
