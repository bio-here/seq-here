use super::*;
use std::fs;

// Synthetic table cells only. Use the same writer, flush and publication path
// as the CLI and reopen the resulting file with a strict tabular reader.
fn table<T: BuiltIn>(emit: impl FnOnce(&mut Report<'_, '_>) -> io::Result<()>) -> Vec<Vec<String>> {
    let dir = tempfile::tempdir_in(concat!(env!("CARGO_MANIFEST_DIR"), "/target")).unwrap();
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
