// SPDX-License-Identifier: GPL-3.0-only
// With an additional permission for SimConnect (GPL section 7): see SIMCONNECT-PERMISSION.txt.

//! What the sim says, in, the wire's lines, out (IDEAS.md "The MSFS add-on, its first step", points 3 and 6, and
//! "The internals"): pure, so recordings replay through it on any machine. The binding (`simconnect.rs`) only turns
//! SimConnect's messages into [`In`].
//!
//! The sim's life on the wire: no `hello` before the connect (silent: "Waits for MSFS");
//! connected, the `hello` and the list, then `quiet menu` in the menus, `quiet loading` while a flight loads, `live`
//! in flight, `quiet paused` when paused; the sim's quit, `closed`, then silent again. States are sent when they
//! change, at once; numbers at most every [`NUMBER_EVERY`] and only past their small change, their settled value after
//! [`SETTLE`] with nothing sent.

use std::fmt;
use std::time::Duration;

use crate::list::{Kind, VARS, Var};

/// The wire's version this add-on speaks.
pub const VERSION: u32 = 1;
/// Its signature (its `addon.toml`'s).
pub const SIGNATURE: &str = "msfs";
/// The heartbeat, while connected.
pub const BEAT: Duration = Duration::from_millis(250);
/// The numbers' fastest rate: about 17 a second, so a value moving every frame doesn't wake SideStick at 144 Hz.
pub const NUMBER_EVERY: Duration = Duration::from_millis(60);
/// A number moving less than its small change is sent as it settles: after this long with nothing sent for it
/// (a throttle eased from 61 % to 60.6 % would otherwise read 61 for ever).
pub const SETTLE: Duration = Duration::from_secs(1);

/// One thing the sim said: the recorder's unit, written one per line (`Display` / `FromStr`).
#[derive(Debug, Clone, PartialEq)]
pub enum In {
    /// The connect: the sim's name and version.
    Open { app: String, version: String },
    /// A system event by its name ("Sim", "Pause"…) and its data.
    Event { name: String, data: u32 },
    /// The variables read as numbers, in [`VARS`]' order (the texts left out: [`crate::list::numeric`]).
    Data(Vec<f64>),
    /// A variable the sim says as text, by its key: `category Helicopter`.
    Text { key: String, value: String },
    /// A name of the user's ("Type a name") read: its key, SideStick's (`typed-3`), and its value.
    Typed { key: String, value: f64 },
    /// The sim doesn't know a name of the user's (its exception), by its key.
    Unknown { key: String },
    /// The sim quit, or its process is gone.
    Quit,
}

impl fmt::Display for In {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            In::Open { app, version } => write!(f, "open {version} {app}"),
            In::Event { name, data } => write!(f, "event {name} {data}"),
            In::Data(values) => {
                f.write_str("data")?;
                for v in values {
                    write!(f, " {v}")?;
                }
                Ok(())
            }
            In::Text { key, value } => write!(f, "text {key} {value}"),
            In::Typed { key, value } => write!(f, "typed {key} {value}"),
            In::Unknown { key } => write!(f, "unknown {key}"),
            In::Quit => f.write_str("quit"),
        }
    }
}

impl std::str::FromStr for In {
    type Err = String;
    fn from_str(line: &str) -> Result<Self, String> {
        let bad = || format!("not a recorded line: {line}");
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        Ok(match word {
            "open" => {
                let (version, app) = rest.split_once(' ').ok_or_else(bad)?;
                In::Open {
                    app: app.into(),
                    version: version.into(),
                }
            }
            "event" => {
                let (name, data) = rest.split_once(' ').ok_or_else(bad)?;
                In::Event {
                    name: name.into(),
                    data: data.parse().map_err(|_| bad())?,
                }
            }
            "data" => In::Data(
                (rest.split_ascii_whitespace())
                    .map(|v| v.parse().map_err(|_| bad()))
                    .collect::<Result<_, _>>()?,
            ),
            "text" => {
                let (key, value) = rest.split_once(' ').unwrap_or((rest, ""));
                if key.is_empty() {
                    return Err(bad());
                }
                In::Text {
                    key: key.into(),
                    value: value.into(),
                }
            }
            "typed" => {
                let (key, value) = rest.split_once(' ').ok_or_else(bad)?;
                In::Typed {
                    key: key.into(),
                    value: value.parse().map_err(|_| bad())?,
                }
            }
            "unknown" if !rest.is_empty() => In::Unknown { key: rest.into() },
            "quit" => In::Quit,
            _ => return Err(bad()),
        })
    }
}

