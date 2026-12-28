// SPDX-License-Identifier: GPL-3.0-only
// With an additional permission for SimConnect (GPL section 7): see SIMCONNECT-PERMISSION.txt.

//! The names probe (IDEAS.md idea 12, point 4): double-clicked on a PC with MSFS 2024 (or 2020), the sim closed, it says
//! where the sim keeps its command names and how many of our events it names, **facts only** (folder and file names of
//! the sim's, counts, our event names; never a word of the sim's text nor a path of the user's). Printed, and written as
//! `msfs-names-probe-report.txt` beside the exe (on the Desktop when it runs from inside a zip), so it can be sent as it
//! is. Needs no SimConnect. Not in the zip.

#[path = "../names.rs"]
mod names;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Where a panic happened, for the report: never its message, which can hold the text being read.
static PANICKED: Mutex<String> = Mutex::new(String::new());

fn main() {
    std::panic::set_hook(Box::new(|info| {
        if let (Ok(mut at), Some(l)) = (PANICKED.lock(), info.location()) {
            *at = format!("{}:{}", l.file(), l.line());
        }
    }));
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from).unwrap_or_default();
    let report = std::panic::catch_unwind(|| {
        names::report(
            &env("APPDATA"),
            &env("LOCALAPPDATA"),
            include_str!("../../catalogue.toml"),
        )
    })
    .unwrap_or_else(|_| {
        let at = PANICKED.lock().map(|a| a.clone()).unwrap_or_default();
        format!("SideStick's names probe stopped on an error of its own, at {at}\n")
    });
    println!("{report}");
    let exe = std::env::current_exe().ok();
    let beside = (exe.as_deref().and_then(Path::parent))
        // Opened inside a zip, Windows runs it from a temp folder it cleans up.
        .filter(|d| !d.starts_with(std::env::temp_dir()))
        .map(|d| (d.to_path_buf(), "beside this program"));
    let desktop = (env("USERPROFILE").join("Desktop"), "on your Desktop");
    let written = (beside.into_iter().chain([desktop]))
        .find_map(|(dir, place)| Some((write(&dir, &report)?, place)));
    match written {
        Some((name, place)) => println!("Written {place}: {name}"),
        None => println!("Couldn't write the report file: copy the text above instead."),
    }
    println!("Press Enter to close.");
    let _ = std::io::stdin().read_line(&mut String::new());
}

/// The report written in `dir` under a name not taken yet: that name. None: it can't be written there.
fn write(dir: &Path, report: &str) -> Option<String> {
    use std::io::Write;
    (1..100).find_map(|n| {
        let name = match n {
            1 => "msfs-names-probe-report.txt".to_string(),
            n => format!("msfs-names-probe-report-{n}.txt"),
        };
        let mut file = std::fs::File::create_new(dir.join(&name)).ok()?;
        file.write_all(report.as_bytes()).ok()?;
        Some(name)
    })
}
