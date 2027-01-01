# Contributing to seq-here · 参与贡献

English and Chinese are welcome. Follow the [Bio-Here contribution guide](https://github.com/bio-here/.github/blob/main/CONTRIBUTING.md) for privacy and review guidelines. Use small, invented text files in reports. Do not attach research data or credentials. Report security concerns privately.

欢迎用中文或英文反馈。请用虚构文本复现问题，勿上传研究数据或凭据，安全问题请私下反馈。

## Submit a change

1. Create a branch from `dev` in your fork. Open a pull request against `bio-here/seq-here:dev`, not `main`.
2. Explain the file operation you need and what the CLI or Rust caller should observe. For a new interface, describe the consumer that needs it.
3. Add a focused test for changed behavior. For output changes, check file contents and what happens when the destination already exists.
4. Run `cargo test --locked` and `cargo doc --locked --no-deps` with the default features, `--no-default-features` and `--all-features`. Set `RUSTDOCFLAGS="-D warnings"` for the documentation builds. For dependency changes, also test with Rust 1.87.0 with and without the CLI. List checks you skipped.
5. Describe any change to file handling, CLI flags or public APIs in the pull request. Update the relevant examples and migration notes.

从 `dev` 创建分支，PR 也指向 `dev`。请说明实际使用场景、兼容性影响、测试结果及未执行的检查。涉及文件写入时，请验证已有输出不会被意外覆盖。