/// Why the sim says nothing worth reading, or None: in flight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Said {
    Live,
    Menu,
    Loading,
    Paused,
}

impl Said {
    fn line(self) -> &'static str {
        match self {
            Said::Live => "live",
            Said::Menu => "quiet menu",
            Said::Loading => "quiet loading",
            Said::Paused => "quiet paused",
        }
    }
}

/// A number: what was sent and when, and the latest reading not sent yet.
#[derive(Debug, Clone, Copy, Default)]
struct Number {
    sent: Option<(f64, Duration)>,
    latest: Option<f64>,
}

/// The translation's memory, one per run of the add-on (a new connect starts the list again).
#[derive(Debug, Default)]
pub struct Translator {
    connected: bool,
    /// The "Sim" event: the user in control (1) or in the menus (0). None: not said yet (the menus).
    running: bool,
    paused: bool,
    /// Between a flight's load and the sim starting.
    loading: bool,
    said: Option<Said>,
    states: Vec<Option<usize>>,
    numbers: Vec<Number>,
    /// The names of the user's read, by their key: sent as numbers are, but on any change, with six decimals.
    typed: std::collections::BTreeMap<String, Number>,
    last_beat: Option<Duration>,
}

impl Translator {
    /// One thing the sim said, at `now`: the lines to write.
    pub fn input(&mut self, input: &In, now: Duration) -> Vec<String> {
        let mut out = Vec::new();
        match input {
            In::Open { .. } => {
                *self = Self {
                    connected: true,
                    states: vec![None; VARS.len()],
                    numbers: vec![Number::default(); VARS.len()],
                    ..Self::default()
                };
                out.push(format!("hello {VERSION} {SIGNATURE}"));
                out.extend(crate::list::declare());
                self.beat(now, &mut out, true);
            }
            In::Quit => {
                if self.connected {
                    out.push("closed".into());
                }
                *self = Self::default();
                return out;
            }
            _ if !self.connected => return out,
            In::Event { name, data } => match name.as_str() {
                "Sim" => {
                    self.running = *data != 0;
                    // The flight runs: loading is over, even with `SimStart` missed (the add-on connected mid-load).
                    if self.running {
                        self.loading = false;
                    }
                }
                "SimStart" => {
                    self.running = true;
                    self.loading = false;
                }
                "SimStop" => self.running = false,
                "FlightLoaded" => self.loading = true,
                "Pause" => self.paused = *data != 0,
                _ => {}
            },
            In::Text { key, value } => {
                let found = (VARS.iter().enumerate()).find(|(_, v)| v.key == key);
                if let Some((
                    i,
                    Var {
                        kind: Kind::Text(names, which),
                        ..
                    },
                )) = found
                {
                    let now_is = which(value).min(names.len() - 1);
                    if self.states[i] != Some(now_is) {
                        self.states[i] = Some(now_is);
                        out.push(format!("set {key} {}", names[now_is]));
                    }
                }
            }
            In::Typed { key, value } => {
                if value.is_finite() {
                    self.typed.entry(key.clone()).or_default().latest = Some(*value);
                }
            }
            In::Unknown { key } => {
                self.typed.remove(key);
                out.push(format!("unknown {key}"));
            }
            In::Data(values) => {
                let values = fixed_gear_down(values);
                for ((v, var), (state, number)) in (values.iter().zip(VARS))
                    .zip(self.states.iter_mut().zip(self.numbers.iter_mut()))
                {
                    if !v.is_finite() {
                        continue;
                    }
                    match var.kind {
                        Kind::State(names, which) => {
                            let now_is = which(*v).min(names.len() - 1);
                            if *state != Some(now_is) {
                                *state = Some(now_is);
                                out.push(format!("set {} {}", var.key, names[now_is]));
                            }
                        }
                        Kind::Number { .. } => number.latest = Some(*v),
                        // Never in the numbers' data (its own request).
                        Kind::Text(..) => {}
                    }
                }
            }
        }
        self.say(&mut out);
        self.numbers_due(now, &mut out);
        out
    }

