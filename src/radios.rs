// SPDX-License-Identifier: GPL-3.0-only
// With an additional permission for SimConnect (GPL section 7): see SIMCONNECT-PERMISSION.txt.

//! The radio check (`--radios <aircraft>`, run by hand; six questions, for "Set to" and "Step" on the
//! radios and the transponder): sequences the measuring probe can't play (a knob's click, a swap), every radio's reading
//! watched beside. It only says what was sent and read; the last part leaves a number on each screen, to check by eye.
//! What it moved is put back. Pure: the parts and the way back; [`crate::simconnect::radios`] plays them.

/// A reading watched all along: its name and unit.
pub struct Read {
    pub name: &'static str,
    pub unit: &'static str,
    pub back: Back,
}

/// How a reading is put back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Back {
    /// Its frequency sent, in Hz.
    Hz(&'static str),
    /// Its code sent, in BCD.
    Code(&'static str),
    /// Clicked over: two positions.
    Click(&'static str),
    /// Set directly.
    Set,
}

const fn read(name: &'static str, unit: &'static str, back: Back) -> Read {
    Read { name, unit, back }
}

pub const COM1_STBY: usize = 1;
pub const COM1: usize = 2;
pub const COM2_STBY: usize = 3;
pub const COM2: usize = 4;
pub const NAV1_STBY: usize = 5;
pub const NAV1: usize = 6;
pub const NAV2_STBY: usize = 7;
pub const NAV2: usize = 8;
pub const CODE: usize = 9;
pub const STATE: usize = 10;
pub const SPACING: usize = 0;

/// In the order they're put back: the spacing first (a frequency may need it).
pub const READS: &[Read] = &[
    read("COM SPACING MODE:1", "number", Back::Click(SWITCH)),
    read("COM STANDBY FREQUENCY:1", "MHz", Back::Hz(COM1_STBY_SET)),
    read(
        "COM ACTIVE FREQUENCY:1",
        "MHz",
        Back::Hz("COM_RADIO_SET_HZ"),
    ),
    read("COM STANDBY FREQUENCY:2", "MHz", Back::Hz(COM2_STBY_SET)),
    read(
        "COM ACTIVE FREQUENCY:2",
        "MHz",
        Back::Hz("COM2_RADIO_SET_HZ"),
    ),
    read("NAV STANDBY FREQUENCY:1", "MHz", Back::Hz(NAV1_STBY_SET)),
    read(
        "NAV ACTIVE FREQUENCY:1",
        "MHz",
        Back::Hz("NAV1_RADIO_SET_HZ"),
    ),
    read("NAV STANDBY FREQUENCY:2", "MHz", Back::Hz(NAV2_STBY_SET)),
    read(
        "NAV ACTIVE FREQUENCY:2",
        "MHz",
        Back::Hz("NAV2_RADIO_SET_HZ"),
    ),
    read("TRANSPONDER CODE:1", "number", Back::Code("XPNDR_SET")),
    read("TRANSPONDER STATE:1", "number", Back::Set),
];

const SWITCH: &str = "COM_1_SPACING_MODE_SWITCH";
const COM1_STBY_SET: &str = "COM_STBY_RADIO_SET_HZ";
const COM2_STBY_SET: &str = "COM2_STBY_RADIO_SET_HZ";
const NAV1_STBY_SET: &str = "NAV1_STBY_SET_HZ";
const NAV2_STBY_SET: &str = "NAV2_STBY_SET_HZ";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Do {
    /// An event with its number (0: a plain command).
    Send(&'static str, i64),
    /// A reading set directly.
    Set(usize, f64),
}

const fn click(event: &'static str) -> Do {
    Do::Send(event, 0)
}

pub struct Part {
    pub title: &'static str,
    /// The readings said after each step.
    pub says: &'static [usize],
    pub steps: &'static [Do],
}

/// The odd channels sent in one spacing, then in the other: the reading says which is which.
const ODD: [Do; 4] = [
    Do::Send(COM1_STBY_SET, 124_350_000),
    Do::Send(COM1_STBY_SET, 124_005_000),
    Do::Send(COM1_STBY_SET, 118_655_000),
    Do::Send(COM1_STBY_SET, 121_510_000),
];

/// The first five questions, in order.
pub const PARTS: &[Part] = &[
    Part {
        title: "1. the odd channels, in one spacing then the other (0: 25 kHz, 1: 8.33)",
        says: &[SPACING, COM1_STBY],
        steps: &[
            ODD[0],
            ODD[1],
            ODD[2],
            ODD[3],
            click(SWITCH),
            ODD[0],
            ODD[1],
            ODD[2],
            ODD[3],
            click(SWITCH),
        ],
    },
    // A good one before each: "ignored" keeps it, "clamped" goes to the end.
    Part {
        title: "2a. past COM's ends (118 to 136.990)",
        says: &[COM1_STBY],
        steps: &[
            ODD[0],
            Do::Send(COM1_STBY_SET, 117_975_000),
            ODD[0],
            Do::Send(COM1_STBY_SET, 110_000_000),
            ODD[0],
            Do::Send(COM1_STBY_SET, 137_000_000),
            ODD[0],
            Do::Send(COM1_STBY_SET, 150_000_000),
        ],
    },
    Part {
        title: "2b. past NAV's ends (108 to 117.95)",
        says: &[NAV1_STBY],
        steps: &[
            Do::Send(NAV1_STBY_SET, 112_300_000),
            Do::Send(NAV1_STBY_SET, 107_950_000),
            Do::Send(NAV1_STBY_SET, 112_300_000),
            Do::Send(NAV1_STBY_SET, 100_000_000),
            Do::Send(NAV1_STBY_SET, 112_300_000),
            Do::Send(NAV1_STBY_SET, 118_000_000),
            Do::Send(NAV1_STBY_SET, 112_300_000),
            Do::Send(NAV1_STBY_SET, 130_000_000),
        ],
    },
    Part {
        title: "3a. COM's knobs: which one they move, the ends, the channels",
        says: &[COM1_STBY, COM1],
        steps: &[
            ODD[0],
            click("COM_RADIO_WHOLE_INC"),
            click("COM_RADIO_WHOLE_DEC"),
            click("COM_RADIO_FRACT_INC"),
            click("COM_RADIO_FRACT_INC"),
            click("COM_RADIO_FRACT_INC"),
            click("COM_RADIO_FRACT_DEC"),
            // The high end: round, or stopped; the fraction with and without the carry.
            Do::Send(COM1_STBY_SET, 136_975_000),
            click("COM_RADIO_WHOLE_INC"),
            Do::Send(COM1_STBY_SET, 124_975_000),
            click("COM_RADIO_FRACT_INC"),
            click("COM_RADIO_FRACT_INC"),
            Do::Send(COM1_STBY_SET, 124_975_000),
            click("COM_RADIO_FRACT_INC_CARRY"),
            click("COM_RADIO_FRACT_INC_CARRY"),
            Do::Send(COM1_STBY_SET, 118_000_000),
            click("COM_RADIO_WHOLE_DEC"),
            Do::Send(COM1_STBY_SET, 118_000_000),
            click("COM_RADIO_FRACT_DEC"),
        ],
    },
    Part {
        title: "3b. NAV's knobs",
        says: &[NAV1_STBY, NAV1],
        steps: &[
            Do::Send(NAV1_STBY_SET, 112_300_000),
            click("NAV1_RADIO_WHOLE_INC"),
            click("NAV1_RADIO_FRACT_INC"),
            click("NAV1_RADIO_FRACT_INC"),
            click("NAV1_RADIO_FRACT_DEC"),
            Do::Send(NAV1_STBY_SET, 117_950_000),
            click("NAV1_RADIO_WHOLE_INC"),
            Do::Send(NAV1_STBY_SET, 117_950_000),
            click("NAV1_RADIO_FRACT_INC"),
            Do::Send(NAV1_STBY_SET, 108_000_000),
            click("NAV1_RADIO_WHOLE_DEC"),
        ],
    },
    // Each swap twice: back where it was. Numbers no plane starts with (the 172's NAV was on 110.50 and 113.90: a swap of 110.50 with itself
    // showed nothing).
    Part {
        title: "4a. the second COM and the swaps",
        says: &[COM1_STBY, COM1, COM2_STBY, COM2],
        steps: &[
            Do::Send(COM2_STBY_SET, 127_300_000),
            click("COM2_RADIO_SWAP"),
            click("COM2_RADIO_SWAP"),
            ODD[0],
            click("COM_STBY_RADIO_SWAP"),
            click("COM_STBY_RADIO_SWAP"),
        ],
    },
    Part {
        title: "4b. the second NAV and the swaps",
        says: &[NAV1_STBY, NAV1, NAV2_STBY, NAV2],
        steps: &[
            Do::Send(NAV2_STBY_SET, 115_650_000),
            click("NAV2_RADIO_SWAP"),
            click("NAV2_RADIO_SWAP"),
            Do::Send(NAV1_STBY_SET, 109_300_000),
            click("NAV1_RADIO_SWAP"),
            click("NAV1_RADIO_SWAP"),
        ],
    },
    Part {
        title: "5. the transponder: a code starting with 0, one it can't have, its state",
        says: &[CODE, STATE],
        steps: &[
            Do::Send("XPNDR_SET", 0x7000),
            Do::Send("XPNDR_SET", 0x0021),
            Do::Send("XPNDR_SET", 0x7000),
            Do::Send("XPNDR_SET", 0x1288),
            Do::Set(STATE, 1.0),
            Do::Set(STATE, 3.0),
            Do::Set(STATE, 4.0),
        ],
    },
];

/// The sixth question, answered by eye: a number on each screen, left there until Enter.
pub const EYES: Part = Part {
    title: "6. look at the cockpit: does each screen show what the sim reads?",
    says: &[COM1_STBY, COM2_STBY, NAV1_STBY, NAV2_STBY, CODE],
    steps: &[
        ODD[0],
        Do::Send(COM2_STBY_SET, 127_300_000),
        Do::Send(NAV1_STBY_SET, 109_300_000),
        Do::Send(NAV2_STBY_SET, 115_650_000),
        Do::Send("XPNDR_SET", 0x4321),
    ],
};

/// Every event sent, each once, in order: what is mapped to the sim.
pub fn events() -> Vec<&'static str> {
    let mut all: Vec<&'static str> = Vec::new();
    let steps = (PARTS.iter().chain([&EYES])).flat_map(|p| p.steps);
    let sent = steps.filter_map(|s| match s {
        Do::Send(e, _) => Some(*e),
        Do::Set(..) => None,
    });
    let backs = READS.iter().filter_map(|r| match r.back {
        Back::Hz(e) | Back::Code(e) | Back::Click(e) => Some(e),
        Back::Set => None,
    });
    for e in sent.chain(backs) {
        if !all.contains(&e) {
            all.push(e);
        }
    }
    all
}

/// Whether a reading is where it was: a frequency to its kHz (the sim's own rounding), the rest exactly.
pub fn is_back(read: &Read, now: f64, before: f64) -> bool {
    match read.back {
        Back::Hz(_) => (now - before).abs() < 0.0005,
        _ => now == before,
    }
}

/// What puts a reading back to `before`, in the order to try. A code is read as its digits (1200) or raw (0x1200): both.
pub fn ways_back(place: usize, before: f64) -> Vec<Do> {
    let Some(read) = READS.get(place).filter(|_| before.is_finite()) else {
        return Vec::new();
    };
    match read.back {
        // To its kHz, never the reading's noise.
        Back::Hz(e) => vec![Do::Send(e, (before * 1000.0).round() as i64 * 1000)],
        Back::Code(e) => (crate::measure::bcd_encode(before as i64).into_iter())
            .chain([before as i64])
            .map(|n| Do::Send(e, n))
            .collect(),
        Back::Click(e) => vec![click(e)],
        Back::Set => vec![Do::Set(place, before)],
    }
}

/// A step as said: `COM_STBY_RADIO_SET_HZ 124005000`.
pub fn words(step: Do) -> String {
    match step {
        Do::Send(e, 0) => e.to_string(),
        Do::Send(e, n) if e == "XPNDR_SET" => format!("{e} {n:04x}"),
        Do::Send(e, n) => format!("{e} {n}"),
        Do::Set(place, v) => format!("{} set directly to {v}", READS[place].name),
    }
}

/// What one reading did after a step, from every value read since: where it ended, and what it went through.
pub fn moved(was: f64, reads: &[f64]) -> String {
    let Some(&last) = reads.last() else {
        return "not read".into();
    };
    let show = |v: f64| ((v * 1e6).round() / 1e6).to_string();
    let mut path: Vec<f64> = Vec::new();
    for &v in reads {
        if v != *path.last().unwrap_or(&was) {
            path.push(v);
        }
    }
    match path.len() {
        0 => format!("{} (unmoved)", show(last)),
        1 => format!("{} -> {}", show(was), show(last)),
        // Taken, then the plane's own hand: shown whole.
        _ => (std::iter::once(was).chain(path))
            .map(show)
            .collect::<Vec<_>>()
            .join(" -> "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_names_are_the_catalogues() {
        let catalogue = include_str!("../catalogue.toml");
        let listed = |n: &str| catalogue.contains(&format!("{{ name = \"{n}\""));
        for e in events() {
            assert!(listed(e), "{e}");
        }
        for r in READS {
            assert!(listed(r.name.split(':').next().unwrap()), "{}", r.name);
        }
    }

    #[test]
    fn the_places_are_their_readings() {
        let name = |i: usize| READS[i].name;
        assert_eq!(name(SPACING), "COM SPACING MODE:1");
        assert_eq!(
            (name(COM1_STBY), name(COM1)),
            ("COM STANDBY FREQUENCY:1", "COM ACTIVE FREQUENCY:1")
        );
        assert_eq!(
            (name(COM2_STBY), name(COM2)),
            ("COM STANDBY FREQUENCY:2", "COM ACTIVE FREQUENCY:2")
        );
        assert_eq!(
            (name(NAV1_STBY), name(NAV1)),
            ("NAV STANDBY FREQUENCY:1", "NAV ACTIVE FREQUENCY:1")
        );
        assert_eq!(
            (name(NAV2_STBY), name(NAV2)),
            ("NAV STANDBY FREQUENCY:2", "NAV ACTIVE FREQUENCY:2")
        );
        assert_eq!(
            (name(CODE), name(STATE)),
            ("TRANSPONDER CODE:1", "TRANSPONDER STATE:1")
        );
    }

    #[test]
    fn each_goes_back_its_own_way() {
        // The A320neo's standby, as read: its noise never sent.
        assert_eq!(
            ways_back(COM1_STBY, 136.975_008),
            [Do::Send("COM_STBY_RADIO_SET_HZ", 136_975_000)]
        );
        assert!(is_back(&READS[COM1_STBY], 136.975, 136.975_008));
        assert!(!is_back(&READS[COM1_STBY], 124.010, 124.005));
        // Read as its digits, or raw.
        assert_eq!(ways_back(CODE, 1200.0)[0], Do::Send("XPNDR_SET", 0x1200));
        assert_eq!(ways_back(CODE, 4608.0)[1], Do::Send("XPNDR_SET", 0x1200));
        assert_eq!(ways_back(STATE, 1.0), [Do::Set(STATE, 1.0)]);
        assert!(
            ways_back(COM1, f64::NAN).is_empty(),
            "never read: left alone"
        );
    }

    #[test]
    fn a_step_says_what_moved() {
        assert_eq!(moved(124.35, &[124.35, 124.35]), "124.35 (unmoved)");
        assert_eq!(
            moved(124.35, &[124.35, 124.005, 124.005]),
            "124.35 -> 124.005"
        );
        assert_eq!(
            moved(1.0, &[3.0, 1.0]),
            "1 -> 3 -> 1",
            "taken, then back by itself"
        );
        assert_eq!(moved(1.0, &[]), "not read");
        assert_eq!(words(Do::Send("XPNDR_SET", 0x21)), "XPNDR_SET 0021");
    }
}
