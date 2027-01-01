//! Consumer crate: only public imports, no catch_unwind or process exit hooks.
use seq_here::extract::{ExtractExplain, ExtractSegment};
use seq_here::info::{InfoFa, InfoFetcher, InfoFq, InfoGff, InfoOutput};
use seq_here::process::ConvertCombine;
use seq_here::utils;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::{env, fs};

// A third-party implementation of the original text-only interface.
struct Legacy;
impl InfoFetcher for Legacy {
    fn info(_: Vec<PathBuf>, _: Vec<String>) -> String {
        "human text only".into()
    }
}
impl InfoOutput for Legacy {}

fn check<T>(result: io::Result<T>, kind: ErrorKind, context: &str) {
    let error = result.err().expect("operation should have failed");
    assert_eq!(error.kind(), kind, "{error}");
    assert!(error.to_string().contains(context), "{error}");
}

// Keep this consumer in its own integration-test executable: info uses cwd.
#[test]
fn host_recovers_and_reuses_the_library() -> io::Result<()> {
    let tmp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR"))?;
    let previous = env::current_dir()?;
    env::set_current_dir(tmp.path())?;
    let result = exercise_host();
    env::set_current_dir(previous)?;
    result
}

fn exercise_host() -> io::Result<()> {
    use ErrorKind::{AlreadyExists, InvalidInput, NotFound};
    let missing = || vec![PathBuf::from("missing.fa")];
    let empty = || vec![PathBuf::from("empty")];
    fs::write("empty", "")?;
    fs::write("saved", "01 original")?;
    for name in ["no-extension", "unknown.txt", "trailing."] {
        let error = utils::try_file_type_ext(Path::new(name)).unwrap_err();
        assert_eq!(
            error.downcast_ref::<io::Error>().unwrap().kind(),
            InvalidInput
        );
        assert!(error.to_string().contains(name));
    }
    #[cfg(unix)]
    let invalid = {
        use std::os::unix::ffi::OsStringExt;
        PathBuf::from(std::ffi::OsString::from_vec(b"bad.\xff".to_vec()))
    };
    #[cfg(windows)]
    let invalid = {
        use std::os::windows::ffi::OsStringExt;
        PathBuf::from(std::ffi::OsString::from_wide(&[49, 46, 0xd800]))
    };
    #[cfg(any(unix, windows))]
    {
        assert!(utils::try_file_type_ext(&invalid).is_err());
        #[expect(deprecated, reason = "check the old extension heuristic")]
        let guessed_directory = utils::is_directory_path(&invalid);
        assert!(!guessed_directory);
    }
    check(utils::try_write_file("saved", "02"), AlreadyExists, "saved");
    check(
        utils::try_create_file_with_dir(Path::new("saved")),
        AlreadyExists,
        "saved",
    );
    check(
        utils::try_write_file("absent/report", "02"),
        NotFound,
        "report",
    );
    assert!(!Path::new("absent").exists());
    check(
        ConvertCombine::try_combine_all(missing(), "out".into()),
        NotFound,
        "missing.fa",
    );
    check(InfoFa::try_info(missing(), vec![]), NotFound, "missing.fa");
    check(
        InfoFq::try_by_file(missing(), vec![]),
        NotFound,
        "missing.fa",
    );
    fs::write("invalid.fq", "not a record\n")?;
    check(
        InfoFq::try_info(vec!["invalid.fq".into()], vec![]),
        ErrorKind::InvalidData,
        "invalid.fq",
    );
    check(
        InfoGff::try_by_println(missing(), vec!["gtf".into()]),
        NotFound,
        "missing.fa",
    );
    check(
        InfoGff::try_info(empty(), vec!["gff2".into()]),
        InvalidInput,
        "gff3",
    );
    check(
        InfoFa::try_by_csv(vec!["empty".into(), "missing.fa".into()], vec![]),
        NotFound,
        "missing.fa",
    );
    check(InfoFq::try_by_csv(vec![], vec![]), InvalidInput, "No input");
    check(
        Legacy::try_by_csv(empty(), vec![]),
        ErrorKind::Unsupported,
        "CSV",
    );
    assert_eq!(Legacy::try_info(empty(), vec![])?, "human text only");
    assert!(InfoFa::info(missing(), vec![]).is_empty());
    #[expect(deprecated, reason = "exercise the legacy reporting wrapper")]
    InfoFa::by_file(missing(), vec![]);
    assert!(!Path::new("info_fetch.csv").exists());
    assert!(!Path::new("info_fetch.txt").exists());
    check(
        ExtractSegment::try_extract_id(missing(), "01".into(), "out".into(), None, None),
        NotFound,
        "missing.fa",
    );
    check(
        ExtractSegment::try_extract_id_files(
            empty(),
            "absent.txt".into(),
            "out".into(),
            None,
            None,
        ),
        NotFound,
        "absent.txt",
    );
    check(
        ExtractExplain::try_extract(missing(), empty(), "batch".into(), None),
        NotFound,
        "missing.fa",
    );
    assert_eq!(fs::read_dir("batch")?.count(), 0);
    assert!(!Path::new("out").exists());
    assert_eq!(fs::read("saved")?, b"01 original");

    // Success in this same host after both fallible and legacy failures.
    InfoFa::try_by_csv(empty(), vec![])?;
    check(
        InfoFq::try_by_csv(empty(), vec![]),
        AlreadyExists,
        "info_fetch.csv",
    );
    assert_eq!(
        fs::read_to_string("info_fetch.csv")?,
        "file,id,seq_type,description,length,gc_content\n"
    );
    InfoFq::try_by_file(empty(), vec![])?;
    assert!(fs::read_to_string("info_fetch.txt")?.contains("Total length/count : 0/0"));
    utils::try_write_file("note", "02 中文")?;
    ConvertCombine::try_combine_all(vec!["saved".into(), "note".into()], "out".into())?;
    assert_eq!(fs::read_to_string("out")?, "01 original02 中文");
    Ok(())
}
