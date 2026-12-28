// SPDX-License-Identifier: GPL-3.0-only
// With an additional permission for SimConnect (GPL section 7): see SIMCONNECT-PERMISSION.txt.

//! SideStick's Microsoft Flight Simulator add-on (IDEAS.md "The MSFS add-on, its first step"): reads the sim through
//! SimConnect and speaks SideStick's add-on wire on its stdout; it sends SideStick's commands (`send <key>` on its stdin, its
//! `list.rs` `COMMANDS`) to the sim (output to the game). `--send-check` sends its own tests, run by hand.
//!
//! - no arguments: as SideStick starts it, the wire on stdout until stdin closes;
//! - `--probe`: the units check (airspeed and altitude, each in two units, once a second), printed;
//! - `--needs <path>`: the `SimConnect.dll` the user pointed at ("Find it…"), an absolute path: loaded when the one
//!   beside the running sim isn't there or won't load (that one first: one add-on for 2020 and 2024, the right version);
//! - `--record <file>`: everything the sim says, in the recorder's lines (replayed by hand on the test PC).
//! - `--try <name>[|<unit>]` (with `--probe`, repeatable): a name of the user's, its value or the sim's exception printed.
//! - `--radios <aircraft>`: the radio check ([`radios`]), what each step did to every radio, then a look at the cockpit.
//! - `--gentle` (`--only <event>`, repeatable; `--try` names read beside): the throttles, 30 % at most, engines running ([`simconnect::gentle`]).
//! - `--write <name>[|<unit>] <number>` (repeatable, `--try` names read before and after): a name set directly, watched 3 s,
//!   put back ([`simconnect::write_names`]).
//! - `--send-check` (with `--needs` if need be): the send probe ([`send_check`]): sends to the sim and reads back what it moved,
//!   a flight loaded, on the ground. Printed.
//!
//! The design notes named here and there (IDEAS.md, an edge case like K11) are SideStick's:
//! <https://github.com/sidestick-gremlin/sidestick/tree/main/docs>.

#![cfg_attr(not(windows), allow(dead_code))]

mod held;
mod list;
mod log;
mod measure;
mod radios;
mod send_check;
#[cfg(windows)]
mod simconnect;
mod translate;
mod values;
mod watch;

use std::path::{Path, PathBuf};

/// The exit code saying "I can't find the file I need": SideStick's `NEEDS_ITS_FILE` (a test pins it: nothing of SideStick's
/// is linked in), not a crash: its card says "Can't find SimConnect" with "Find it…" (IDEAS.md "The MSFS add-on, its
/// first step", point 4 (c)).
pub const NEEDS_ITS_FILE: i32 = 3;

/// The exit code saying "the file I need is there but won't load" (a wrong version, a missing runtime): SideStick's
/// `CANT_LOAD_ITS_FILE`, its card "Can't load SimConnect".
pub const CANT_LOAD_ITS_FILE: i32 = 4;

/// The exit code when none of `dlls` loaded: one of them on disk (`on_disk`) means it's there but refused, which wins;
/// none there, not found. Decided by the file, not by the error: Windows says "not found" (126) both for a missing file
/// and for one whose own dependency is missing.
fn none_loaded(dlls: &[PathBuf], on_disk: impl Fn(&Path) -> bool) -> i32 {
    if dlls.iter().any(|d| on_disk(d)) {
        CANT_LOAD_ITS_FILE
    } else {
        NEEDS_ITS_FILE
    }
}

/// What to do with SimConnect this turn, from the DLL loaded (if any) and the ones to try ([`dlls`]).
#[derive(Debug, PartialEq, Eq)]
enum Load {
    /// Keep the one loaded: still a candidate, or none known this turn (the sim's path unreadable a moment, quitting).
    Keep,
    /// Try the candidates in order.
    Try,
    /// Nothing loaded, nothing to try: exit [`NEEDS_ITS_FILE`].
    Missing,
}

fn load(loaded: Option<&Path>, dlls: &[PathBuf]) -> Load {
    match loaded {
        Some(l) if dlls.is_empty() || dlls.iter().any(|d| d == l) => Load::Keep,
        _ if dlls.is_empty() => Load::Missing,
        _ => Load::Try,
    }
}

/// The `SimConnect.dll`s to try, in order: the one beside the running sim (its own version), then the user's pick.
fn dlls(sim_exe: Option<&Path>, needs: Option<&Path>) -> Vec<PathBuf> {
    let beside = sim_exe.map(|e| e.with_file_name("SimConnect.dll"));
    let mut dlls: Vec<PathBuf> = beside.into_iter().collect();
    dlls.extend(
        needs
            .filter(|n| !dlls.iter().any(|d| d == n))
            .map(Path::to_path_buf),
    );
    dlls
}

