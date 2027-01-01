//! Black-box checks of segment output using only numeric placeholders.
use seq_here::extract::ExtractSegment;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;
use tempfile::{TempDir, tempdir_in};

const PAIRS: [[&str; 2]; 3] = [["1.Fa", "2.fQ"], ["1.PeP", "2.GfF3"], ["1.FastQ", "2.GFF"]];

fn workspace() -> TempDir {
    let tmp = tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    fs::create_dir(tmp.path().join("out")).unwrap();
    fs::write(tmp.path().join("ids"), "1\n").unwrap();
    tmp
}

fn extract(dir: &Path, names: &[&str], by_file: bool) -> io::Result<()> {
    let paths = names.iter().map(|name| dir.join(name)).collect();
    let out = dir.join("out/0");
    if by_file {
        ExtractSegment::try_extract_id_files(paths, dir.join("ids"), out, None, None)
    } else {
        ExtractSegment::try_extract_id(paths, "1".into(), out, None, None)
    }
}

fn assert_extracted(dir: &Path, names: &[&str], expected: &str) {
    let out = dir.join("out/0");
    for by_file in [false, true] {
        extract(dir, names, by_file).unwrap();
        let actual = fs::read(&out).unwrap();
        assert!(
            actual == expected.as_bytes(),
            "{names:?}, by_file={by_file}: got {} bytes, expected {}",
            actual.len(),
            expected.len()
        );
        fs::remove_file(&out).unwrap();
    }
}

fn unpublished(dir: &Path) {
    assert!(!dir.join("out/0").exists());
    assert_eq!(dir.join("out").read_dir().unwrap().count(), 0);
}

#[test]
fn mixed_formats_fail_before_reading_and_existing_destinations_take_precedence() {
    for [a, b] in PAIRS {
        let tmp = workspace();
        let dir = tmp.path();
        // A parse error must not mask the format preflight.
        for name in [a, b] {
            fs::write(dir.join(name), "0\n").unwrap();
        }
        for by_file in [false, true] {
            for names in [[a, b], [b, a]] {
                let err = extract(dir, &names, by_file).unwrap_err();
                assert_eq!(err.kind(), ErrorKind::InvalidInput, "{names:?}: {err}");
                assert!(err.to_string().contains("mixed"), "{names:?}: {err}");
                unpublished(dir);
            }
        }
        fs::write(dir.join("out/0"), "123").unwrap();
        for by_file in [false, true] {
            let err = extract(dir, &[a, b], by_file).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::AlreadyExists);
            assert_eq!(fs::read(dir.join("out/0")).unwrap(), b"123");
            assert_eq!(dir.join("out").read_dir().unwrap().count(), 1);
        }
    }
}

#[test]
fn unsupported_extensions_are_not_segment_formats() {
    let tmp = workspace();
    let dir = tmp.path();
    for name in ["1.GTF", "2.txt", "3"] {
        fs::write(dir.join(name), "").unwrap();
        for by_file in [false, true] {
            let err = extract(dir, &[name], by_file).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::InvalidInput, "{name}: {err}");
            unpublished(dir);
        }
    }
}

fn fasta(desc: &str) -> String {
    format!(">1 {desc}\n0\n")
}

fn fastq(desc: &str) -> String {
    format!("@1 {desc}\n0\n+\n1\n")
}

fn gff(desc: &str) -> String {
    // Keep this width test independent of attribute parsing.
    format!("1\t{desc}\t2\t1\t1\t.\t.\t.\tID=1\n")
}

#[test]
fn aliases_preserve_bytes_record_order_and_repeated_files_across_buffers() {
    for (names, record) in [
        (["3.FA", "1.fAsTa", "2.PeP"], fasta as fn(&str) -> String),
        (["3.FQ", "1.fAsTq", "2.fq"], fastq),
        (["3.GFF", "1.gFf3", "2.gff"], gff),
    ] {
        let tmp = workspace();
        let dir = tmp.path();
        let long = record(&"3".repeat(16 * 1024 + 1));
        let batch: String = (0..40)
            .rev()
            .map(|i| record(&format!("{i:01024}")))
            .collect();
        let tail = record("2");
        for (name, contents) in names.iter().zip([&long, &batch, &tail]) {
            fs::write(dir.join(name), contents).unwrap();
        }
        let [a, b, c] = names;
        let expected = format!("{long}{batch}{tail}{long}");
        assert_extracted(dir, &[a, b, c, a], &expected);
    }
}

const GFF_INPUTS: [&str; 3] = ["2.gff3", "1.gff", "2.gff3"];

