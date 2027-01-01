use seq_here::extract::{ExtractExplain, ExtractSegment};
use seq_here::process::ConvertCombine;
use seq_here::utils::{self, FileType};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
#[cfg(feature = "cli")]
use std::process::{Command, Output};
use tempfile::{TempDir, tempdir_in};

fn workspace() -> TempDir {
    tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap()
}

#[cfg(feature = "cli")]
fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_seq-here"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

#[cfg(feature = "cli")]
fn rejected(output: Output) {
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(!output.stderr.is_empty());
    assert!(!String::from_utf8_lossy(&output.stdout).contains("MERGE_COMPLETE"));
}

#[cfg(feature = "cli")]
#[test]
fn info_csv_is_one_table_and_format_options_are_checked() {
    let tmp = workspace();
    let dir = tmp.path();
    fs::create_dir(dir.join("inputs")).unwrap();
    for name in ["one", "inputs/b,中文", "inputs/a"] {
        fs::write(dir.join(name), "").unwrap();
    }
    for (format, flags, header) in [
        (
            "fa",
            &[][..],
            "file,id,seq_type,description,length,gc_content",
        ),
        ("fq", &[][..], "file,id,description,length,quality_length"),
        ("gff", &[][..], "file,field,value,count"),
        ("gff", &["--type", "gtf"][..], "file,field,value,count"),
        ("gff", &["-t", "gff3"][..], "file,field,value,count"),
    ] {
        let mut args = vec!["info", format, "one,inputs", "--output-type", "csv"];
        args.extend(flags);
        let output = run(dir, &args);
        assert!(output.status.success(), "{output:?}");
        assert!(output.stdout.is_empty() && output.stderr.is_empty());
        let path = dir.join("info_fetch.csv");
        let mut table = csv::Reader::from_path(&path).unwrap();
        assert_eq!(
            table.headers().unwrap().iter().collect::<Vec<_>>(),
            header.split(',').collect::<Vec<_>>()
        );
        assert_eq!(table.records().count(), 0);
        drop(table);
        fs::remove_file(path).unwrap();
    }
    let bad = run(dir, &["info", "gff", "one", "--type", "gff2", "-o", "csv"]);
    assert_eq!(bad.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&bad.stderr).contains("gff2"));
    assert!(!dir.join("info_fetch.csv").exists());
    let help = run(dir, &["info", "gff", "--help"]);
    assert!(help.status.success());
    for option in [
        "--type",
        "gff3",
        "gtf",
        "--output-type",
        "info_fetch.csv",
        "info_fetch.txt",
    ] {
        assert!(String::from_utf8_lossy(&help.stdout).contains(option));
    }
    assert!(
        run(dir, &["info", "fa", "one", "inputs", "-o", "file"])
            .status
            .success()
    );
    let text = fs::read_to_string(dir.join("info_fetch.txt")).unwrap();
    assert!(text.find("one").unwrap() < text.find("inputs").unwrap());
    assert!(text.find("a' Total").unwrap() < text.find("b,中文' Total").unwrap());
}

#[cfg(feature = "cli")]
#[test]
fn same_path_is_not_truncated() {
    let tmp = workspace();
    let dir = tmp.path();
    fs::write(dir.join("one.txt"), "01 first").unwrap();
    let output = run(dir, &["process", "combine", "one.txt", "-o", "./one.txt"]);
    assert_eq!(fs::read(dir.join("one.txt")).unwrap(), b"01 first");
    rejected(output);
}

#[cfg(feature = "cli")]
#[test]
fn old_output_inside_input_directory_is_not_reused() {
    let tmp = workspace();
    let dir = tmp.path();
    fs::write(dir.join("one.txt"), "01 first").unwrap();
    fs::write(dir.join("combined"), "old output").unwrap();
    let output = run(dir, &["process", "combine", "."]);
    assert_eq!(fs::read(dir.join("combined")).unwrap(), b"old output");
    assert_eq!(fs::read(dir.join("one.txt")).unwrap(), b"01 first");
    rejected(output);
}

#[cfg(feature = "cli")]
#[test]
fn explicit_order_and_sorted_directory_are_repeatable() {
    let tmp = workspace();
    let dir = tmp.path();
    fs::create_dir_all(dir.join("parts/ignored")).unwrap();
    let block: String = (0..300)
        .map(|i| format!("03 block {i:03} {}\r\n", "x".repeat(64 * 1024)))
        .collect();
    fs::write(dir.join("parts/z.txt"), &block).unwrap();
    fs::write(dir.join("parts/a.txt"), "02\n").unwrap();
    fs::write(dir.join("parts/ignored/x"), "not included").unwrap();
    fs::write(dir.join("start"), "01 无换行").unwrap();
    fs::write(dir.join("empty"), "").unwrap();
    let expected = format!("01 无换行02\n{block}01 无换行");
    for name in ["first.txt", "second.txt", "no-extension"] {
        let output = run(
            dir,
            &["process", "combine", "start,parts,empty,start", "-o", name],
        );
        assert!(output.status.success(), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stdout).contains("MERGE_COMPLETE"));
        assert!(fs::read(dir.join(name)).unwrap() == expected.as_bytes());
    }
}

