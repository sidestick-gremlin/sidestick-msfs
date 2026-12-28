// SPDX-License-Identifier: GPL-3.0-only
// With an additional permission for SimConnect (GPL section 7): see SIMCONNECT-PERMISSION.txt.

//! The names of the user's SideStick asks for ("Type a name", IDEAS.md), on our stdin: `watch typed-3 <name>|<unit>`
//! and `forget typed-3` (SideStick's `sidestick_core::game::typed`, the same words: a test checks them). Pure: the
//! binding defines each with the sim and reads it back as [`crate::translate::In::Typed`].

/// What SideStick asks.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// Read `name` (the sim's own, as the user typed it) in `unit` (the SDK's spelling; empty: "number") under `key`.
    Watch {
        key: String,
        name: String,
        unit: String,
    },
    /// Take this event (the sim's own name, a command of the user's) under `key`, to send it on `send <key>`: named to the
    /// sim (mapped), never sent by that.
    Map { key: String, name: String },
    /// Stop reading it.
    Forget { key: String },
    /// Send this command to the sim (output to the game): its key in [`crate::list::COMMANDS`].
    Send { key: String },
    /// Set this axis (output to the game, its axes): its key in [`crate::list::VALUES`], -1 to 1 over its range.
    Axis { key: String, value: f64 },
    /// SideStick drives this axis no more (it's at its rest): never told to the sim again by itself.
    Free { key: String },
    /// "Set to" (format 10): this value to this number, in its own unit; it stays.
    Put { key: String, to: f64 },
    /// "Step": this much from where the sim has it; `wrap`: round the ends of one that goes round.
    Step { key: String, by: f64, wrap: bool },
    /// Hold this command from now (a held one, format 8): a listed key, or a command of the user's (`typed-4`); a value with
    /// the number it's held at ("Hold at", format 10), one of the user's own with where it lets go.
    Start {
        key: String,
        at: Option<f64>,
        then: Option<f64>,
    },
    /// Take this value of the user's own (format 11) under `key`: an event, or a variable set directly.
    Value { key: String, name: String },
    /// Its two ends and where it rests, for an axis on it, in the sim's own numbers.
    Ends {
        key: String,
        low: f64,
        high: f64,
        rest: f64,
    },
    /// Let it go.
    Stop { key: String },
    /// A command of the user's marked (`mark typed-4 while-held`): repeated while held, or not.
    Mark { key: String, repeat: bool },
    /// SideStick closed our stdin: our axes to their rest (K11), then we end.
    End,
}

/// The unit asked of the sim when the user typed none: a plain number (what `L:` variables are).
pub const DEFAULT_UNIT: &str = "number";

/// A key SideStick gives: `typed-` and a number.
fn key(word: &str) -> Option<String> {
    let n = word.strip_prefix("typed-")?;
    (!n.is_empty() && n.len() <= 9 && n.bytes().all(|b| b.is_ascii_digit())).then(|| word.into())
}

/// SideStick's wire key: 1 to 64 of a-z 0-9 _ - .
fn wire_key(k: &str) -> bool {
    (1..=64).contains(&k.len())
        && k.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-.".contains(&b))
}

/// A number of the wire: never "NaN" nor an infinity.
fn number(word: &str) -> Option<f64> {
    word.parse().ok().filter(|v: &f64| v.is_finite())
}

