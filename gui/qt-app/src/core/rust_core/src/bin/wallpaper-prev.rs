//! Step through the image cards of the active wallpaper theme.

use std::process::ExitCode;

use kolira_core::wallpaper::manager::{cycle, CycleOutcome};

fn main() -> ExitCode {
    match cycle(-1) {
        Ok(CycleOutcome::Empty) => ExitCode::FAILURE,
        Ok(CycleOutcome::Applied) => ExitCode::SUCCESS,
        Ok(CycleOutcome::Preview(path)) => {
            println!("{path}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("wallpaper-prev: {error:#}");
            ExitCode::FAILURE
        }
    }
}