#[cfg(feature = "cli")]
#[test]
fn missing_inputs_empty_directory_and_bad_parent_fail() {
    let tmp = workspace();
    let dir = tmp.path();
    fs::write(dir.join("one.txt"), "01 first").unwrap();
    fs::create_dir(dir.join("empty")).unwrap();
    for inputs in ["one.txt,missing", "empty"] {
        rejected(run(dir, &["process", "combine", inputs]));
        assert!(!dir.join("combined").exists());
    }
    rejected(run(
        dir,
        &["process", "combine", "one.txt", "-o", "one.txt/out"],
    ));
    assert_eq!(fs::read(dir.join("one.txt")).unwrap(), b"01 first");
}

#[cfg(feature = "cli")]
#[test]
fn fixed_outputs_and_segment_reject_existing_names_before_reading() {
    let tmp = workspace();
    let dir = tmp.path();
    for (mode, name) in [("file", "info_fetch.txt"), ("csv", "info_fetch.csv")] {
        fs::write(dir.join(name), "01 original").unwrap();
        let result = run(dir, &["info", "fa", name, "-o", mode]);
        assert!(String::from_utf8_lossy(&result.stderr).contains("Refusing to overwrite"));
        rejected(result);
        assert_eq!(fs::read(dir.join(name)).unwrap(), b"01 original");
    }
    let help = run(dir, &["extract", "segment", "--help"]);
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("--start"));
    fs::write(dir.join("id_extracted_segment"), "02 saved").unwrap();
    let result = run(dir, &["extract", "segment", "info_fetch.txt", "-s", "01"]);
    assert!(String::from_utf8_lossy(&result.stderr).contains("Refusing to overwrite"));
    rejected(result);
    assert_eq!(
        fs::read(dir.join("id_extracted_segment")).unwrap(),
        b"02 saved"
    );
}

#[cfg(feature = "cli")]
#[test]
fn batch_rejects_duplicate_and_late_conflicts_before_writing() {
    let tmp = workspace();
    let dir = tmp.path();
    for folder in ["left", "right"] {
        fs::create_dir(dir.join(folder)).unwrap();
        fs::write(dir.join(folder).join("same.txt"), folder).unwrap();
    }
    fs::write(dir.join("notes.txt"), "01 notes").unwrap();
    let batch = |inputs: &str| {
        run(
            dir,
            &[
                "extract",
                "explain",
                "--seq",
                inputs,
                "--gff",
                "notes.txt",
                "-o",
                "out",
            ],
        )
    };
    let result = batch("left/same.txt,right/same.txt");
    assert!(String::from_utf8_lossy(&result.stderr).contains("Duplicate output"));
    rejected(result);
    assert!(!dir.join("out").exists());

    fs::create_dir(dir.join("out")).unwrap();
    fs::write(dir.join("out/same.txt"), "old").unwrap();
    let result = batch("notes.txt,left/same.txt");
    assert!(String::from_utf8_lossy(&result.stderr).contains("Refusing to overwrite"));
    rejected(result);
    assert_eq!(dir.join("out").read_dir().unwrap().count(), 1);
    assert_eq!(fs::read(dir.join("out/same.txt")).unwrap(), b"old");
    assert_eq!(fs::read(dir.join("left/same.txt")).unwrap(), b"left");
    assert_eq!(fs::read(dir.join("right/same.txt")).unwrap(), b"right");
}

#[test]
fn library_combines_same_basenames_and_discards_partial_work() {
    let tmp = workspace();
    let dir = tmp.path();
    let a = dir.join("one/file.txt");
    let b = dir.join("two/file.txt");
    fs::create_dir(dir.join("one")).unwrap();
    fs::create_dir(dir.join("two")).unwrap();
    fs::write(&a, "01\r\n").unwrap();
    fs::write(&b, "02").unwrap();
    let out = dir.join("result");
    let combine = |files| ConvertCombine::try_combine_all(files, out.clone());
    assert!(combine(vec![]).is_err());
    for bad in [dir.join("absent"), dir.join("one")] {
        assert!(combine(vec![a.clone(), bad]).is_err());
        assert!(!out.exists());
        assert_eq!(dir.read_dir().unwrap().count(), 2);
    }
    combine(vec![b.clone(), a.clone(), b.clone()]).unwrap();
    assert_eq!(
        combine(vec![a.clone()]).unwrap_err().kind(),
        ErrorKind::AlreadyExists
    );
    #[expect(deprecated, reason = "the legacy wrapper must not overwrite output")]
    ConvertCombine::combine_all(vec![a.clone()], out.clone());
    assert_eq!(fs::read(&out).unwrap(), b"0201\r\n02");

    let err = ExtractExplain::try_extract(vec![a, b], vec![], dir.join("batch"), None).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::AlreadyExists);
    assert!(!dir.join("batch").exists());
}

