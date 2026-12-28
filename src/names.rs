// SPDX-License-Identifier: GPL-3.0-only
// With an additional permission for SimConnect (GPL section 7): see SIMCONNECT-PERMISSION.txt.

//! The sim's own command names (IDEAS.md idea 12): where the user's sim keeps them (`UserCfg.opt`, its packages folder,
//! `fs-base`'s `.locPak` files) and which of our events it names (`"INPUT.KEY_<event>"`). **Keys only**: the names are
//! Microsoft's text, so a value is passed over, never kept, printed or logged. Pure
//! but for reading folders: the probe for MSFS 2024 (`msfs-names-probe`) reports with it; the names mode will reuse it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// A place a sim keeps its `UserCfg.opt`: the usual ones only, never a disk search.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub sim: &'static str,
    pub store: &'static str,
    pub cfg: PathBuf,
}

/// The usual places, for `%APPDATA%` and `%LOCALAPPDATA%` (2024's from the sim's developer forum).
pub fn places(appdata: &Path, local: &Path) -> Vec<Place> {
    let packages = local.join("Packages");
    vec![
        Place {
            sim: "MSFS 2020",
            store: "Steam",
            cfg: appdata
                .join("Microsoft Flight Simulator")
                .join("UserCfg.opt"),
        },
        Place {
            sim: "MSFS 2020",
            store: "Microsoft Store",
            cfg: (packages.join("Microsoft.FlightSimulator_8wekyb3d8bbwe"))
                .join("LocalCache")
                .join("UserCfg.opt"),
        },
        Place {
            sim: "MSFS 2024",
            store: "Steam",
            cfg: (appdata.join("Microsoft Flight Simulator 2024")).join("UserCfg.opt"),
        },
        Place {
            sim: "MSFS 2024",
            store: "Microsoft Store",
            cfg: (packages.join("Microsoft.Limitless_8wekyb3d8bbwe"))
                .join("LocalCache")
                .join("UserCfg.opt"),
        },
    ]
}

/// The packages folder a `UserCfg.opt` names (`InstalledPackagesPath "D:\…"`).
pub fn packages_path(cfg: &[u8]) -> Option<PathBuf> {
    // Not UTF-8: an older Windows' Western letters, each byte its character.
    let text = String::from_utf8(cfg.to_vec())
        .unwrap_or_else(|_| cfg.iter().map(|b| char::from(*b)).collect());
    let rest = (text.trim_start_matches('\u{feff}').lines())
        .filter_map(|l| l.trim_start().strip_prefix("InstalledPackagesPath"))
        // A longer key isn't it.
        .find(|rest| rest.starts_with([' ', '\t', '"']))?;
    let path = rest.trim().trim_matches('"').trim();
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// Whether a path is a drive's root (or nothing): never walked.
pub fn is_root(path: &Path) -> bool {
    path.parent().is_none() || path.parent() == Some(Path::new(""))
}

/// Every JSON key of a file (a string followed by a colon), as raw text; values passed over, never kept.
fn keys(bytes: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'"' {
            i += 1;
            continue;
        }
        // A string: to its closing quote, an escaped one skipped.
        let start = i + 1;
        let mut j = start;
        while j < bytes.len() && bytes[j] != b'"' {
            j += if bytes[j] == b'\\' { 2 } else { 1 };
        }
        let end = j.min(bytes.len());
        let mut k = end + 1;
        while k < bytes.len() && bytes[k].is_ascii_whitespace() {
            k += 1;
        }
        if k < bytes.len() && bytes[k] == b':' {
            out.push(&bytes[start..end]);
        }
        i = end + 1;
    }
    out
}