fn gff_fixture(dir: &Path) -> String {
    let one = "1\t1\t2\t1\t1\t.\t.\t.\tNote=7%3B8;ID=1;Name=1";
    let two = "1\t2\t2\t1\t1\t.\t.\t.\tNote=7%3B8;ID=1;Name=2\n";
    let miss = "1\t0\t2\t1\t1\t.\t.\t.\tID=2\n";
    // Both buffer boundaries fall inside a value, before the selecting ID.
    let long = format!(
        "1\t3\t2\t1\t1\t.\t.\t.\tNote=9,{},7,7,3;Note=4%2C3%3B2%3D1%25,0;Name=3;ID=1;Alias=8,2,2\r\n",
        "5".repeat(16 * 1024 + 1)
    );
    fs::write(dir.join("1.gff"), one).unwrap();
    fs::write(
        dir.join("2.gff3"),
        format!("##gff-version 3\n\r\n# 0\n{two}{miss}##FASTA0\n{long}##FASTA\r\n{two}0\n"),
    )
    .unwrap();
    format!("{two}{long}{one}\n{two}{long}")
}

#[test]
fn gff_preserves_attribute_bytes_and_line_endings_across_files() {
    let tmp = workspace();
    let dir = tmp.path();
    let expected = gff_fixture(dir);
    assert_extracted(dir, &GFF_INPUTS, &expected);
}

#[test]
fn gff_keeps_values_and_order_across_batches_and_file_headers() {
    let tmp = workspace();
    let dir = tmp.path();
    let row = |attrs: &str| format!("0\t1\t2\t1\t1\t.\t.\t.\tID=1;{attrs}\n");
    let rows = [
        row("Alias=22,33"),
        row("Alias=33,22"),
        row("Alias=22,22;Parent=3,2;Note=7%2C8,9%3B0%3D1%25"),
        row("Alias=22;Alias=33"),
    ]
    .concat();
    let wide = row(&format!("Note={},3", "0".repeat(70 * 1024)));
    fs::write(
        dir.join("1.gff"),
        format!("\u{feff}##gff-version 3\n{rows}{wide}{rows}"),
    )
    .unwrap();
    fs::write(dir.join("2.gff"), format!("\u{feff}{rows}")).unwrap();
    let expected = format!("{rows}{wide}{rows}{rows}");
    assert_extracted(dir, &["1.gff", "2.gff"], &expected);
}

#[test]
fn gff_matches_only_the_first_id_decoded_once() {
    let tmp = workspace();
    let dir = tmp.path();
    let row = |attrs: &str| format!("1\t0\t2\t1\t1\t.\t.\t.\t{attrs}\n");
    let encoded = row("ID=%31");
    let first = row("ID=1;ID=2");
    let expected = format!("{encoded}{first}");
    let rows = [
        row("Name=1;Note=1"),
        row("ID=10"),
        encoded,
        row("ID=%2531"),
        row("ID=2;ID=1"),
        first,
        format!("##FASTA\n{}", row("ID=1")),
    ];
    fs::write(dir.join("1.gff3"), rows.concat()).unwrap();
    assert_extracted(dir, &["1.gff3"], &expected);
}

#[test]
fn gff_rejects_two_rows_joined_by_a_quoted_field() {
    let tmp = workspace();
    let dir = tmp.path();
    fs::write(dir.join("1.gff"), gff("0")).unwrap();
    // Each physical line has nine columns, but a CSV reader can consume both
    // as a single row when the opening quote closes on the second line.
    let joined = concat!(
        "1\t0\t2\t1\t1\t.\t.\t.\t\"ID=1\n",
        "1\t1\t2\t1\t1\t.\t.\t.\tID=2\"\n",
    );
    fs::write(dir.join("2.gff3"), joined).unwrap();
    for by_file in [false, true] {
        let err = extract(dir, &["1.gff", "2.gff3"], by_file).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);
        assert!(err.to_string().contains("2.gff3"), "{err}");
        unpublished(dir);
    }
}

#[test]
fn gff_preserves_literal_quotes_inside_attribute_values() {
    let tmp = workspace();
    let dir = tmp.path();
    let row = "1\t0\t2\t1\t1\t.\t.\t.\tNote=5\" 7;ID=1;Alias=33,22\r\n";
    fs::write(dir.join("1.gff3"), row).unwrap();
    assert_extracted(dir, &["1.gff3"], row);
}