#[test]
fn library_helpers_and_legacy_calls_leave_existing_files_intact() {
    let tmp = workspace();
    let path = tmp.path().join("nested/old.txt");
    utils::try_create_file_with_dir(&path).unwrap();
    fs::write(&path, "01 saved").unwrap();
    assert_eq!(
        utils::try_write_file(&path, "replacement")
            .unwrap_err()
            .kind(),
        ErrorKind::AlreadyExists
    );
    assert_eq!(
        utils::try_create_file_with_dir(&path).unwrap_err().kind(),
        ErrorKind::AlreadyExists
    );
    #[expect(
        deprecated,
        reason = "verify the old wrappers still refuse to overwrite"
    )]
    {
        utils::write_file(&path, "other");
        utils::create_file_with_dir(&path);
        ExtractSegment::extract_id(vec![path.clone()], "01".into(), path.clone(), None, None);
    }
    assert_eq!(fs::read(&path).unwrap(), b"01 saved");
    let empty = tmp.path().join("empty.txt");
    utils::try_create_file_with_dir(&empty).unwrap();
    assert_eq!(fs::read(&empty).unwrap(), b"");
    assert_eq!(
        utils::try_write_file(&empty, "replacement")
            .unwrap_err()
            .kind(),
        ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(&empty).unwrap(), b"");
    let new = tmp.path().join("new.txt");
    utils::try_write_file(&new, "02 new").unwrap();
    assert_eq!(fs::read(new).unwrap(), b"02 new");
}

#[test]
fn extension_names_and_supported_file_types_are_distinct() {
    fn check_traits<T: std::fmt::Debug + Copy + Eq + std::hash::Hash>() {}
    check_traits::<FileType>();
    for (name, label, kind) in [
        ("sample.FA", "fasta", FileType::Fasta),
        ("sample.FasTq", "fastq", FileType::Fastq),
        ("sample.gff3", "gff", FileType::Gff),
        ("sample.GfF3", "gff", FileType::Gff),
        ("sample.GTF", "gff", FileType::Unknown),
        ("sample.BED", "bed", FileType::Unknown),
        ("sample.Sam", "sam", FileType::Unknown),
        ("sample.bAm", "bam", FileType::Unknown),
    ] {
        let path = Path::new(name).to_path_buf();
        assert_eq!(utils::try_file_type_ext(&path).unwrap(), label, "{name}");
        assert_eq!(FileType::infer_file_type(&path), kind, "{name}");
    }
    let path = Path::new("sample.pep").to_path_buf();
    assert_eq!(FileType::infer_file_type(&path), FileType::Fasta);
    assert!(utils::try_file_type_ext(&path).is_err());
}

#[cfg(feature = "cli")]
#[test]
fn hard_link_is_not_overwritten_and_existing_directory_uses_default_name() {
    let tmp = workspace();
    let dir = tmp.path();
    fs::create_dir(dir.join("out")).unwrap();
    fs::write(dir.join("first"), "01 original").unwrap();
    fs::hard_link(dir.join("first"), dir.join("alias")).unwrap();
    rejected(run(dir, &["process", "combine", "first", "-o", "alias"]));
    assert_eq!(fs::read(dir.join("first")).unwrap(), b"01 original");
    let args = ["process", "combine", "first", "-o", "out"];
    assert!(run(dir, &args).status.success());
    rejected(run(dir, &args));
    assert_eq!(fs::read(dir.join("out/combined")).unwrap(), b"01 original");
}

#[cfg(windows)]
#[cfg(feature = "cli")]
#[test]
fn locked_second_input_does_not_publish_the_first() {
    use std::os::windows::fs::OpenOptionsExt;
    let tmp = workspace();
    let dir = tmp.path();
    fs::write(dir.join("first"), "01 original").unwrap();
    fs::write(dir.join("second"), "02 locked").unwrap();
    let _lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(dir.join("second"))
        .unwrap();
    rejected(run(dir, &["process", "combine", "first,second"]));
    assert_eq!(dir.read_dir().unwrap().count(), 2);
    assert!(!dir.join("combined").exists());
}

#[cfg(unix)]
#[cfg(feature = "cli")]
#[test]
fn dangling_link_is_not_an_available_destination() {
    let tmp = workspace();
    let dir = tmp.path();
    fs::write(dir.join("first"), "01 original").unwrap();
    std::os::unix::fs::symlink("missing", dir.join("combined")).unwrap();
    rejected(run(dir, &["process", "combine", "first"]));
    assert!(dir.join("combined").is_symlink());
    assert!(!dir.join("missing").exists());
}