    /// A name of the user's SideStick no longer asks for: nothing more said of it.
    pub fn forget(&mut self, key: &str) {
        self.typed.remove(key);
    }

    /// Whether a name of the user's has a reading held back by the rate: the loop then waits [`NUMBER_EVERY`], not a
    /// beat, so a lever's last position goes at once (as the add-on's own states do), not up to a beat late.
    pub fn typed_held(&self) -> bool {
        self.typed.values().any(|n| {
            n.latest.is_some_and(|latest| {
                n.sent
                    .is_none_or(|(sent, _)| typed_number(sent) != typed_number(latest))
            })
        })
    }

    /// Time passing, at `now`: the beat, and a number held back by the rate now due.
    pub fn tick(&mut self, now: Duration) -> Vec<String> {
        let mut out = Vec::new();
        if self.connected {
            self.numbers_due(now, &mut out);
            self.beat(now, &mut out, false);
        }
        out
    }

    /// Whether the sim is quiet now (a menu, loading, paused): no "while held" repeat then (held commands).
    pub fn quiet(&self) -> bool {
        self.loading || !self.running || self.paused
    }

    fn say(&mut self, out: &mut Vec<String>) {
        let said = if self.loading {
            Said::Loading
        } else if !self.running {
            Said::Menu
        } else if self.paused {
            Said::Paused
        } else {
            Said::Live
        };
        if self.said != Some(said) {
            self.said = Some(said);
            out.push(said.line().into());
        }
    }

    fn numbers_due(&mut self, now: Duration, out: &mut Vec<String>) {
        for (var, number) in VARS.iter().zip(self.numbers.iter_mut()) {
            let (Kind::Number { small, .. }, Some(latest)) = (var.kind, number.latest) else {
                continue;
            };
            let due = match number.sent {
                None => true,
                Some((sent, at)) => {
                    let quiet = now.saturating_sub(at);
                    let moved = (latest - sent).abs() >= small && quiet >= NUMBER_EVERY;
                    // Settled: no longer moving past its small change, but not what SideStick holds.
                    let settled = quiet >= SETTLE
                        && latest != sent
                        && wire_number(latest) != wire_number(sent);
                    moved || settled
                }
            };
            if due {
                number.sent = Some((latest, now));
                out.push(format!("set {} {}", var.key, wire_number(latest)));
            }
        }
        // The names of the user's: any change sent, at most every NUMBER_EVERY (a lever's 2 never sent as 1.99).
        for (key, number) in &mut self.typed {
            let Some(latest) = number.latest else {
                continue;
            };
            let due = number.sent.is_none_or(|(sent, at)| {
                typed_number(sent) != typed_number(latest) && now.saturating_sub(at) >= NUMBER_EVERY
            });
            if due {
                number.sent = Some((latest, now));
                out.push(format!("set {key} {}", typed_number(latest)));
            }
        }
    }

    fn beat(&mut self, now: Duration, out: &mut Vec<String>, at_open: bool) {
        if at_open {
            // Not a beat yet: the list closes at the first `set` or `beat`, and the first data comes next.
            self.last_beat = Some(now);
            return;
        }
        if self.last_beat.is_none_or(|b| now.saturating_sub(b) >= BEAT) {
            self.last_beat = Some(now);
            out.push("beat".into());
        }
    }
}

