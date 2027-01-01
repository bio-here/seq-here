# Release seq-here

## Rehearse the downloads

Push to `dev` or run the [release workflow](.github/workflows/release.yml) manually on `dev` or `main`. Windows x64 and Linux x64 must pass. Each native runner checks the files in its archive and runs the extracted CLI. The Linux runner also runs a Cargo publishing dry run.

The [Apple Silicon workflow](.github/workflows/macos.yml) runs independently. If its tested download is ready for the same commit and ref, the kit includes it. Otherwise check the separate run for details. A queued or failed Mac build does not block either required package. Late downloads never replace published files.

Download `release-kit` from the Actions run within 14 days. Extract the outer ZIP. From that directory, use `sha256sum -c SHA256SUMS` or `shasum -a 256 -c SHA256SUMS` on macOS. Read `NOTES.md`. Each download must include the executable, `LICENSE`, `README.md` and `CHANGELOG.md`.

## Prepare the 0.3.0 release

Keep the current development version until the release is approved. Before tagging:

- [ ] Set the package version in `Cargo.toml` and the `seq-here` entry in `Cargo.lock` to `0.3.0`. Check `seq-here --version` from the release build.
- [ ] Move all development notes in `CHANGELOG.md` into a new first entry headed `## 0.3.0`. Keep the historical `## 0.2.0` entry intact. Review the single-format restriction, record order, other breaking changes and ten deprecations. Keep both 0.2.0 warnings visible to users of that version.
- [ ] Check the GFF3 regressions in `tests/segment_io.rs` in CLI and library-only builds. Verify attribute key order, value order, duplicates and escapes. Check that literal quotes survive and that quoted fields spanning rows never publish a partial file.
- [ ] Update the README release link, minimum Rust version, migration wording and citation. Replace the checkout-only dependency with `seq-here = { version = "0.3", default-features = false }`. Check the default CLI installation and both library modes. Test the versioned example against the registry after publishing the crate.
- [ ] Check `CITATION.cff` as described below. Prepare matching English and Chinese guides, download links and BibTeX for the website. Switch public links only after the corresponding release is available.
- [ ] Review the release rehearsal for the intended commit. Confirm the Windows and Linux results, the publishing dry run and the checksum list. The optional Mac archive can only come from the matching run.

## Create a draft

1. Check the migration notes, CSV schema and library compatibility. Confirm the minimum Rust version check passed for the checked-in lockfile.
2. Match the versions in `Cargo.toml` and `Cargo.lock`. Change the first changelog heading to `## X.Y.Z`, without `(unreleased)`.
3. Merge the reviewed commit into `main`. Create a new tag `vX.Y.Z` at that commit. The historical `v_0.1.0` does not set the new naming convention.
4. A new tag runs the checks and prepares a **draft** only. Review both required archives, any included macOS archive, checksums, tag and notes before publishing the GitHub release by hand. Never move a tag or replace published files. Inspect any existing draft before retrying.

## Check the Zenodo archive

Before tagging, validate [CITATION.cff](CITATION.cff) against the new version. Check the author, MIT license and versioned links. Omit the previous commit, date and DOI if their replacements are unknown. Do not use a placeholder DOI.

Publishing the GitHub release triggers the [Zenodo integration](https://help.zenodo.org/docs/vcs/enable-repository/). Check that the published archive matches this tag. Verify the version DOI before adding it to the citation file, README and versioned BibTeX in a follow-up commit. Use the concept DOI for the project as a whole. If archiving fails, check the integration before retrying. Do not move a tag, republish the release or upload a duplicate.

## Publish the crate separately

Configure the `crates-io` GitHub environment with required reviewers and allow only `main`. On crates.io, register `bio-here/seq-here`, `publish.yml` and that environment as a [trusted publisher](https://crates.io/docs/trusted-publishing). Do not add a permanent registry key.

After publishing the GitHub release, run [Publish crate after review](.github/workflows/publish.yml) from `main`. Enter `vX.Y.Z` and `seq-here@X.Y.Z`. Check the exact commit in the dry run summary before approving the environment job. The preflight stops if reviewers are missing. Publishing to crates.io is irreversible for this version.
