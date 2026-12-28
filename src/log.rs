// SPDX-License-Identifier: GPL-3.0-only
// With an additional permission for SimConnect (GPL section 7): see SIMCONNECT-PERMISSION.txt.

//! What the sim says and what we send it, written down: how a problem on someone's PC is understood, above all on a sim we
//! couldn't check. Two files in SideStick's own logs folder, this run's (`msfs.log`) and the one before (`msfs-before.log`): after a
//! crash SideStick starts us again within seconds, so the run that crashed is the one before. Each has a most: past it, its older half goes.
//!
//! The user's name is never written: what follows `Users\` in a path is cut. Nothing is sent anywhere. Run from elsewhere than
//! SideStick's add-ons folder (a tool run by hand prints what it does), there's no log.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

const NOW: &str = "msfs.log";
const BEFORE: &str = "msfs-before.log";
/// The most a file weighs: about six hours of flight.
const MOST: usize = 5 * 1024 * 1024;

/// This run's log.
#[derive(Debug)]
pub struct Log {
    to: Option<To>,
    start: Instant,
}

#[derive(Debug)]
struct To {
    path: PathBuf,
    file: File,
    size: usize,
    most: usize,
}

impl Log {
    /// Opens this run's file, the last run's kept as the one before. One that can't be opened writes nowhere: it never stops the
    /// add-on.
    pub fn open() -> Self {
        let exe = std::env::current_exe().ok();
        Self::at(exe.as_deref().and_then(folder), MOST)
    }

    fn at(folder: Option<PathBuf>, most: usize) -> Self {
        let mut log = Self {
            to: folder.and_then(|f| To::new(&f, most)),
            start: Instant::now(),
        };
        log.line(&format!(
            "--- started, version {}",
            env!("CARGO_PKG_VERSION")
        ));
        log
    }

    /// One line, its time since the start before it.
    pub fn line(&mut self, text: &str) {
        let t = self.start.elapsed().as_secs_f64();
        if let Some(to) = &mut self.to {
            // A log that can't be written any more (a full disk) says nothing: the flight goes on.
            let _ = to.write(&format!("{t:10.3} {}\n", without_user(text)));
        }
    }
}

impl To {
    fn new(folder: &Path, most: usize) -> Option<Self> {
        std::fs::create_dir_all(folder).ok()?;
        let path = folder.join(NOW);
        // Over the one before. Refused (open in an editor): this run's still starts afresh.
        let _ = std::fs::rename(&path, folder.join(BEFORE));
        let file = File::create(&path).ok()?;
        Some(Self {
            path,
            file,
            size: 0,
            most,
        })
    }

    fn write(&mut self, line: &str) -> std::io::Result<()> {
        if self.size + line.len() > self.most {
            self.halve()?;
        }
        self.file.write_all(line.as_bytes())?;
        self.size += line.len();
        Ok(())
    }

    /// Its older half goes: the end is what tells how a run went.
    fn halve(&mut self) -> std::io::Result<()> {
        let all = std::fs::read(&self.path)?;
        let from = all.len().saturating_sub(self.most / 2);
        // From the start of a line.
        let from =
            (all[from..].iter().position(|&b| b == b'\n')).map_or(all.len(), |n| from + n + 1);
        let mut kept = b"... what came before is gone: the file was full\n".to_vec();
        kept.extend_from_slice(&all[from..]);
        self.file = File::create(&self.path)?;
        self.file.write_all(&kept)?;
        self.size = kept.len();
        Ok(())
    }
}

/// SideStick's logs folder, from our exe's place in it: `SideStick\addons\<our folder>\msfs-telemetry.exe`.
fn folder(exe: &Path) -> Option<PathBuf> {
    let named = |p: &Path, name: &str| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name));
    let addons = exe.parent()?.parent()?;
    let app = addons.parent()?;
    (named(addons, "addons") && named(app, "SideStick")).then(|| app.join("logs"))
}