/// A name of the user's as the wire takes it: six decimals at most (SideStick matches a typed value within a millionth).
fn typed_number(v: f64) -> String {
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// A number as the wire takes it: two decimals at most, no trailing zeros.
fn wire_number(v: f64) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// A fixed gear reads down: the sim gives a fixed gear's handle and legs as up (0, seen on the C172),
/// so a "gear down" light would never light on such a plane. Its handle and legs as a pilot sees them: down.
fn fixed_gear_down(values: &[f64]) -> Vec<f64> {
    let mut values = values.to_vec();
    let at = |key: &str| VARS.iter().position(|v| v.key == key);
    let fixed = at("gear-retractable").and_then(|i| values.get(i)) == Some(&0.0);
    if fixed {
        for key in ["gear-handle", "gear-left", "gear-center", "gear-right"] {
            if let Some(v) = at(key).and_then(|i| values.get_mut(i)) {
                *v = 1.0;
            }
        }
    }
    values
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidestick_core::game::link::{GameLink, Quiet};

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn index(key: &str) -> usize {
        VARS.iter().position(|v| v.key == key).unwrap()
    }

    /// Values for every variable: all at rest (gear down, retractable, on the ground), then `set` changes.
    fn data(set: &[(&str, f64)]) -> In {
        let mut v = vec![0.0; crate::list::numeric().count()];
        for key in [
            "gear-handle",
            "gear-left",
            "gear-center",
            "gear-right",
            "gear-retractable",
            "on-ground",
        ] {
            v[index(key)] = 1.0;
        }
        for (k, x) in set {
            v[index(k)] = *x;
        }
        In::Data(v)
    }

    /// Plays `script` (time in ms, what the sim said) into a translator and SideStick's own link: every line taken.
    fn play(script: &[(u64, In)]) -> (GameLink, Vec<String>) {
        let mut t = Translator::default();
        let mut link = GameLink::default();
        let mut all = Vec::new();
        let mut take = |lines: Vec<String>, at: u64, link: &mut GameLink| {
            for l in lines {
                link.line(&l, ms(at))
                    .unwrap_or_else(|e| panic!("{l:?} refused: {e:?}"));
                all.push(l);
            }
        };
        for (at, input) in script {
            let lines = t.input(input, ms(*at));
            take(lines, *at, &mut link);
            let lines = t.tick(ms(*at));
            take(lines, *at, &mut link);
        }
        (link, all)
    }

    fn open() -> In {
        In::Open {
            app: "KittyHawk".into(),
            version: "11.0".into(),
        }
    }

    fn event(name: &str, data: u32) -> In {
        In::Event {
            name: name.into(),
            data,
        }
    }

    /// The C172: its fixed gear given as up, read down; a retractable gear up stays up.
    #[test]
    fn a_fixed_gear_reads_down() {
        let mut t = Translator::default();
        t.input(&open(), ms(0));
        let fixed = [
            ("gear-handle", 0.0),
            ("gear-left", 0.0),
            ("gear-center", 0.0),
            ("gear-right", 0.0),
            ("gear-retractable", 0.0),
        ];
        let lines = t.input(&data(&fixed), ms(10));
        for key in ["gear-handle", "gear-left", "gear-center", "gear-right"] {
            assert!(
                lines.contains(&format!("set {key} down")),
                "{key}: {lines:?}"
            );
        }
        assert!(lines.contains(&"set gear-retractable no".to_string()));
        let mut t = Translator::default();
        t.input(&open(), ms(0));
        let mut retracted = fixed.to_vec();
        retracted[4].1 = 1.0;
        let lines = t.input(&data(&retracted), ms(10));
        assert!(lines.contains(&"set gear-left up".to_string()), "{lines:?}");
        assert!(
            lines.contains(&"set gear-handle up".to_string()),
            "{lines:?}"
        );
    }

    #[test]
    fn a_flight_goes_menu_loading_live_paused_then_closed() {
        let (link, lines) = play(&[
            (0, open()),
            (10, event("Sim", 0)),
            (20, data(&[])),
            (1000, event("FlightLoaded", 0)),
            (5000, event("SimStart", 0)),
            (5010, event("Sim", 1)),
            (6000, event("Pause", 1)),
        ]);
        assert_eq!(lines[0], "hello 1 msfs");
        assert_eq!(link.signature(), Some("msfs"));
        let said: Vec<&str> = (lines.iter())
            .map(String::as_str)
            .filter(|l| l.starts_with("quiet") || *l == "live")
            .collect();
        assert_eq!(
            said,
            ["quiet menu", "quiet loading", "live", "quiet paused"]
        );
        assert_eq!(link.quiet(), Some(Quiet::Paused));
        let mut t = Translator::default();
        t.input(&open(), ms(0));
        assert_eq!(t.input(&In::Quit, ms(10)), ["closed"]);
        assert!(
            t.input(&data(&[]), ms(20)).is_empty(),
            "silent until the next connect"
        );
        assert!(t.tick(ms(1000)).is_empty(), "no beat either");
    }

    #[test]
    fn states_on_change_at_once_numbers_capped_and_past_their_small_change() {
        let (_, lines) = play(&[
            (0, open()),
            (5, event("SimStart", 0)),
            (10, data(&[("airspeed", 100.0)])),
            (20, data(&[("airspeed", 120.0), ("gear-handle", 0.0)])),
            (40, data(&[("airspeed", 120.2), ("gear-left", 0.5)])),
            (100, data(&[("airspeed", 121.0), ("gear-left", 0.5)])),
        ]);
        let sets: Vec<&str> = (lines.iter())
            .map(String::as_str)
            .filter(|l| l.starts_with("set"))
            .collect();
        assert!(sets.contains(&"set gear-handle up"), "{sets:?}");
        assert!(sets.contains(&"set gear-left moving"), "at once: {sets:?}");
        let speeds: Vec<&str> = sets
            .iter()
            .copied()
            .filter(|l| l.starts_with("set airspeed"))
            .collect();
        assert_eq!(
            speeds,
            ["set airspeed 100", "set airspeed 121"],
            "120 too soon, 120.2 held back then sent as 121"
        );
    }

    /// A number easing below its small change still reaches its value: sent once it has had a second of quiet, once.
    #[test]
    fn a_number_settles_after_a_second_with_nothing_sent() {
        let mut t = Translator::default();
        t.input(&open(), ms(0));
        t.input(&event("Sim", 1), ms(5));
        let speed = |lines: Vec<String>| -> Vec<String> {
            lines
                .into_iter()
                .filter(|l| l.starts_with("set airspeed"))
                .collect()
        };
        assert_eq!(
            speed(t.input(&data(&[("airspeed", 100.0)]), ms(10))),
            ["set airspeed 100"]
        );
        assert!(speed(t.input(&data(&[("airspeed", 100.3)]), ms(100))).is_empty());
        assert!(speed(t.tick(ms(900))).is_empty(), "not a second yet");
        assert_eq!(speed(t.tick(ms(1010))), ["set airspeed 100.3"]);
        assert!(speed(t.tick(ms(2100))).is_empty(), "sent once");
        assert!(
            speed(t.input(&data(&[("airspeed", 100.301)]), ms(3200))).is_empty(),
            "the same on the wire: nothing"
        );
    }

    /// The add-on connected mid-load: `SimStart` missed, `Sim 1` ends the loading (the real log: `SimStart` then
    /// `Sim 1`, always together).
    #[test]
    fn sim_1_ends_the_loading_too() {
        let (link, lines) = play(&[
            (0, open()),
            (10, event("FlightLoaded", 0)),
            (20, event("Sim", 1)),
        ]);
        let said: Vec<&str> = (lines.iter())
            .map(String::as_str)
            .filter(|l| l.starts_with("quiet") || *l == "live")
            .collect();
        assert_eq!(said, ["quiet menu", "quiet loading", "live"]);
        assert_eq!(link.quiet(), None);
    }

    #[test]
    fn beats_every_250_ms_while_connected() {
        let mut t = Translator::default();
        t.input(&open(), ms(0));
        assert!(t.tick(ms(100)).is_empty());
        assert_eq!(t.tick(ms(250)), ["beat"]);
        assert!(t.tick(ms(400)).is_empty());
        assert_eq!(t.tick(ms(500)), ["beat"]);
    }

    #[test]
    fn the_recorders_lines_read_back() {
        for input in [
            open(),
            event("Pause", 1),
            data(&[("airspeed", 251.25)]),
            text("Helicopter"),
            In::Quit,
        ] {
            let line = input.to_string();
            assert_eq!(line.parse::<In>(), Ok(input), "{line}");
        }
        assert!("nonsense 1".parse::<In>().is_err());
    }

    fn text(value: &str) -> In {
        In::Text {
            key: "category".into(),
            value: value.into(),
        }
    }

    /// The category, said as text by its own request: the state, sent when it changes.
    #[test]
    fn the_category_goes_as_a_state() {
        let script = [
            (0, open()),
            (10, event("Sim", 1)),
            (20, text("Airplane")),
            (30, text("Airplane")),
            (40, text("Helicopter")),
            (50, text("Boat")),
        ];
        let (mut link, lines) = play(&script);
        let sets: Vec<&str> = (lines.iter())
            .filter(|l| l.starts_with("set category"))
            .map(String::as_str)
            .collect();
        assert_eq!(
            sets,
            [
                "set category airplane",
                "set category helicopter",
                "set category other"
            ]
        );
        assert_eq!(link.take_counts().1, 0);
    }

    /// The hand-written fixture replays clean (real recordings are never in the repo: IDEAS.md "The MSFS add-on,
    /// its first step", "The internals").
    #[test]
    fn the_fixture_replays_through_the_link() {
        let text = include_str!("../tests/fixtures/handmade.rec");
        let script: Vec<(u64, In)> = (text.lines())
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .map(|l| {
                let (at, rest) = l.split_once(' ').unwrap();
                (at.parse().unwrap(), rest.parse().unwrap())
            })
            .collect();
        assert!(
            (script.iter()).all(|(_, i)| {
                !matches!(i, In::Data(v) if v.len() != crate::list::numeric().count())
            }),
            "every data line has a column per number variable"
        );
        let (mut link, lines) = play(&script);
        assert!(lines.contains(&"set gear-left moving".to_string()));
        assert!(lines.contains(&"set category airplane".to_string()));
        assert!(lines.contains(&"closed".to_string()));
        assert_eq!(link.take_counts().1, 0);
    }

    /// An older recording, made before the engine states: its shorter data lines replay, the engine states unknown
    /// (never sent), the rest as before.
    #[test]
    fn an_older_recording_without_the_engines_replays() {
        let In::Data(mut short) = data(&[("parking-brake", 1.0)]) else {
            unreachable!()
        };
        short.truncate(index("engine-type"));
        let script = [(0, open()), (10, event("Sim", 1)), (20, In::Data(short))];
        let (mut link, lines) = play(&script);
        assert!(lines.contains(&"set parking-brake on".to_string()));
        assert!(
            !lines.iter().any(|l| l.starts_with("set engine")),
            "{lines:?}"
        );
        assert_eq!(link.take_counts().1, 0);
        // The engines read once the sim says them.
        let lines = play(&[
            (0, open()),
            (10, event("Sim", 1)),
            (20, data(&[("engine-type", 1.0), ("engine-count", 2.0)])),
        ])
        .1;
        assert!(lines.contains(&"set engine-type jet".to_string()));
        assert!(lines.contains(&"set engine-count 2".to_string()));
    }

    #[test]
    fn numbers_on_the_wire() {
        assert_eq!(wire_number(251.0), "251");
        assert_eq!(wire_number(-700.456), "-700.46");
        assert_eq!(wire_number(-0.001), "0");
    }
}

#[cfg(test)]
mod typed_tests {
    use super::*;
    use sidestick_core::game::link::GameLink;
    use sidestick_core::game::typed::{TypedKind, TypedName};

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// A name of the user's: each change sent (six decimals), at most every NUMBER_EVERY, the latest after; an unknown one
    /// said; SideStick's link takes every line; replayed from a recording's words.
    #[test]
    fn a_name_of_the_users_goes_on_the_wire() {
        let mut link = GameLink::default();
        link.sync(&[TypedName::new("L:A", None, TypedKind::Plain)]);
        let mut t = Translator::default();
        let mut all = Vec::new();
        let mut feed = |input: In, at: u64, t: &mut Translator| {
            let mut lines = t.input(&input, ms(at));
            lines.extend(t.tick(ms(at)));
            for l in &lines {
                link.line(l, ms(at))
                    .unwrap_or_else(|e| panic!("{l}: {e:?}"));
            }
            all.extend(lines);
        };
        let open = In::Open {
            app: "KittyHawk".into(),
            version: "11.0".into(),
        };
        feed(open, 0, &mut t);
        let typed = |v: f64| In::Typed {
            key: "typed-1".into(),
            value: v,
        };
        feed(typed(1.999_999_9), 10, &mut t);
        feed(typed(1.5), 20, &mut t);
        assert!(t.typed_held(), "1.5 held back: the loop waits less");
        feed(typed(1.000_001), 100, &mut t);
        assert!(!t.typed_held());
        feed(
            In::Unknown {
                key: "typed-1".into(),
            },
            110,
            &mut t,
        );
        let sets: Vec<&String> = all.iter().filter(|l| l.contains("typed-1")).collect();
        assert_eq!(
            sets,
            ["set typed-1 2", "set typed-1 1.000001", "unknown typed-1"]
        );
        assert_eq!(link.unknown(), ["L:A"]);
        for input in [
            typed(2.5),
            In::Unknown {
                key: "typed-1".into(),
            },
        ] {
            assert_eq!(input.to_string().parse::<In>(), Ok(input));
        }
    }
}
