//! Compatibility diagnostics. File APIs return errors to the caller.
#[cfg(feature = "cli")]
use colored::Colorize;
use std::io::{self, Write};

/// Best-effort diagnostic, including when the host has closed stderr.
pub fn e_println(e_type: &str, e_msg: &str) {
    #[cfg(not(feature = "cli"))]
    let _ = writeln!(io::stderr().lock(), "Error<{e_type}>: {e_msg}");
    #[cfg(feature = "cli")]
    let _ = writeln!(
        io::stderr().lock(),
        "{}<{}>: {}",
        "Error".red().bold(),
        e_type.yellow(),
        e_msg
    );
}

pub fn ok_println(tip: &str, msg: &str) {
    #[cfg(not(feature = "cli"))]
    let _ = writeln!(io::stdout().lock(), "OK<{tip}>: {msg}");
    #[cfg(feature = "cli")]
    let _ = writeln!(
        io::stdout().lock(),
        "{}<{}>: {}",
        "OK".green().bold(),
        tip.yellow(),
        msg
    );
}
