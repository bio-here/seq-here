//! Compatibility diagnostics. File APIs return errors to the caller.
use colored::Colorize;
use std::io::{self, Write};

/// Explicitly terminates the process. Retained only for callers of the old `!` API.
/// No seq-here file operation calls this function.
#[deprecated(note = "return an error to the caller; decide the exit code in main")]
pub fn e_exit(e_type: &str, e_msg: &str, code: i32) -> ! {
    e_println(e_type, e_msg);
    std::process::exit(code);
}

/// Best-effort diagnostic, including when the host has closed stderr.
pub fn e_println(e_type: &str, e_msg: &str) {
    let _ = writeln!(
        io::stderr().lock(),
        "{}<{}>: {}",
        "Error".red().bold(),
        e_type.yellow(),
        e_msg
    );
}

pub fn ok_println(tip: &str, msg: &str) {
    let _ = writeln!(
        io::stdout().lock(),
        "{}<{}>: {}",
        "OK".green().bold(),
        tip.yellow(),
        msg
    );
}