/// The ids under `prefix` (`INPUT.KEY_`): `GEAR_TOGGLE` from `"INPUT.KEY_GEAR_TOGGLE": …`, only letters, digits and `_`.
pub fn key_ids(bytes: &[u8], prefix: &str) -> BTreeSet<String> {
    (keys(bytes).into_iter())
        .filter_map(|k| k.strip_prefix(prefix.as_bytes()))
        .filter(|id| !id.is_empty() && id.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_'))
        .map(|id| String::from_utf8_lossy(id).into_owned())
        .collect()
}

/// A key's prefix when it's shaped as an id (`INPUT.KEY_…`: capitals, digits and `_`, a dot, more of them, a `_`). None:
/// maybe a phrase of the sim's or bytes that mean nothing, never shown.
fn prefix(key: &[u8]) -> Option<&str> {
    let capital = |c: &u8| c.is_ascii_uppercase() || c.is_ascii_digit();
    let dot = key.iter().position(|c| *c == b'.')?;
    let under = dot + key[dot..].iter().position(|c| *c == b'_')?;
    let shaped = dot > 0
        && under > dot + 1
        && under < 40
        && key[..dot].iter().all(|c| capital(c) || *c == b'_')
        && key[dot + 1..under].iter().all(capital);
    shaped.then(|| std::str::from_utf8(&key[..=under]).ok())?
}

/// How many keys per prefix (`INPUT.KEY_`, `INPUT.CAT_`), for a file not shaped as expected, then how many keys have
/// none. Prefixes only, never a whole key.
pub fn prefix_counts(bytes: &[u8]) -> (BTreeMap<String, usize>, usize) {
    let (mut counts, mut other) = (BTreeMap::new(), 0);
    for k in keys(bytes) {
        match prefix(k) {
            Some(p) => *counts.entry(p.to_string()).or_insert(0) += 1,
            None => other += 1,
        }
    }
    (counts, other)
}

/// The catalogue's events (`catalogue.toml`'s `[[command_category]]` part): the commands, then the values (`value = true`).
pub fn events(catalogue: &str) -> (Vec<String>, Vec<String>) {
    let (mut commands, mut values) = (Vec::new(), Vec::new());
    // At a line's start: the file's header comment names the table too.
    let Some(at) = catalogue.find("\n[[command_category]]") else {
        return (commands, values);
    };
    for line in catalogue[at..].lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("{ name = \"") else {
            continue;
        };
        let Some(end) = rest.find('"') else { continue };
        let name = rest[..end].to_string();
        if rest[end..].contains("value = true") {
            values.push(name);
        } else {
            commands.push(name);
        }
    }
    (commands, values)
}

/// Where a path is, said without a name of the user's in it: under one of the known folders, or only its drive.
fn whereabouts(path: &Path, appdata: &Path, local: &Path) -> String {
    for (known, name) in [(local, "%LOCALAPPDATA%"), (appdata, "%APPDATA%")] {
        if path.starts_with(known) {
            return format!("under {name}");
        }
    }
    match path.to_string_lossy().chars().take(2).collect::<Vec<_>>()[..] {
        [d, ':'] if d.is_ascii_alphabetic() => format!("a folder of its own on {d}:"),
        _ => "a folder of its own".into(),
    }
}

/// A packages folder's own names (`Official`, `Official2024`, `Community`, `StreamedPackages`), fine to show; any other
/// may be the user's.
fn sims_own(name: &str) -> bool {
    ["Official", "Community", "StreamedPackages"]
        .iter()
        .filter_map(|p| name.strip_prefix(p))
        .any(|rest| rest.chars().all(|c| c.is_ascii_digit()))
}

/// The names in a folder (`dirs`: folders only, else files), sorted; none when it can't be read.
fn names_in(dir: &Path, dirs: bool) -> Vec<String> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = read
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir() == dirs))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// At most this many names listed in one place.
const CAP: usize = 40;

fn list(out: &mut String, indent: &str, names: &[String]) {
    for n in names.iter().take(CAP) {
        *out += &format!("{indent}{n}\n");
    }
    if names.len() > CAP {
        *out += &format!("{indent}… and {} more\n", names.len() - CAP);
    }
}

/// The probe's report: facts only (folder and file names of the sim's, counts, our event names), no text of Microsoft's,
/// no path of the user's (only its drive).
pub fn report(appdata: &Path, local: &Path, catalogue: &str) -> String {
    let mut out = String::from("SideStick's names probe (facts only: no text of the sim's)\n\n");
    let (commands, values) = events(catalogue);
    out += &format!(
        "Our events: {} commands, {} values\n\n",
        commands.len(),
        values.len()
    );
    // The sims' own folders, one level, found or not.
    out += "Folders named like the sim's:\n";
    let mut sims: Vec<String> = names_in(appdata, true)
        .into_iter()
        .filter(|n| n.starts_with("Microsoft Flight Simulator"))
        .map(|n| format!("%APPDATA%\\{n}"))
        .collect();
    sims.extend(
        (names_in(&local.join("Packages"), true).into_iter())
            .filter(|n| n.contains("FlightSimulator") || n.contains("Limitless"))
            .map(|n| format!("%LOCALAPPDATA%\\Packages\\{n}")),
    );
    if sims.is_empty() {
        out += "  none\n";
    }
    list(&mut out, "  ", &sims);
    out += "\n";
    for place in places(appdata, local) {
        out += &format!("{} ({})\n", place.sim, place.store);
        let Ok(cfg) = std::fs::read(&place.cfg) else {
            out += "  UserCfg.opt: not on disk\n\n";
            continue;
        };
        out += "  UserCfg.opt: found\n";
        let Some(packages) = packages_path(&cfg) else {
            out += "  InstalledPackagesPath: not in it\n\n";
            continue;
        };
        out += &format!(
            "  InstalledPackagesPath: {}\n",
            whereabouts(&packages, appdata, local)
        );
        if is_root(&packages) {
            out += "  a drive's root: not looked into\n\n";
            continue;
        }
        if !packages.is_dir() {
            out += "  that folder: not on disk\n\n";
            continue;
        }
        let (own, others): (Vec<String>, Vec<String>) =
            (names_in(&packages, true).into_iter()).partition(|n| sims_own(n));
        out += &format!(
            "  it holds: {} (and {} other folders)\n",
            own.join(", "),
            others.len()
        );
        // "Official", or one per sim ("Official2024").
        for name in own.iter().filter(|n| n.starts_with("Official")) {
            official_report(&mut out, name, &packages.join(name), &commands, &values);
        }
        out += "\n";
    }
    out
}