#[test]
fn malformed_gff_rows_abort_publication_even_when_unmatched() {
    let tmp = workspace();
    let dir = tmp.path();
    fs::write(dir.join("1.gff"), gff(&"0".repeat(32 * 1024))).unwrap();
    for bad in [
        "1\t0\t2\t1\t1\t.\t.\t.",
        "1\t0\t2\t1\t1\t.\t.\t.\tID=2\t0",
        "1\t0\t2\t.\t1\t.\t.\t.\tID=1",
        "1\t0\t2\t1\t.\t.\t.\t.\tID=2",
        "1\t0\t2\t1\t1\t.\t.\t3\tID=2",
        "1\t0\t2\t1\t1\t.\t.\t.\t\"ID=2",
        "#0\r1\t0\t2\t1\t1\t.\t.\t.\tID=1\r",
    ] {
        fs::write(dir.join("2.gff3"), bad).unwrap();
        for by_file in [false, true] {
            let err = extract(dir, &["1.gff", "2.gff3"], by_file).unwrap_err();
            assert_eq!(
                err.kind(),
                ErrorKind::InvalidData,
                "{bad:?}, by_file={by_file}"
            );
            assert!(err.to_string().contains("2.gff3"), "{err}");
            unpublished(dir);
        }
    }
}

#[test]
fn second_input_read_error_discards_buffered_and_written_bytes() {
    let tmp = workspace();
    let dir = tmp.path();
    fs::write(dir.join("1.fq"), fastq(&"0".repeat(32 * 1024))).unwrap();
    fs::write(dir.join("2.fastq"), "0\n").unwrap();
    for by_file in [false, true] {
        for (second, kind) in [
            ("2.fastq", ErrorKind::InvalidData),
            ("3.fq", ErrorKind::NotFound),
        ] {
            let err = extract(dir, &["1.fq", second], by_file).unwrap_err();
            assert_eq!(err.kind(), kind, "{err}");
            unpublished(dir);
        }
    }
}

#[cfg(feature = "cli")]
mod cli {
    use super::*;
    use std::process;

    fn run(dir: &Path, names: &[&str], by_file: bool) -> process::Output {
        let mut cmd = process::Command::new(env!("CARGO_BIN_EXE_seq-here"));
        cmd.args(["extract", "segment"])
            .args(names.iter().map(|name| dir.join(name)))
            .arg("-o")
            .arg(dir.join("out/0"));
        if by_file {
            cmd.arg("-f").arg(dir.join("ids"));
        } else {
            cmd.args(["-s", "1"]);
        }
        cmd.output().unwrap()
    }

    #[test]
    fn gff_preserves_selected_bytes_and_rejects_invalid_unmatched_rows() {
        let tmp = workspace();
        let dir = tmp.path();
        let expected = gff_fixture(dir);
        let result = run(dir, &GFF_INPUTS, true);
        assert!(result.status.success(), "{}", result.status);
        let out = dir.join("out/0");
        assert!(fs::read(&out).unwrap() == expected.as_bytes());
        fs::remove_file(out).unwrap();

        fs::write(dir.join("1.gff"), "1\t0\t2\t1\t1\t.\t.\t3\tID=2\n").unwrap();
        let result = run(dir, &GFF_INPUTS, false);
        assert_eq!(result.status.code(), Some(1));
        unpublished(dir);
    }

    #[test]
    fn explicit_and_directory_mixtures_fail_without_output() {
        for names in PAIRS {
            let tmp = workspace();
            let dir = tmp.path();
            fs::create_dir(dir.join("4")).unwrap();
            for name in names {
                fs::write(dir.join("4").join(name), "").unwrap();
            }
            let explicit = names.map(|name| format!("4/{name}"));
            let files = [explicit[0].as_str(), explicit[1].as_str()];
            for (inputs, by_file) in [(&files[..], false), (&["4"][..], true)] {
                let result = run(dir, inputs, by_file);
                assert_eq!(result.status.code(), Some(1), "{result:?}");
                assert!(String::from_utf8_lossy(&result.stderr).contains("mixed"));
                unpublished(dir);
            }
        }
    }

    #[test]
    fn directory_is_sorted_by_name_in_place_with_duplicates() {
        let tmp = workspace();
        let dir = tmp.path();
        fs::create_dir_all(dir.join("4/5")).unwrap();
        fs::write(dir.join("4/5/6.fq"), "").unwrap();
        for (name, desc) in [("9.fa", "9"), ("4/2.FA", "2"), ("4/10.pep", "10")] {
            fs::write(dir.join(name), fasta(desc)).unwrap();
        }
        let result = run(dir, &["9.fa", "4", "9.fa", "4"], true);
        assert!(result.status.success(), "{result:?}");
        let expected = [fasta("9"), fasta("10"), fasta("2")].concat().repeat(2);
        assert_eq!(fs::read(dir.join("out/0")).unwrap(), expected.as_bytes());
    }
}