/// The text with the name of the user's folder cut from each path in it (`C:\Users\…\`), written either way, any case.
fn without_user(text: &str) -> String {
    const USERS: &str = "users";
    let slash = |c: char| c == '\\' || c == '/';
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        let at = rest.char_indices().find_map(|(i, c)| {
            let after = &rest[i + c.len_utf8()..];
            let name = after.get(..USERS.len())?;
            let end = after[USERS.len()..].chars().next()?;
            (slash(c) && name.eq_ignore_ascii_case(USERS) && slash(end))
                .then(|| i + c.len_utf8() + USERS.len() + end.len_utf8())
        });
        let Some(at) = at else { break };
        let (kept, name) = rest.split_at(at);
        out.push_str(kept);
        out.push('…');
        // A name may hold spaces: up to the next folder, or the end of what's quoted.
        rest = name
            .find(|c| slash(c) || c == '"')
            .map_or("", |n| &name[n..]);
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test's own folder, gone at its end.
    struct Here(PathBuf);

    impl Here {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("msfs-log-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Self(dir)
        }
        fn read(&self, file: &str) -> String {
            std::fs::read_to_string(self.0.join(file)).unwrap_or_default()
        }
    }

    impl Drop for Here {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_last_run_and_the_one_before_are_kept() {
        let here = Here::new("runs");
        for run in ["first", "crashed", "again"] {
            Log::at(Some(here.0.clone()), MOST).line(run);
        }
        assert!(here.read(NOW).contains("again") && !here.read(NOW).contains("crashed"));
        assert!(here.read(BEFORE).contains("crashed") && !here.read(BEFORE).contains("first"));
        assert_eq!(std::fs::read_dir(&here.0).unwrap().count(), 2);
    }

    #[test]
    fn a_full_file_keeps_its_end() {
        let here = Here::new("full");
        let most = 2000;
        let mut log = Log::at(Some(here.0.clone()), most);
        for i in 0..500 {
            log.line(&format!("line {i}"));
            assert!(here.read(NOW).len() <= most, "line {i}");
        }
        let text = here.read(NOW);
        assert!(text.starts_with("... what came before is gone"));
        assert!(text.ends_with("line 499\n") && text.contains("line 480\n"));
        assert!(
            text.lines().skip(1).all(|l| l.contains(" line ")),
            "whole lines"
        );
    }

    #[test]
    fn it_goes_with_sidesticks_logs_only_from_its_add_ons_folder() {
        let from = |parts: &[&str]| folder(&parts.iter().collect::<PathBuf>());
        let exe = "msfs-telemetry.exe";
        let logs: PathBuf = ["x", "SideStick", "logs"].iter().collect();
        assert_eq!(from(&["x", "SideStick", "addons", "msfs", exe]), Some(logs));
        assert_eq!(from(&["x", "target", "debug", exe]), None);
        assert_eq!(from(&["x", "Other", "addons", "msfs", exe]), None);
        assert_eq!(from(&[exe]), None);
        // Nowhere to write: nothing happens.
        Log::at(None, MOST).line("x");
    }

    #[test]
    fn the_users_name_is_cut() {
        for (said, written) in [
            (r"C:\Users\Ann\AppData\x.FLT", r"C:\Users\…\AppData\x.FLT"),
            (r"c:\users\Jean Paul\appdata", r"c:\users\…\appdata"),
            (
                "d:/USERS/Zoé/a and C:/Users/Ann/b",
                "d:/USERS/…/a and C:/Users/…/b",
            ),
            (r#"open "C:\Users\Ann" now"#, r#"open "C:\Users\…" now"#),
            (r"C:\Users\Ann", r"C:\Users\…"),
            (
                r"E:\MSFS\Community\users.txt",
                r"E:\MSFS\Community\users.txt",
            ),
            (r"C:\Users\", r"C:\Users\…"),
            ("GEAR HANDLE POSITION 1", "GEAR HANDLE POSITION 1"),
            ("", ""),
        ] {
            assert_eq!(without_user(said), written);
        }
    }
}