/// One line of our stdin, or None: anything else is ignored (a newer SideStick's word).
pub fn ask(line: &str) -> Option<Ask> {
    let line = line.trim_end_matches(['\r', '\n']);
    let (word, rest) = line.split_once(' ')?;
    match word {
        "watch" => {
            let (k, what) = rest.split_once(' ')?;
            let (name, unit) = what.split_once('|')?;
            let (name, unit) = (name.trim(), unit.trim());
            let fine = |s: &str| s.len() <= 128 && s.chars().all(|c| (' '..='~').contains(&c));
            if name.is_empty() || !fine(name) || !fine(unit) {
                return None;
            }
            Some(Ask::Watch {
                key: key(k)?,
                name: name.into(),
                unit: if unit.is_empty() { DEFAULT_UNIT } else { unit }.into(),
            })
        }
        "map" | "value" => {
            let (k, name) = rest.split_once(' ')?;
            let name = name.trim();
            let fine = name.len() <= 128 && name.chars().all(|c| (' '..='~').contains(&c));
            if name.is_empty() || !fine {
                return None;
            }
            let (key, name) = (key(k)?, name.into());
            Some(match word {
                "map" => Ask::Map { key, name },
                _ => Ask::Value { key, name },
            })
        }
        "ends" => {
            let mut words = rest.split(' ');
            let k = key(words.next()?)?;
            let n: Vec<f64> = words.map(number).collect::<Option<_>>()?;
            let [low, high, rest] = n[..] else {
                return None;
            };
            (low < high && (low..=high).contains(&rest)).then_some(Ask::Ends {
                key: k,
                low,
                high,
                rest,
            })
        }
        "forget" => Some(Ask::Forget { key: key(rest)? }),
        // A command's key: SideStick's wire key (1 to 64 of a-z 0-9 _ - .).
        "send"
            if (1..=64).contains(&rest.len())
                && rest.bytes().all(|b| {
                    b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-.".contains(&b)
                }) =>
        {
            Some(Ask::Send { key: rest.into() })
        }
        "stop" if wire_key(rest) => Some(Ask::Stop { key: rest.into() }),
        "free" if wire_key(rest) => Some(Ask::Free { key: rest.into() }),
        "start" => {
            let mut words = rest.split(' ');
            let k = words.next()?;
            let n: Vec<f64> = words.map(number).collect::<Option<_>>()?;
            if n.len() > 2 {
                return None;
            }
            wire_key(k).then(|| Ask::Start {
                key: k.into(),
                at: n.first().copied(),
                then: n.get(1).copied(),
            })
        }
        "put" => {
            let (k, to) = rest.split_once(' ')?;
            let to = number(to)?;
            wire_key(k).then(|| Ask::Put { key: k.into(), to })
        }
        "step" => {
            let (k, by) = rest.split_once(' ')?;
            let (by, wrap) = match by.split_once(' ') {
                Some((by, "wrap")) => (by, true),
                Some(_) => return None,
                None => (by, false),
            };
            let by = number(by)?;
            wire_key(k).then(|| Ask::Step {
                key: k.into(),
                by,
                wrap,
            })
        }
        "mark" => {
            let (k, mark) = rest.split_once(' ')?;
            let repeat = match mark.trim() {
                "while-held" => true,
                "one-shot" | "holdable" => false,
                _ => return None,
            };
            Some(Ask::Mark {
                key: key(k)?,
                repeat,
            })
        }
        // An axis's key and its value, -1 to 1 (`axis throttle 0.50000`).
        "axis" => {
            let (k, v) = rest.split_once(' ')?;
            let value: f64 = v.trim().parse().ok()?;
            (wire_key(k) && value.is_finite() && (-1.0..=1.0).contains(&value)).then(|| Ask::Axis {
                key: k.into(),
                value,
            })
        }
        _ => None,
    }
}

/// One name read: its key, the sim's name and unit, its definition's ID (its request's too), the packets that asked for
/// it this connect (an exception names one), and whether the sim refused it (its readings ignored until the next
/// connect: an unknown name reads 0, never sent as a value).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watched {
    pub key: String,
    pub name: String,
    pub unit: String,
    pub id: u32,
    pub packets: Vec<u32>,
    pub unknown: bool,
    /// A command of the user's (`map`): an event mapped under [`Self::id`], sent on `send <key>`; nothing read.
    pub event: bool,
    /// A command of the user's marked "while held" (`mark`): repeated from its `start` to its `stop`.
    pub repeat: bool,
}

/// The names of the user's asked for, kept across the sim's connects.
#[derive(Debug, Default)]
pub struct Watches {
    pub list: Vec<Watched>,
    next: u32,
}

/// The definitions' and requests' IDs for the names of the user's start here, one each (apart from the texts' and the
/// probe's `--try`).
pub const FIRST_ID: u32 = 2000;

impl Watches {
    /// An ask applied: the watch added (its ID, never reused within a run), or the one forgotten (returned: the binding
    /// stops its request). A key watched again replaces its name.
    pub fn apply(&mut self, ask: Ask) -> Option<Watched> {
        match ask {
            Ask::Watch { key, name, unit } => {
                let gone = self.take(&key);
                let id = FIRST_ID + self.next;
                self.next += 1;
                self.list.push(Watched {
                    key,
                    name,
                    unit,
                    id,
                    packets: Vec::new(),
                    unknown: false,
                    event: false,
                    repeat: false,
                });
                gone
            }
            Ask::Map { key, name } => {
                let gone = self.take(&key);
                let id = FIRST_ID + self.next;
                self.next += 1;
                self.list.push(Watched {
                    key,
                    name,
                    unit: String::new(),
                    id,
                    packets: Vec::new(),
                    unknown: false,
                    event: true,
                    repeat: false,
                });
                gone
            }
            Ask::Forget { key } => self.take(&key),
            // Not a name: the binding sends it (an axis, the end: the binding's too).
            Ask::Mark { key, repeat } => {
                if let Some(w) = self.list.iter_mut().find(|w| w.key == key) {
                    w.repeat = repeat;
                }
                None
            }
            Ask::Send { .. }
            | Ask::Axis { .. }
            | Ask::Free { .. }
            | Ask::Put { .. }
            | Ask::Step { .. }
            | Ask::Start { .. }
            | Ask::Value { .. }
            | Ask::Ends { .. }
            | Ask::Stop { .. }
            | Ask::End => None,
        }
    }

