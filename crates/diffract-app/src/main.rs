// No console window beside the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let files = std::env::args_os().skip(1).map(PathBuf::from);
    // macOS may pass its own arguments, such as -psn_0_12345.
    let files = files.filter(|path| !path.to_string_lossy().starts_with('-'));
    match diffract::run(files.collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Diffract could not start: {error:#}");
            let message = format!("Diffract could not start.\n\n{error:#}");
            rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Error)
                .set_title("Diffract")
                .set_description(message)
                .show();
            ExitCode::FAILURE
        }
    }
}
