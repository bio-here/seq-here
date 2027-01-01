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