fn main() {
    #[cfg(windows)]
    {
        let mut options = simconnect::Options::default();
        let mut send_check = false;
        let mut measure: Option<String> = None;
        let mut radios: Option<String> = None;
        let mut axes_only = false;
        let mut force = false;
        let mut gentle = false;
        let mut only: Vec<String> = Vec::new();
        let mut seconds = 180;
        let mut lever: Option<PathBuf> = None;
        let mut writes: Vec<(String, String, f64)> = Vec::new();
        let mut args = std::env::args().skip(1).peekable();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--probe" => options.probe = true,
                "--send-check" => send_check = true,
                // Listens, sends nothing: which reading follows a lever the user moves.
                "--seconds" => {
                    seconds = args.next().and_then(|s| s.parse().ok()).unwrap_or(seconds);
                }
                "--watch-lever" => {
                    let file = args.next().unwrap_or_else(|| "lever.tsv".into());
                    lever = Some(PathBuf::from(file));
                }
                // The throttles, 30 % at most, engines running: which levers each moves.
                "--gentle" => gentle = true,
                // A name set directly, once, watched, then put back.
                "--write" => {
                    let (name, number) = (args.next(), args.next());
                    let write = name
                        .zip(number)
                        .and_then(|(n, v)| measure::write_arg(&n, &v));
                    let Some(write) = write else {
                        eprintln!(
                            "--write takes a name (its unit after a |, number by default) and a number"
                        );
                        std::process::exit(2);
                    };
                    writes.push(write);
                }
                // The measuring probe, on the aircraft named (for the report).
                "--measure" => {
                    let name = args.next_if(|a| !a.starts_with("--"));
                    measure = Some(name.unwrap_or_else(|| "an aircraft".into()));
                }
                // The radio check, on the aircraft named (for the report).
                "--radios" => {
                    let name = args.next_if(|a| !a.starts_with("--"));
                    radios = Some(name.unwrap_or_else(|| "an aircraft".into()));
                }
                // ... on a plane that isn't parked, engine off.
                "--force" => force = true,
                // ... only this event's pairs (repeatable).
                "--only" => only.extend(args.next()),
                // The send probe's axes only, slowly: for the eyes (which way each moves).
                "--axes-only" => axes_only = true,
                "--needs" => {
                    let path = args.next().map(PathBuf::from);
                    if !path.as_ref().is_some_and(|p| p.is_absolute()) {
                        eprintln!("--needs takes an absolute path to SimConnect.dll");
                        std::process::exit(2);
                    }
                    options.needs = path;
                }
                "--record" => options.record = args.next().map(Into::into),
                "--try" => {
                    let Some(arg) = args.next() else {
                        eprintln!("--try takes a name, and its unit after a | (number by default)");
                        std::process::exit(2);
                    };
                    let (name, unit) = arg.split_once('|').unwrap_or((&arg, "number"));
                    options.tries.push((name.trim().into(), unit.trim().into()));
                }
                other => {
                    eprintln!(
                        "unknown argument {other:?}: --probe, --send-check [--axes-only], --watch-lever <file> [--seconds <n>] [--try <name>|<unit>], --measure <aircraft> [--force] [--only <event>], --radios <aircraft> [--force], --gentle [--only <event>] [--try <name>], --write <name>[|unit] <number> [--try <name>] [--force], --needs <SimConnect.dll>, --record <file>, --try <name>[|unit]"
                    );
                    std::process::exit(2);
                }
            }
        }
        if let Some(file) = lever {
            simconnect::watch_lever(options.needs, &file, seconds, &options.tries);
            return;
        }
        if gentle {
            simconnect::gentle(options.needs, &options.tries, &only);
            return;
        }
        if !writes.is_empty() {
            simconnect::write_names(options.needs, &writes, &options.tries, force);
            return;
        }
        if let Some(aircraft) = measure {
            simconnect::measure(options.needs, aircraft, force, only);
            return;
        }
        if let Some(aircraft) = radios {
            simconnect::radios(options.needs, &aircraft, force);
            return;
        }
        if send_check {
            simconnect::send_check(options.needs, axes_only);
            return;
        }
        simconnect::run(options);
    }
    #[cfg(not(windows))]
    {
        eprintln!("the MSFS add-on runs on Windows only");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One number everywhere: SideStick shows addon.toml's, the log says the exe's.
    #[test]
    fn the_version_is_the_same_everywhere() {
        let file = sidestick_core::game::addon::Header::read(include_str!("../addon.toml"));
        let version = file.and_then(|h| h.version);
        assert_eq!(version.as_deref(), Some(env!("CARGO_PKG_VERSION")));
        let newest = include_str!("../CHANGELOG.md")
            .lines()
            .find_map(|l| l.strip_prefix("## MSFS add-on "));
        assert_eq!(
            newest.and_then(|l| l.split(' ').next()),
            Some(env!("CARGO_PKG_VERSION"))
        );
    }

    /// Each source file says that the SimConnect permission covers it (GPL section 7).
    #[test]
    fn every_source_file_names_the_permission() {
        fn look(dir: &std::path::Path) -> usize {
            (std::fs::read_dir(dir).unwrap().flatten())
                .map(|e| match e.path() {
                    p if p.is_dir() => look(&p),
                    p => {
                        let text = std::fs::read_to_string(&p).unwrap();
                        let head: String = text.lines().take(2).collect();
                        assert!(
                            head.contains("SPDX-License-Identifier: GPL-3.0-only")
                                && head.contains("SIMCONNECT-PERMISSION.txt"),
                            "{}",
                            p.display()
                        );
                        1
                    }
                })
                .sum()
        }
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        assert!(look(&src) > 10);
    }

    /// The same code SideStick reads (`sidestick_core`, a dev-dependency only).
    #[test]
    fn its_exit_code_is_sidesticks() {
        assert_eq!(NEEDS_ITS_FILE, sidestick_core::game::addon::NEEDS_ITS_FILE);
        assert_eq!(
            CANT_LOAD_ITS_FILE,
            sidestick_core::game::addon::CANT_LOAD_ITS_FILE
        );
    }

    /// A loaded DLL kept while it's still a candidate or none is known (never an exit with one loaded); nothing loaded and
    /// nothing to try: the exit code.
    #[test]
    fn a_loaded_dll_is_kept_and_none_to_try_exits() {
        let a = PathBuf::from("C:/MSFS/SimConnect.dll");
        let b = PathBuf::from("D:/SDK/SimConnect.dll");
        assert_eq!(load(None, std::slice::from_ref(&a)), Load::Try);
        assert_eq!(load(Some(&a), &[a.clone(), b.clone()]), Load::Keep);
        assert_eq!(
            load(Some(&b), &[a.clone(), b.clone()]),
            Load::Keep,
            "the pick kept"
        );
        assert_eq!(
            load(Some(&b), std::slice::from_ref(&a)),
            Load::Try,
            "another sim's"
        );
        assert_eq!(
            load(Some(&a), &[]),
            Load::Keep,
            "its path unreadable a moment"
        );
        assert_eq!(load(None, &[]), Load::Missing);
    }

    /// None loaded: "can't load" when one is on disk (the sim's or the pick), "can't find" when none is.
    #[test]
    fn one_on_disk_is_cant_load() {
        let sims = PathBuf::from("C:/MSFS/SimConnect.dll");
        let pick = PathBuf::from("D:/SDK/SimConnect.dll");
        let both = [sims.clone(), pick.clone()];
        assert_eq!(none_loaded(&both, |_| false), NEEDS_ITS_FILE);
        assert_eq!(none_loaded(&both, |d| d == pick), CANT_LOAD_ITS_FILE);
        assert_eq!(none_loaded(&both, |d| d == sims), CANT_LOAD_ITS_FILE);
        assert_eq!(none_loaded(&[], |_| true), NEEDS_ITS_FILE);
    }

    /// The sim's own DLL first, the user's pick after; the pick alone when the sim's folder can't be read.
    #[test]
    fn the_sims_own_dll_first_then_the_pick() {
        let exe = Path::new("C:/MSFS/FlightSimulator.exe");
        let pick = Path::new("D:/SDK/SimConnect.dll");
        let beside = PathBuf::from("C:/MSFS/SimConnect.dll");
        assert_eq!(dlls(Some(exe), None), std::slice::from_ref(&beside));
        assert_eq!(dlls(Some(exe), Some(pick)), [beside.clone(), pick.into()]);
        assert_eq!(
            dlls(Some(exe), Some(&beside)),
            std::slice::from_ref(&beside),
            "once"
        );
        assert_eq!(dlls(None, Some(pick)), [PathBuf::from(pick)]);
        assert!(dlls(None, None).is_empty());
    }
}