/// What an `Official` folder holds: the store's folder, then its `fs-base`.
fn official_report(
    out: &mut String,
    name: &str,
    official: &Path,
    commands: &[String],
    values: &[String],
) {
    let subs = names_in(official, true);
    *out += &format!("  {name} holds: {}\n", subs.join(", "));
    let bases: Vec<&String> = (subs.iter())
        .filter(|s| official.join(s).join("fs-base").is_dir())
        .collect();
    if bases.is_empty() {
        *out += &format!("  fs-base: not on disk; two levels under {name}:\n");
        for s in subs.iter().take(CAP) {
            *out += &format!("    {s}\n");
            list(out, "      ", &names_in(&official.join(s), true));
        }
    }
    for s in bases {
        *out += &format!("  fs-base: in {name}\\{s}\n");
        base_report(out, &official.join(s).join("fs-base"), commands, values);
    }
}

/// What an `fs-base` folder holds: its `.locPak` files by name, its files by extension, and the English file's keys.
fn base_report(out: &mut String, base: &Path, commands: &[String], values: &[String]) {
    let files = names_in(base, false);
    let paks: Vec<&String> = files.iter().filter(|f| f.ends_with(".locPak")).collect();
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for f in &files {
        let ext = Path::new(f)
            .extension()
            .map_or(String::from("(none)"), |e| e.to_string_lossy().into_owned());
        *kinds.entry(ext).or_insert(0) += 1;
    }
    let kinds: Vec<String> = kinds.iter().map(|(e, n)| format!("{e} {n}")).collect();
    *out += &format!("    files by kind: {}\n", kinds.join(", "));
    if paks.is_empty() {
        *out += "    .locPak: none\n";
        return;
    }
    let langs: Vec<&str> = paks.iter().map(|p| p.trim_end_matches(".locPak")).collect();
    *out += &format!("    .locPak ({}): {}\n", paks.len(), langs.join(", "));
    let pick = (paks.iter().find(|p| p.as_str() == "en-US.locPak")).unwrap_or(&paks[0]);
    let Ok(bytes) = std::fs::read(base.join(pick.as_str())) else {
        *out += &format!("    {pick}: can't be read\n");
        return;
    };
    let head: Vec<String> = bytes.iter().take(8).map(|b| format!("{b:02x}")).collect();
    *out += &format!(
        "    {pick}: {} bytes, starts {}{}\n",
        bytes.len(),
        head.join(" "),
        if bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
            " (a UTF-8 mark)"
        } else {
            ""
        }
    );
    let ids = key_ids(&bytes, "INPUT.KEY_");
    if ids.is_empty() {
        *out += "    no INPUT.KEY_ keys; keys by prefix:\n";
        let (counts, other) = prefix_counts(&bytes);
        let mut counts: Vec<(String, usize)> = counts.into_iter().collect();
        counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        for (p, n) in counts.iter().take(20) {
            *out += &format!("      {p} {n}\n");
        }
        *out += &format!("      other: {other}\n");
        return;
    }
    *out += &format!("    INPUT.KEY_ keys: {}\n", ids.len());
    for (what, list) in [("commands", commands), ("values", values)] {
        let misses: Vec<&String> = list.iter().filter(|e| !ids.contains(e.as_str())).collect();
        *out += &format!(
            "    our {what} named KEY_ + the event: {} of {}\n",
            list.len() - misses.len(),
            list.len()
        );
        if !misses.is_empty() {
            *out += &format!(
                "      the others: {}\n",
                misses
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own under the temp folder, emptied first.
    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sidestick-names-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    const CATALOGUE: &str = "# [[command_category]] in a comment\n[[category]]\nreads = [\n  { name = \"GEAR HANDLE POSITION\", unit = \"bool\" },\n]\n\
        [[command_category]]\nname = \"Gear\"\nsends = [\n  { name = \"GEAR_TOGGLE\" },\n  { name = \"FLAPS_SET\", value = true },\n  \
        { name = \"PARKING_BRAKES\" },\n]\n";

    /// Handmade, invented words (nothing of the sim's).
    const PAK: &str = r#"{ "LocalisationPackage": { "Strings": {
        "INPUT.KEY_GEAR_TOGGLE": "Invented words",
        "INPUT.KEY_GEAR_TOGGLE_DESC": "More invented words with \"INPUT.KEY_FAKE\" quoted",
        "INPUT.KEY_FLAPS_SET": "Ours",
        "INPUT.CAT_GEAR": "Ours too"
    } } }"#;

    #[test]
    fn the_catalogues_events_split_into_commands_and_values() {
        let (c, v) = events(CATALOGUE);
        assert_eq!(c, ["GEAR_TOGGLE", "PARKING_BRAKES"]);
        assert_eq!(v, ["FLAPS_SET"]);
    }

    #[test]
    fn the_shipped_catalogue_has_its_1838_events() {
        let (c, v) = events(include_str!("../catalogue.toml"));
        assert_eq!((c.len(), v.len()), (1402, 436));
    }

    #[test]
    fn keys_only_never_a_value() {
        let ids = key_ids(PAK.as_bytes(), "INPUT.KEY_");
        assert_eq!(
            ids.into_iter().collect::<Vec<_>>(),
            ["FLAPS_SET", "GEAR_TOGGLE", "GEAR_TOGGLE_DESC"],
            "a key quoted inside a value isn't one"
        );
        let (counts, other) = prefix_counts(PAK.as_bytes());
        assert_eq!(counts.get("INPUT.KEY_"), Some(&3));
        assert_eq!(counts.get("INPUT.CAT_"), Some(&1));
        // "LocalisationPackage" and "Strings".
        assert_eq!(other, 2);
    }

    #[test]
    fn the_packages_path_from_usercfg() {
        let cfg = b"Version 1\r\nInstalledPackagesPath \"D:\\MSFS Packages\"\r\n";
        assert_eq!(packages_path(cfg), Some(PathBuf::from("D:\\MSFS Packages")));
        assert_eq!(packages_path(b"Version 1\n"), None);
    }

    #[test]
    fn a_drives_root_is_never_walked() {
        assert!(is_root(Path::new("/")));
        assert!(!is_root(&std::env::temp_dir()));
    }

    #[test]
    fn a_marked_or_older_usercfg_reads_and_a_longer_key_isnt_it() {
        let marked = "\u{feff}InstalledPackagesPath \"D:\\P\"\n";
        assert_eq!(
            packages_path(marked.as_bytes()),
            Some(PathBuf::from("D:\\P"))
        );
        assert_eq!(
            packages_path(b"InstalledPackagesPath \"D:\\Simul\xe9\"\n"),
            Some(PathBuf::from("D:\\Simulé"))
        );
        let longer = b"InstalledPackagesPathOld \"D:\\Old\"\nInstalledPackagesPath \"D:\\P\"\n";
        assert_eq!(packages_path(longer), Some(PathBuf::from("D:\\P")));
    }

    #[test]
    fn a_key_that_isnt_an_id_is_only_counted() {
        // A letter of two bytes across the eighth byte panicked; a phrase was shown.
        let odd = "{\"Invent\u{e9}\u{e9} words\": 1, \"A phrase. With_one\": 2, \"input.key_x\": 3, \"UI.X_A\": 4}";
        let (counts, other) = prefix_counts(odd.as_bytes());
        assert_eq!(
            counts.into_iter().collect::<Vec<_>>(),
            [("UI.X_".into(), 1)]
        );
        assert_eq!(other, 3);
        assert_eq!(prefix_counts(b"\"\xff\xfe\xc3(\": 1, \"._\": 2").1, 2);
    }

    #[test]
    fn a_packages_folder_without_official_names_no_folder_of_the_users() {
        let d = dir("personal");
        let appdata = d.join("Roaming");
        let cfg_dir = appdata.join("Microsoft Flight Simulator 2024");
        std::fs::create_dir_all(&cfg_dir).unwrap();
        for f in ["Family photos", "Community2024", "Officially mine"] {
            std::fs::create_dir_all(d.join("P").join(f)).unwrap();
        }
        std::fs::write(
            cfg_dir.join("UserCfg.opt"),
            format!("InstalledPackagesPath \"{}\"\n", d.join("P").display()),
        )
        .unwrap();
        let r = report(&appdata, &d.join("Local"), CATALOGUE);
        assert!(
            r.contains("it holds: Community2024 (and 2 other folders)"),
            "{r}"
        );
        assert!(!r.contains("photos") && !r.contains("mine"), "{r}");
    }

    #[test]
    fn nothing_found_is_an_answer() {
        let d = dir("none");
        let r = report(&d.join("Roaming"), &d.join("Local"), CATALOGUE);
        assert!(r.contains("Folders named like the sim's:\n  none"), "{r}");
        assert_eq!(r.matches("UserCfg.opt: not on disk").count(), 4, "{r}");
    }

    #[test]
    fn a_store_install_on_another_drive_reports_its_matches_and_no_user_name() {
        let d = dir("store");
        let local = d.join("Local");
        let cfg_dir = local.join("Packages/Microsoft.Limitless_8wekyb3d8bbwe/LocalCache");
        std::fs::create_dir_all(&cfg_dir).unwrap();
        let packages = d.join("Pilotdad Packages");
        let base = packages.join("Official/OneStore/fs-base");
        std::fs::create_dir_all(&base).unwrap();
        std::fs::create_dir_all(packages.join("Community/someone-s-plane")).unwrap();
        std::fs::write(base.join("en-US.locPak"), PAK).unwrap();
        std::fs::write(base.join("fr-FR.locPak"), PAK).unwrap();
        std::fs::write(base.join("layout.json"), "{}").unwrap();
        std::fs::write(
            cfg_dir.join("UserCfg.opt"),
            format!("InstalledPackagesPath \"{}\"\n", packages.display()),
        )
        .unwrap();
        let r = report(&d.join("Roaming"), &local, CATALOGUE);
        assert!(
            r.contains("%LOCALAPPDATA%\\Packages\\Microsoft.Limitless_8wekyb3d8bbwe"),
            "{r}"
        );
        assert!(r.contains("Official holds: OneStore"), "{r}");
        assert!(r.contains(".locPak (2): en-US, fr-FR"), "{r}");
        assert!(
            r.contains("our commands named KEY_ + the event: 1 of 2"),
            "{r}"
        );
        assert!(r.contains("the others: PARKING_BRAKES"), "{r}");
        assert!(
            r.contains("our values named KEY_ + the event: 1 of 1"),
            "{r}"
        );
        assert!(
            !r.contains("Invented") && !r.contains("Ours"),
            "no value: {r}"
        );
        assert!(
            !r.contains("someone-s-plane"),
            "Community never listed: {r}"
        );
        assert!(!r.to_lowercase().contains("pilotdad"), "{r}");
    }

    #[test]
    fn a_file_not_shaped_as_expected_says_its_start_and_prefixes() {
        let d = dir("odd");
        let appdata = d.join("Roaming");
        let cfg_dir = appdata.join("Microsoft Flight Simulator 2024");
        let base = d.join("P/Official/Steam/fs-base");
        std::fs::create_dir_all(&cfg_dir).unwrap();
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(
            base.join("en-US.locPak"),
            b"\xef\xbb\xbf{\"UI.X_A\": 1, \"UI.X_B\": 2}",
        )
        .unwrap();
        std::fs::write(
            cfg_dir.join("UserCfg.opt"),
            format!("InstalledPackagesPath \"{}\"\n", d.join("P").display()),
        )
        .unwrap();
        let r = report(&appdata, &d.join("Local"), CATALOGUE);
        assert!(r.contains("starts ef bb bf 7b"), "{r}");
        assert!(r.contains("(a UTF-8 mark)"), "{r}");
        assert!(
            r.contains("no INPUT.KEY_ keys; keys by prefix:\n      UI.X_ 2"),
            "{r}"
        );
    }

    #[test]
    fn no_fs_base_lists_two_levels_under_official() {
        let d = dir("streamed");
        let appdata = d.join("Roaming");
        let cfg_dir = appdata.join("Microsoft Flight Simulator 2024");
        std::fs::create_dir_all(&cfg_dir).unwrap();
        std::fs::create_dir_all(d.join("P/Official/Streamed/base-pack")).unwrap();
        std::fs::write(
            cfg_dir.join("UserCfg.opt"),
            format!("InstalledPackagesPath \"{}\"\n", d.join("P").display()),
        )
        .unwrap();
        let r = report(&appdata, &d.join("Local"), CATALOGUE);
        assert!(
            r.contains(
                "fs-base: not on disk; two levels under Official:\n    Streamed\n      base-pack"
            ),
            "{r}"
        );
    }
}