    fn take(&mut self, key: &str) -> Option<Watched> {
        let i = self.list.iter().position(|w| w.key == key)?;
        Some(self.list.remove(i))
    }

    /// A new connect: every name asked for again, none refused yet.
    pub fn connected(&mut self) {
        for w in &mut self.list {
            w.packets.clear();
            w.unknown = false;
        }
    }

    /// The names the sim refused, asked again (another aircraft may have them): each a fresh ID (the refused definition
    /// stays the sim's: SimConnect has no undo but clearing a whole definition, and one per refused name per aircraft
    /// load is nothing at our sizes; a forgotten one too), not refused any more. Their places in [`Self::list`], to define.
    pub fn ask_again(&mut self) -> Vec<usize> {
        let mut again = Vec::new();
        for (i, w) in self.list.iter_mut().enumerate() {
            if w.unknown {
                w.id = FIRST_ID + self.next;
                self.next += 1;
                w.unknown = false;
                w.packets.clear();
                again.push(i);
            }
        }
        again
    }

    /// The name a definition's (or request's) ID reads, if it's one of ours.
    pub fn by_id(&self, id: u32) -> Option<&Watched> {
        self.list.iter().find(|w| w.id == id)
    }

    /// The name an exception is about (by the packet that asked), marked refused: its key, the first time.
    pub fn refused(&mut self, packet: u32) -> Option<String> {
        let w = (self.list.iter_mut()).find(|w| w.packets.contains(&packet))?;
        (!std::mem::replace(&mut w.unknown, true)).then(|| w.key.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Held commands (format 8): `start` and `stop` of a key, `mark` of a command of the user's; anything else ignored.
    #[test]
    fn start_stop_and_mark_are_read() {
        assert_eq!(
            ask("start brakes"),
            Some(Ask::Start {
                key: "brakes".into(),
                at: None,
                then: None,
            })
        );
        assert_eq!(
            ask("stop typed-4"),
            Some(Ask::Stop {
                key: "typed-4".into()
            })
        );
        assert_eq!(
            ask("mark typed-4 while-held"),
            Some(Ask::Mark {
                key: "typed-4".into(),
                repeat: true
            })
        );
        assert_eq!(
            ask("mark typed-4 holdable").map(|a| matches!(a, Ask::Mark { repeat: false, .. })),
            Some(true)
        );
        assert_eq!(
            ask("mark brakes while-held"),
            None,
            "a mark is for a command of the user's"
        );
        assert_eq!(ask("start BRAKES"), None);
        assert_eq!(ask("mark typed-4 sometimes"), None);
    }

    /// Values (format 10), as SideStick itself writes the lines (`put`, `step`, a `start` with its number): its own words, pinned.
    #[test]
    fn the_lines_of_a_value_are_read() {
        use sidestick_core::game::addon::AddonFile;
        use sidestick_core::game::command::{GameCommand, HeldLine, held_verdict, verdict};
        use sidestick_core::game::link::GameLink;
        use sidestick_core::game::value::{Amount, StepAct};
        use std::time::Duration;
        let file = AddonFile::parse(include_str!("../addon.toml")).unwrap();
        let mut link = GameLink::default();
        for line in ["hello 1 msfs", "beat"] {
            link.line(line, Duration::ZERO).unwrap();
        }
        let a = |v| Amount::new(v).unwrap();
        let on = |name: &str| GameCommand::typed("msfs", name).unwrap();
        let now = Duration::ZERO;
        let line = |name, act| verdict(Some((&file, &link)), &on(name), act, now).unwrap();
        // By the event's name: the wire says its key, never that of another event for the same thing.
        assert_eq!(
            ask(&line("AXIS_FLAPS_SET", StepAct::Set(a(33.0)))),
            Some(Ask::Put {
                key: "axis_flaps_set".into(),
                to: 33.0
            })
        );
        for wrap in [false, true] {
            let step = StepAct::Step { by: a(-0.2), wrap };
            assert_eq!(
                ask(&line("HEADING_BUG_SET", step)),
                Some(Ask::Step {
                    key: "heading_bug_set".into(),
                    by: -0.2,
                    wrap
                })
            );
        }
        let hold = |l| held_verdict(Some((&file, &link)), &on("AXIS_LEFT_BRAKE_SET"), l, now);
        let key = || "axis_left_brake_set".to_string();
        assert_eq!(
            ask(&hold(HeldLine::Start(Some(a(60.0).into()))).unwrap()),
            Some(Ask::Start {
                key: key(),
                at: Some(60.0),
                then: None,
            })
        );
        assert_eq!(
            ask(&hold(HeldLine::Stop).unwrap()),
            Some(Ask::Stop { key: key() })
        );
        assert_eq!(
            ask("free throttle"),
            Some(Ask::Free {
                key: "throttle".into()
            })
        );
        for bad in [
            "put flaps_set",
            "put flaps_set NaN",
            "put FLAPS 3",
            "step flaps_set 1 round",
            "start flaps_set inf",
        ] {
            assert_eq!(ask(bad), None, "{bad}");
        }
    }

    /// SideStick's `send <key>` (output to the game), as its command writes it: read as a send; a bad key, nothing.
    #[test]
    fn a_send_is_read() {
        let line = sidestick_core::game::command::GameCommand::new("msfs", "gear_toggle")
            .unwrap()
            .send_line();
        assert_eq!(
            ask(&line),
            Some(Ask::Send {
                key: "gear_toggle".into()
            })
        );
        assert_eq!(ask("send GEAR_TOGGLE"), None);
        // An axis (output to the game, its axes): its key and value, -1 to 1; anything else nothing.
        assert_eq!(
            ask("axis throttle 0.50000"),
            Some(Ask::Axis {
                key: "throttle".into(),
                value: 0.5
            })
        );
        assert_eq!(
            ask("axis elevator -1.00000\r\n"),
            Some(Ask::Axis {
                key: "elevator".into(),
                value: -1.0
            })
        );
        for bad in [
            "axis throttle",
            "axis throttle 1.5",
            "axis throttle NaN",
            "axis THROTTLE 0",
            "axis throttle x",
        ] {
            assert_eq!(ask(bad), None, "{bad}");
        }
        assert_eq!(ask("send "), None);
        assert_eq!(
            Watches::default().apply(Ask::Send { key: "x".into() }),
            None,
            "not a name"
        );
    }

    /// SideStick's own lines, as its link writes them, read here.
    #[test]
    fn sidesticks_lines_are_read() {
        use sidestick_core::game::typed::{TypedKind, TypedName};
        let mut link = sidestick_core::game::link::GameLink::default();
        let names = [
            TypedName::new("L:XMLVAR_Gear_Lever", None, TypedKind::Plain),
            TypedName::new("TURB ENG N1:1", Some("percent over 100"), TypedKind::Plain),
        ];
        let lines = link.sync(&names);
        assert_eq!(
            ask(&lines[0]),
            Some(Ask::Watch {
                key: "typed-1".into(),
                name: "L:XMLVAR_Gear_Lever".into(),
                unit: "number".into()
            })
        );
        assert_eq!(
            ask(&lines[1]),
            Some(Ask::Watch {
                key: "typed-2".into(),
                name: "TURB ENG N1:1".into(),
                unit: "percent over 100".into()
            })
        );
        let forget = link.sync(&names[..1]);
        assert_eq!(
            ask(&forget[0]),
            Some(Ask::Forget {
                key: "typed-2".into()
            })
        );
        for other in [
            "hello",
            "watch typed-1 A",
            "watch hull A|b",
            "forget typed-x",
            "watch typed-1 |x",
            "say typed-1",
        ] {
            assert_eq!(ask(other), None, "{other}");
        }
    }

    #[test]
    fn a_watch_gets_an_id_and_a_refusal_once() {
        let mut w = Watches::default();
        let watch = |key: &str, name: &str| Ask::Watch {
            key: key.into(),
            name: name.into(),
            unit: "number".into(),
        };
        assert_eq!(w.apply(watch("typed-1", "A")), None);
        assert_eq!(w.apply(watch("typed-2", "B")), None);
        assert_eq!(w.by_id(FIRST_ID + 1).map(|x| x.name.as_str()), Some("B"));
        w.list[1].packets = vec![7, 8];
        assert_eq!(w.refused(8), Some("typed-2".into()));
        assert_eq!(w.refused(8), None, "once");
        assert_eq!(w.refused(9), None);
        // An aircraft loaded: the refused one asked again under a fresh ID, the other left alone.
        let before = w.list[1].id;
        assert_eq!(w.ask_again(), [1]);
        assert!(!w.list[1].unknown && w.list[1].id != before && w.by_id(before).is_none());
        assert!(w.ask_again().is_empty(), "nothing refused now");
        w.list[1].unknown = true;
        w.connected();
        assert!(!w.list[1].unknown && w.list[1].packets.is_empty());
        let gone = w.apply(Ask::Forget {
            key: "typed-1".into(),
        });
        assert_eq!(gone.map(|g| g.id), Some(FIRST_ID));
        assert_eq!(w.apply(watch("typed-3", "C")).map(|g| g.id), None);
        assert_eq!(
            w.list.last().map(|x| x.id),
            Some(FIRST_ID + 3),
            "never reused"
        );
    }

    /// SideStick's `map typed-4 GEAR_TOGGLE` (a command of the user's, as `sidestick_core` writes it): an event kept under
    /// its own ID, nothing read; a bad key or no name, nothing.
    #[test]
    fn a_map_is_read() {
        use sidestick_core::game::typed::{TypedKind, TypedName};
        let mut link = sidestick_core::game::link::GameLink::default();
        let lines = link.sync_commands(&[TypedName::new(
            "GEAR_TOGGLE",
            None,
            TypedKind::Command(sidestick_core::game::addon::Mark::OneShot),
        )]);
        let asked = ask(&lines[0]).unwrap();
        assert_eq!(
            asked,
            Ask::Map {
                key: "typed-1".into(),
                name: "GEAR_TOGGLE".into()
            }
        );
        let mut w = Watches::default();
        assert!(w.apply(asked).is_none());
        assert!(w.list[0].event && w.list[0].unit.is_empty());
        assert_eq!(ask("map gear GEAR_TOGGLE"), None);
        assert_eq!(ask("map typed-2 "), None);
        // Forgotten: gone, and it was an event (no read to stop).
        assert!(
            w.apply(Ask::Forget {
                key: "typed-1".into()
            })
            .is_some_and(|g| g.event)
        );
    }

    /// The user's own values (format 11), as SideStick itself writes the lines, from this add-on's own file.
    #[test]
    fn the_lines_of_an_own_value_are_read() {
        use sidestick_core::game::addon::AddonFile;
        use sidestick_core::game::command::{GameCommand, HeldLine, held_verdict};
        use sidestick_core::game::link::GameLink;
        use sidestick_core::game::own::{MAX_OWN, UsedFor, UserValue};
        use sidestick_core::game::value::{Amount, HoldAt};
        use std::time::Duration;
        assert_eq!(MAX_OWN, crate::list::MAX_OWN);
        let file = AddonFile::parse(include_str!("../addon.toml")).unwrap();
        assert_eq!(
            file.typed_values.as_ref().map(|t| t.variables.clone()),
            Some(vec![crate::list::VARIABLE.to_string()])
        );
        let mut link = GameLink::default();
        for line in ["hello 1 msfs", "beat"] {
            link.line(line, Duration::ZERO).unwrap();
        }
        let lines = link.sync_own(&[UserValue {
            used_for: Some(UsedFor::Axis),
            low: Amount::new(-1.5),
            high: Amount::new(16383.0),
            ..UserValue::new("L:MY DIAL")
        }]);
        let key = || "typed-1".to_string();
        assert_eq!(
            lines.iter().map(|l| ask(l)).collect::<Vec<_>>(),
            [
                Some(Ask::Value {
                    key: key(),
                    name: "L:MY DIAL".into()
                }),
                Some(Ask::Ends {
                    key: key(),
                    low: -1.5,
                    high: 16383.0,
                    rest: 0.0
                })
            ]
        );
        let dial = GameCommand::typed("msfs", "L:MY DIAL").unwrap();
        let hold = HeldLine::Start(Some(HoldAt {
            at: Amount::new(1.0).unwrap(),
            then: Amount::new(-0.5),
        }));
        let line = held_verdict(Some((&file, &link)), &dial, hold, Duration::ZERO).unwrap();
        assert_eq!(
            ask(&line),
            Some(Ask::Start {
                key: key(),
                at: Some(1.0),
                then: Some(-0.5)
            })
        );
        for bad in [
            "value cowl X",
            "value typed-1 ",
            "ends typed-1 0 1",
            "ends typed-1 1 0 0",
            "ends typed-1 0 1 2",
            "ends typed-1 0 1 0 0",
            "start typed-1 1 0 0",
            "start typed-1 x",
        ] {
            assert_eq!(ask(bad), None, "{bad}");
        }
    }
}
