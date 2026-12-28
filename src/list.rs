// SPDX-License-Identifier: GPL-3.0-only
// With an additional permission for SimConnect (GPL section 7): see SIMCONNECT-PERMISSION.txt.

//! What the add-on reads (IDEAS.md "The MSFS add-on, its first step", point 2, the starter list): each simulation
//! variable, the unit asked of the sim, and how it goes on the wire (a state and its values, or a number with its
//! unit). Its `addon.toml` says the same (a test checks it).

/// How a variable goes on the wire.
#[derive(Debug, Clone, Copy)]
pub enum Kind {
    /// A state: its values' keys, and which one a reading is.
    State(&'static [&'static str], fn(f64) -> usize),
    /// A number in a unit (a key word on the wire), with the smallest change worth sending.
    Number { unit: &'static str, small: f64 },
    /// A state the sim says as text (its own request, not in the numbers' data): its values' keys, and which one a
    /// text is. Last in [`VARS`], so the numbers' data keeps its columns.
    Text(&'static [&'static str], fn(&str) -> usize),
}

/// One variable read.
#[derive(Debug, Clone, Copy)]
pub struct Var {
    /// Its key on the wire.
    pub key: &'static str,
    /// The simulation variable's name, and the unit asked of the sim (the SDK's spelling).
    pub simvar: &'static str,
    pub sim_unit: &'static str,
    pub kind: Kind,
}

const OFF_ON: &[&str] = &["off", "on"];
const NO_YES: &[&str] = &["no", "yes"];
const UP_MOVING_DOWN: &[&str] = &["up", "moving", "down"];
const UP_DOWN: &[&str] = &["up", "down"];
/// The engine's kind, in a pilot's words: `helicopter` is the SDK's turbine helicopter (a piston one
/// reads `piston`), `none` a glider; the SDK's "unsupported" and any number it doesn't list read `other`.
const ENGINE_TYPES: &[&str] = &["piston", "turboprop", "jet", "helicopter", "none", "other"];
/// What the aircraft is (the category first, the engine type and count as refinements).
const CATEGORIES: &[&str] = &["airplane", "helicopter", "other"];
/// How many engines: 0 (a glider) to 4, then `more`.
const ENGINE_COUNTS: &[&str] = &["0", "1", "2", "3", "4", "more"];

/// A bool as the sim says it: 0 is false, anything else (1 or -1) true.
fn bool(v: f64) -> usize {
    usize::from(v != 0.0)
}

/// A gear leg's position, 0 (up) to 1 (down): moving in between.
fn leg(v: f64) -> usize {
    if v <= 0.001 {
        0
    } else if v >= 0.999 {
        2
    } else {
        1
    }
}

/// The gear handle, 0 (up) to 1 (down).
fn handle(v: f64) -> usize {
    usize::from(v >= 0.5)
}

/// The engine type's enum (the SDK's `ENGINE TYPE`: 0 piston, 1 jet, 2 none, 3 helicopter, 4 unsupported, 5 turboprop):
/// its place in [`ENGINE_TYPES`].
fn engine_type(v: f64) -> usize {
    let name = match v {
        0.0 => "piston",
        1.0 => "jet",
        2.0 => "none",
        3.0 => "helicopter",
        5.0 => "turboprop",
        _ => "other",
    };
    ENGINE_TYPES
        .iter()
        .position(|&n| n == name)
        .unwrap_or(ENGINE_TYPES.len() - 1)
}

/// The sim's `CATEGORY` ("Airplane", "Helicopter"; the probe: the Cabri a helicopter, the Volocity an
/// airplane): its place in [`CATEGORIES`], anything else `other`.
fn category(text: &str) -> usize {
    match text.trim() {
        "Airplane" => 0,
        "Helicopter" => 1,
        _ => 2,
    }
}

/// The engine count: 0 to 4, then `more`.
fn engine_count(v: f64) -> usize {
    (v.round().max(0.0) as usize).min(ENGINE_COUNTS.len() - 1)
}

const fn state(
    key: &'static str,
    simvar: &'static str,
    values: &'static [&'static str],
    f: fn(f64) -> usize,
) -> Var {
    Var {
        key,
        simvar,
        sim_unit: "Bool",
        kind: Kind::State(values, f),
    }
}

/// The list, in the sim's data order (a recording's columns: a new variable goes last, so an older recording still
/// replays, its missing columns unknown). On the wire the states come first, then the numbers ([`declare`]).
pub const VARS: &[Var] = &[
    // The handle: up or down (never moving).
    Var {
        key: "gear-handle",
        simvar: "GEAR HANDLE POSITION",
        sim_unit: "percent over 100",
        kind: Kind::State(UP_DOWN, handle),
    },
    Var {
        key: "gear-left",
        simvar: "GEAR LEFT POSITION",
        sim_unit: "percent over 100",
        kind: Kind::State(UP_MOVING_DOWN, leg),
    },
    Var {
        key: "gear-center",
        simvar: "GEAR CENTER POSITION",
        sim_unit: "percent over 100",
        kind: Kind::State(UP_MOVING_DOWN, leg),
    },
    Var {
        key: "gear-right",
        simvar: "GEAR RIGHT POSITION",
        sim_unit: "percent over 100",
        kind: Kind::State(UP_MOVING_DOWN, leg),
    },
    // Tells a fixed gear apart: the sim gives its handle and legs as up, the translator reports them down.
    state("gear-retractable", "IS GEAR RETRACTABLE", NO_YES, bool),
    state("parking-brake", "BRAKE PARKING POSITION", OFF_ON, bool),
    state("light-nav", "LIGHT NAV", OFF_ON, bool),
    state("light-beacon", "LIGHT BEACON", OFF_ON, bool),
    state("light-landing", "LIGHT LANDING", OFF_ON, bool),
    state("light-taxi", "LIGHT TAXI", OFF_ON, bool),
    state("light-strobe", "LIGHT STROBE", OFF_ON, bool),
    state("on-ground", "SIM ON GROUND", NO_YES, bool),
    state("stall-warning", "STALL WARNING", OFF_ON, bool),
    state("overspeed-warning", "OVERSPEED WARNING", OFF_ON, bool),
    state("autopilot", "AUTOPILOT MASTER", OFF_ON, bool),
    state("autopilot-heading", "AUTOPILOT HEADING LOCK", OFF_ON, bool),
    state(
        "autopilot-altitude",
        "AUTOPILOT ALTITUDE LOCK",
        OFF_ON,
        bool,
    ),
    state("autopilot-nav", "AUTOPILOT NAV1 LOCK", OFF_ON, bool),
    state(
        "autopilot-approach",
        "AUTOPILOT APPROACH HOLD",
        OFF_ON,
        bool,
    ),
    state(
        "autopilot-vertical",
        "AUTOPILOT VERTICAL HOLD",
        OFF_ON,
        bool,
    ),
    // Numbers, in aviation units. The flaps' notch: its count differs by aircraft.
    Var {
        key: "flaps",
        simvar: "FLAPS HANDLE INDEX",
        sim_unit: "number",
        kind: Kind::Number {
            unit: "notch",
            small: 0.5,
        },
    },
    Var {
        key: "airspeed",
        simvar: "AIRSPEED INDICATED",
        sim_unit: "knots",
        kind: Kind::Number {
            unit: "knots",
            small: 0.5,
        },
    },
    Var {
        key: "altitude",
        simvar: "INDICATED ALTITUDE",
        sim_unit: "feet",
        kind: Kind::Number {
            unit: "feet",
            small: 10.0,
        },
    },
    Var {
        key: "vertical-speed",
        simvar: "VERTICAL SPEED",
        sim_unit: "feet/minute",
        kind: Kind::Number {
            unit: "feet-per-minute",
            small: 50.0,
        },
    },
    // What the aircraft is, for the game state layer (configs by engine type and count).
    Var {
        key: "engine-type",
        simvar: "ENGINE TYPE",
        sim_unit: "enum",
        kind: Kind::State(ENGINE_TYPES, engine_type),
    },
    Var {
        key: "engine-count",
        simvar: "NUMBER OF ENGINES",
        sim_unit: "number",
        kind: Kind::State(ENGINE_COUNTS, engine_count),
    },
    // Text, so last (its own request).
    Var {
        key: "category",
        simvar: "CATEGORY",
        sim_unit: "",
        kind: Kind::Text(CATEGORIES, category),
    },
];

/// The variables read as numbers, in the data's order (a recording's columns): all but the texts.
/// A command SideStick may send (output to the game, IDEAS.md): its key (`addon.toml`'s `[[command]]`, the same: a test
/// checks it), the sim's event, its name and its category in SideStick's menu. One-shots only for now (no value, no
/// hold). A name the sim doesn't know is refused at the map, at each connect: said `unknown <key>` (the send probe).
#[derive(Debug, Clone, Copy)]
pub struct Cmd {
    pub key: &'static str,
    pub event: &'static str,
    /// How it acts: one send, repeated while held, or "Brakes", two values held.
    pub how: How,
    // Read by the test keeping `addon.toml` the same: SideStick reads them there.
    #[allow(dead_code)]
    pub name: &'static str,
    #[allow(dead_code)]
    pub category: &'static str,
}

/// How a command acts (format 8: its `mark` in `addon.toml`, the same: a test).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// One send (a one-shot; a typed "holdable" too: MSFS's events have no stop).
    Once,
    /// Sent at the start, then every [`crate::held::REPEAT`] until the stop ("while held": the trims).
    Repeat,
    /// "Brakes" (hidden since format 10, kept for old profiles): holds [`BRAKES`] at [`BRAKES_AT`] % from the start to the stop.
    Holds,
}

/// Whether `send <key>` may send it once: any of ours but one held by a value (the brakes: sent once it would set its
/// event with 0 and never stop). A trim sent once is one step, fine.
pub fn sendable_once(key: &str) -> bool {
    COMMANDS.iter().any(|c| c.key == key && c.how != How::Holds)
}

/// A control that takes a number (format 10's `[[value_command]]`, the same: a test): a button's ("Set to", "Hold at",
/// "Step") and an axis's. SideStick speaks in the value's own unit (`low` to `high`: 33 %, 5°); what the sim takes and how it's
/// read stay here. **Every number below was measured** (the probe, MSFS 2020; IDEAS.md "Value commands",
/// "The two sim tests, run"): the Cessna 172, the spoilers on the A320neo.
#[derive(Debug, Clone, Copy)]
pub struct ValueOut {
    pub key: &'static str,
    /// What the user sees and, sent ([`Way::Event`]), what the sim takes.
    pub event: &'static str,
    /// Its ends in its own unit, its smallest step, and whether it goes round (a heading).
    pub low: f64,
    pub high: f64,
    pub least: f64,
    pub round: bool,
    /// Where a hold lets go, and where its axis goes at Off (K11).
    pub rest: f64,
    pub way: Way,
    /// The reading a "Step" adds to. None: never stepped.
    pub read: Option<Read>,
    /// The values this one moves too, by key (the general throttle: each engine's).
    pub covers: &'static [&'static str],
}

/// How a value goes to the sim.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Way {
    /// Its event, with the numbers it takes at the value's `low` and `high` (a line between; the ailerons' the other way
    /// round, by feel with a stick mapped straight).
    Event(i32, i32),
    /// The variable set directly, in its unit: for one whose event isn't a set (the altitude's comes 1,000 ft closer per send).
    Set(&'static str, &'static str),
    /// One of the user's own, its numbers the sim's: never scaled nor held to the ends. `direct`: its name is a variable, set
    /// directly (an `L:`, decimals too); else an event (whole numbers).
    Own { direct: bool },
}

/// At most this many values of the user's own in a run (SideStick's `MAX_OWN`, the same: a test).
pub const MAX_OWN: usize = 64;

/// How a variable's name starts (`addon.toml`'s `variables`, the same: a test).
pub const VARIABLE: &str = "L:";

/// The unit of the user's own variables: a plain number, what `L:` ones are.
pub const OWN_UNIT: &str = "number";

/// A simulation variable, its unit as asked, and what a reading is multiplied by to be in the value's own unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Read {
    pub simvar: &'static str,
    pub unit: &'static str,
    pub times: f64,
}

impl ValueOut {
    /// One of the user's own, for a button until its ends come. Its names are kept for the run ([`MAX_OWN`] at most).
    pub fn own(key: &str, name: &str) -> Self {
        let kept = |s: &str| -> &'static str { Box::leak(s.into()) };
        let direct = (name.get(..VARIABLE.len())).is_some_and(|n| n.eq_ignore_ascii_case(VARIABLE));
        Self {
            key: kept(key),
            event: kept(name),
            low: 0.0,
            high: 0.0,
            least: 1.0,
            round: false,
            rest: 0.0,
            way: Way::Own { direct },
            read: None,
            covers: &[],
        }
    }

    /// `v` inside the ends (never past them: a negative `FLAPS_SET` reads full, a negative speed 990), or gone round.
    /// SideStick's `Span::fit`, the same (a test).
    pub fn fit(&self, v: f64) -> f64 {
        if matches!(self.way, Way::Own { .. }) {
            v
        } else if self.round {
            self.wrap(v)
        } else {
            v.clamp(self.low, self.high)
        }
    }

    /// Where a step of `by` from `now` lands: at the ends it stops, unless `wrap` on a value that goes round (`Span::step`).
    pub fn step(&self, now: f64, by: f64, wrap: bool) -> f64 {
        if wrap && self.round {
            self.wrap(now + by)
        } else {
            (now + by).clamp(self.low, self.high)
        }
    }

    /// One turn is its two ends and the smallest step between the last and the first: 0 to 359 by 1 is 360.
    fn wrap(&self, v: f64) -> f64 {
        let turn = self.high - self.low + self.least;
        (self.low + (v - self.low).rem_euclid(turn)).min(self.high)
    }

    /// SideStick's axis (-1 to 1) in the value's unit.
    pub fn of_axis(&self, at: f64) -> f64 {
        self.low + (at.clamp(-1.0, 1.0) + 1.0) / 2.0 * (self.high - self.low)
    }

    /// The number the sim takes for `v`: its event's, or the variable's own, to its smallest step.
    pub fn sim_number(&self, v: f64) -> f64 {
        if let Way::Own { direct } = self.way {
            return if direct { v } else { v.round() };
        }
        let v = v.clamp(self.low, self.high);
        match self.way {
            Way::Own { .. } => v,
            Way::Event(low, high) => {
                let (low, high) = (f64::from(low), f64::from(high));
                (low + (v - self.low) / (self.high - self.low) * (high - low)).round()
            }
            Way::Set(..) => (v / self.least).round() * self.least,
        }
    }
}

/// A percentage from `low`, its event's numbers at both ends. The rest by the file's rule: 0.
const fn percent(key: &'static str, event: &'static str, low: f64, ends: (i32, i32)) -> ValueOut {
    ValueOut {
        key,
        event,
        low,
        high: 100.0,
        least: 1.0,
        round: false,
        rest: 0.0,
        way: Way::Event(ends.0, ends.1),
        read: None,
        covers: &[],
    }
}

/// A trim: -100 to 100 %, stepped by 0.1 % at the least.
const fn trim(key: &'static str, event: &'static str, simvar: &'static str) -> ValueOut {
    ValueOut {
        least: 0.1,
        read: Some(Read {
            simvar,
            unit: "percent over 100",
            times: 100.0,
        }),
        ..percent(key, event, -100.0, (-16383, 16383))
    }
}

/// A number the event takes as it is, times `scale` (the baro's 16).
const fn plain(
    key: &'static str,
    event: &'static str,
    ends: (i32, i32),
    scale: i32,
    read: (&'static str, &'static str),
) -> ValueOut {
    ValueOut {
        key,
        event,
        low: ends.0 as f64,
        high: ends.1 as f64,
        least: 1.0,
        round: false,
        rest: if ends.0 > 0 { ends.0 as f64 } else { 0.0 },
        way: Way::Event(ends.0 * scale, ends.1 * scale),
        read: Some(Read {
            simvar: read.0,
            unit: read.1,
            times: 1.0,
        }),
        covers: &[],
    }
}

/// On or Off, a light: 1 or 0.
const fn switch(key: &'static str, event: &'static str) -> ValueOut {
    ValueOut {
        high: 1.0,
        ..percent(key, event, 0.0, (0, 1))
    }
}

/// The throttles: the event MSFS itself sends for a bound axis (heard): it moves the aircraft's own levers (the
/// A320neo's, whose detents read them) where `AXIS_THROTTLE_SET` moves its engines only; -16384 (idle, 0 %) to 16384, exact on
/// the 172.
const THROTTLE: (i32, i32) = (-16384, 16384);
/// The sim's two other families, controls of their own and not other names of the first: what each moves depends on the aircraft. On the TBM
/// 930 all three give the same power and none moves the cockpit's lever.
const AXIS_THROTTLE: (i32, i32) = (-16383, 16383);
const PLAIN_THROTTLE: (i32, i32) = (0, 16384);

/// The first list (IDEAS.md "Value commands", "The review of the second pass", point 6's table), then the sim's other names for
/// the same things: **every one is a control of its own**, the user's to pick, as what each moves depends on the aircraft. In `addon.toml`'s order. The first four keys are the axes' of format 6, kept.
pub const VALUES: &[ValueOut] = &[
    ValueOut {
        covers: &["throttle1", "throttle2", "throttle3", "throttle4"],
        ..percent("throttle", "THROTTLE_AXIS_SET_EX1", 0.0, THROTTLE)
    },
    // The other way round (by feel: a stick's left, -1, is the event's high end).
    percent("ailerons", "AXIS_AILERONS_SET", -100.0, (16383, -16383)),
    percent("elevator", "AXIS_ELEVATOR_SET", -100.0, (-16383, 16383)),
    percent("rudder", "AXIS_RUDDER_SET", -100.0, (-16383, 16383)),
    percent("throttle1", "THROTTLE1_AXIS_SET_EX1", 0.0, THROTTLE),
    percent("throttle2", "THROTTLE2_AXIS_SET_EX1", 0.0, THROTTLE),
    percent("throttle3", "THROTTLE3_AXIS_SET_EX1", 0.0, THROTTLE),
    percent("throttle4", "THROTTLE4_AXIS_SET_EX1", 0.0, THROTTLE),
    ValueOut {
        covers: &[
            "axis_throttle1",
            "axis_throttle2",
            "axis_throttle3",
            "axis_throttle4",
        ],
        ..percent("axis_throttle", "AXIS_THROTTLE_SET", 0.0, AXIS_THROTTLE)
    },
    percent("axis_throttle1", "AXIS_THROTTLE1_SET", 0.0, AXIS_THROTTLE),
    percent("axis_throttle2", "AXIS_THROTTLE2_SET", 0.0, AXIS_THROTTLE),
    percent("axis_throttle3", "AXIS_THROTTLE3_SET", 0.0, AXIS_THROTTLE),
    percent("axis_throttle4", "AXIS_THROTTLE4_SET", 0.0, AXIS_THROTTLE),
    ValueOut {
        covers: &[
            "throttle1_set",
            "throttle2_set",
            "throttle3_set",
            "throttle4_set",
        ],
        ..percent("throttle_set", "THROTTLE_SET", 0.0, PLAIN_THROTTLE)
    },
    percent("throttle1_set", "THROTTLE1_SET", 0.0, PLAIN_THROTTLE),
    percent("throttle2_set", "THROTTLE2_SET", 0.0, PLAIN_THROTTLE),
    percent("throttle3_set", "THROTTLE3_SET", 0.0, PLAIN_THROTTLE),
    percent("throttle4_set", "THROTTLE4_SET", 0.0, PLAIN_THROTTLE),
    percent("mixture_set", "MIXTURE_SET", 0.0, (0, 16384)),
    percent("prop_pitch_set", "PROP_PITCH_SET", 0.0, (0, 16384)),
    // Its share of the pedal, not of the braking: the sim makes a curve of it (60 % is less than half the brakes).
    percent(
        "axis_left_brake_set",
        "AXIS_LEFT_BRAKE_SET",
        0.0,
        (-16383, 16383),
    ),
    percent(
        "axis_right_brake_set",
        "AXIS_RIGHT_BRAKE_SET",
        0.0,
        (-16383, 16383),
    ),
    percent("flaps_set", "FLAPS_SET", 0.0, (0, 16383)),
    ValueOut {
        read: Some(Read {
            simvar: "SPOILERS HANDLE POSITION",
            unit: "percent over 100",
            times: 100.0,
        }),
        ..percent("spoilers_set", "SPOILERS_SET", 0.0, (0, 16384))
    },
    trim(
        "elevator_trim_set",
        "ELEVATOR_TRIM_SET",
        "ELEVATOR TRIM PCT",
    ),
    trim(
        "aileron_trim_set_ex1",
        "AILERON_TRIM_SET_EX1",
        "AILERON TRIM PCT",
    ),
    trim(
        "rudder_trim_set_ex1",
        "RUDDER_TRIM_SET_EX1",
        "RUDDER TRIM PCT",
    ),
    // The sim's other names for the controls above.
    percent("aileron_set", "AILERON_SET", -100.0, (16383, -16383)),
    percent("elevator_set", "ELEVATOR_SET", -100.0, (-16383, 16383)),
    percent("rudder_set", "RUDDER_SET", -100.0, (-16383, 16383)),
    percent("axis_mixture_set", "AXIS_MIXTURE_SET", 0.0, (-16383, 16383)),
    percent(
        "axis_propeller_set",
        "AXIS_PROPELLER_SET",
        0.0,
        (-16383, 16383),
    ),
    percent("axis_flaps_set", "AXIS_FLAPS_SET", 0.0, (-16383, 16383)),
    ValueOut {
        read: Some(Read {
            simvar: "SPOILERS HANDLE POSITION",
            unit: "percent over 100",
            times: 100.0,
        }),
        ..percent("axis_spoiler_set", "AXIS_SPOILER_SET", 0.0, (-16383, 16383))
    },
    trim(
        "axis_elev_trim_set",
        "AXIS_ELEV_TRIM_SET",
        "ELEVATOR TRIM PCT",
    ),
    // Whole percents.
    ValueOut {
        least: 1.0,
        way: Way::Event(-100, 100),
        ..trim("aileron_trim_set", "AILERON_TRIM_SET", "AILERON TRIM PCT")
    },
    ValueOut {
        least: 1.0,
        way: Way::Event(-100, 100),
        ..trim("rudder_trim_set", "RUDDER_TRIM_SET", "RUDDER TRIM PCT")
    },
    ValueOut {
        round: true,
        ..plain(
            "heading_bug_set",
            "HEADING_BUG_SET",
            (0, 359),
            1,
            ("AUTOPILOT HEADING LOCK DIR", "degrees"),
        )
    },
    ValueOut {
        way: Way::Set("AUTOPILOT ALTITUDE LOCK VAR", "feet"),
        ..plain(
            "ap_alt_var_set_english",
            "AP_ALT_VAR_SET_ENGLISH",
            (0, 50_000),
            1,
            ("AUTOPILOT ALTITUDE LOCK VAR", "feet"),
        )
    },
    plain(
        "ap_spd_var_set",
        "AP_SPD_VAR_SET",
        (0, 400),
        1,
        ("AUTOPILOT AIRSPEED HOLD VAR", "knots"),
    ),
    // The sim rounds it to 100.
    ValueOut {
        least: 100.0,
        ..plain(
            "ap_vs_var_set_english",
            "AP_VS_VAR_SET_ENGLISH",
            (-5000, 5000),
            1,
            ("AUTOPILOT VERTICAL HOLD VAR", "feet/minute"),
        )
    },
    // Hectopascals; the event takes them times 16.
    plain(
        "kohlsman_set",
        "KOHLSMAN_SET",
        (950, 1050),
        16,
        ("KOHLSMAN SETTING MB:1", "millibars"),
    ),
    switch("landing_lights_set", "LANDING_LIGHTS_SET"),
    switch("taxi_lights_set", "TAXI_LIGHTS_SET"),
    switch("nav_lights_set", "NAV_LIGHTS_SET"),
    switch("beacon_lights_set", "BEACON_LIGHTS_SET"),
    switch("strobes_set", "STROBES_SET"),
];

/// The values "Brakes" holds, at [`BRAKES_AT`] % ([`How::Holds`]): two holds, by the same rule as any.
pub const BRAKES: [&str; 2] = ["axis_left_brake_set", "axis_right_brake_set"];
pub const BRAKES_AT: f64 = 100.0;

/// The first commands, "Most used"'s start: the gear, the flaps, the lights, the parking brake, the
/// autopilot. The catalogue (IDEAS.md "The add-on's catalogue") grows it.
pub const COMMANDS: &[Cmd] = &[
    Cmd {
        key: "gear_toggle",
        event: "GEAR_TOGGLE",
        name: "Toggle the landing gear",
        category: "Gear",
        how: How::Once,
    },
    Cmd {
        key: "gear_up",
        event: "GEAR_UP",
        name: "Landing gear up",
        category: "Gear",
        how: How::Once,
    },
    Cmd {
        key: "gear_down",
        event: "GEAR_DOWN",
        name: "Landing gear down",
        category: "Gear",
        how: How::Once,
    },
    Cmd {
        key: "flaps_incr",
        event: "FLAPS_INCR",
        name: "Flaps one notch down",
        category: "Flaps",
        how: How::Once,
    },
    Cmd {
        key: "flaps_decr",
        event: "FLAPS_DECR",
        name: "Flaps one notch up",
        category: "Flaps",
        how: How::Once,
    },
    Cmd {
        key: "parking_brakes",
        event: "PARKING_BRAKES",
        name: "Toggle the parking brake",
        category: "Brakes",
        how: How::Once,
    },
    Cmd {
        key: "landing_lights_toggle",
        event: "LANDING_LIGHTS_TOGGLE",
        name: "Toggle the landing lights",
        category: "Lights",
        how: How::Once,
    },
    Cmd {
        key: "taxi_lights_toggle",
        event: "TOGGLE_TAXI_LIGHTS",
        name: "Toggle the taxi lights",
        category: "Lights",
        how: How::Once,
    },
    Cmd {
        key: "nav_lights_toggle",
        event: "TOGGLE_NAV_LIGHTS",
        name: "Toggle the navigation lights",
        category: "Lights",
        how: How::Once,
    },
    Cmd {
        key: "beacon_toggle",
        event: "TOGGLE_BEACON_LIGHTS",
        name: "Toggle the beacon",
        category: "Lights",
        how: How::Once,
    },
    Cmd {
        key: "strobes_toggle",
        event: "STROBES_TOGGLE",
        name: "Toggle the strobes",
        category: "Lights",
        how: How::Once,
    },
    Cmd {
        key: "ap_master",
        event: "AP_MASTER",
        name: "Toggle the autopilot",
        category: "Autopilot",
        how: How::Once,
    },
    // Held commands (format 8, IDEAS.md "Held commands").
    Cmd {
        key: "brakes",
        event: "AXIS_LEFT_BRAKE_SET",
        name: "Brakes",
        category: "Brakes",
        how: How::Holds,
    },
    Cmd {
        key: "elev_trim_up",
        event: "ELEV_TRIM_UP",
        name: "Elevator trim up",
        category: "Trim",
        how: How::Repeat,
    },
    Cmd {
        key: "elev_trim_dn",
        event: "ELEV_TRIM_DN",
        name: "Elevator trim down",
        category: "Trim",
        how: How::Repeat,
    },
];

pub fn numeric() -> impl Iterator<Item = &'static Var> {
    VARS.iter().filter(|v| !matches!(v.kind, Kind::Text(..)))
}

/// The list on the wire, after the `hello`: a `state` line per state, then a `number` line per number (the
/// `addon.toml`'s order: the GUI's numbering). The states the sim says as text first (the aircraft's category, the
/// broadest, an entry reads "Airplane piston 2"), though they come last in [`VARS`] for the data's
/// columns: updates go by name, so the two orders are free of each other.
pub fn declare() -> Vec<String> {
    let texts = VARS.iter().filter(|v| matches!(v.kind, Kind::Text(..)));
    let states = texts.chain(VARS.iter().filter(|v| matches!(v.kind, Kind::State(..))));
    let numbers = VARS
        .iter()
        .filter(|v| matches!(v.kind, Kind::Number { .. }));
    states
        .chain(numbers)
        .map(|v| match v.kind {
            Kind::State(values, _) | Kind::Text(values, _) => {
                format!("state {} {}", v.key, values.join(" "))
            }
            Kind::Number { unit, .. } => format!("number {} {unit}", v.key),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidestick_core::game::addon::AddonFile;
    use sidestick_core::game::link::GameLink;
    use std::time::Duration;

    /// Its `addon.toml` says what its list declares, in the same order (the GUI's numbering, one numbering).
    #[test]
    fn its_list_file_is_what_it_declares() {
        let file = AddonFile::parse(include_str!("../addon.toml")).expect("addon.toml reads");
        // Its commands (output to the game): the same keys, names and categories as COMMANDS, one-shots, in order.
        let listed: Vec<(&str, &str, Option<&str>)> = (file.commands.iter())
            .map(|c| (c.key.as_str(), c.name.as_str(), c.category.as_deref()))
            .collect();
        let ours: Vec<(&str, &str, Option<&str>)> = (COMMANDS.iter())
            .map(|c| (c.key, c.name, Some(c.category)))
            .collect();
        assert_eq!(listed, ours);
        // Their events (format 9), the same: a profile's name or key is one control. "Brakes" is ours, two events.
        for c in COMMANDS {
            let listed = file.commands.iter().find(|x| x.key == c.key).unwrap();
            let event = (c.how != How::Holds).then_some(c.event);
            assert_eq!(listed.event.as_deref(), event, "{}", c.key);
        }
        // Their marks (format 8): how each acts here, the same.
        let marks: Vec<sidestick_core::game::addon::Mark> =
            file.commands.iter().map(|c| c.mark).collect();
        let hows: Vec<sidestick_core::game::addon::Mark> = (COMMANDS.iter())
            .map(|c| match c.how {
                How::Once => sidestick_core::game::addon::Mark::OneShot,
                How::Repeat => sidestick_core::game::addon::Mark::WhileHeld,
                How::Holds => sidestick_core::game::addon::Mark::Holdable,
            })
            .collect();
        assert_eq!(marks, hows);
        assert!(file.commands.iter().all(|c| c.range.is_none()));
        assert!(
            COMMANDS.iter().all(|c| !c.event.is_empty()
                && c.event.bytes().all(|b| b.is_ascii_uppercase() || b == b'_')),
            "the sim's events, upper case"
        );
        // Its values (format 10): the same keys, events, ends, steps, rests and covers as VALUES, in order.
        assert_eq!(file.value_commands.len(), VALUES.len());
        for (listed, ours) in file.value_commands.iter().zip(VALUES) {
            let key = ours.key;
            assert_eq!(
                (listed.key.as_str(), listed.event.as_str()),
                (key, ours.event)
            );
            let span = [listed.span.low, listed.span.high, listed.span.least].map(|a| a.as_f64());
            assert_eq!(span, [ours.low, ours.high, ours.least], "{key}");
            assert_eq!(listed.span.round, ours.round, "{key}");
            assert_eq!(listed.rest.as_f64(), ours.rest, "{key}");
            assert_eq!(listed.covers, ours.covers, "{key}");
            // A "Step" offered is one it can read, and only then.
            use sidestick_core::game::value::Does;
            let steps = listed.does.iter().any(|d| matches!(d, Does::Step(_)));
            assert_eq!(
                steps,
                ours.read.is_some(),
                "{key}: a step needs its reading"
            );
            // No value covers itself or one that covers others: each ends on values of its own.
            let own = |k: &&str| VALUES.iter().any(|v| v.key == *k && v.covers.is_empty());
            assert!(ours.covers.iter().all(own), "{key}");
            // Shown under the category the add-on starts with.
            let category = listed.category.as_deref().expect("a category");
            assert!(
                file.control_categories.iter().any(|c| c.name == category),
                "{key}: {category}"
            );
        }
        assert!(BRAKES.iter().all(|b| VALUES.iter().any(|v| v.key == *b)));
        // In the catalogue from the start: the four axes as before and the two brakes (point 23).
        let start: Vec<&str> = (file.value_commands.iter().filter(|v| v.start))
            .map(|v| v.key.as_str())
            .collect();
        assert_eq!(start[..4], ["throttle", "ailerons", "elevator", "rudder"]);
        assert_eq!(start[4..], BRAKES);
        assert_eq!(file.signature, crate::translate::SIGNATURE);
        // What it loads and the user may point at ("Find it…"), as `main.rs`'s lookup names it.
        let needs = file.needs.as_ref().expect("[needs]");
        assert_eq!(
            (needs.file.as_str(), needs.name.as_str()),
            ("SimConnect.dll", "SimConnect")
        );
        let mut link = GameLink::default();
        link.line("hello 1 msfs", Duration::ZERO).unwrap();
        for line in declare() {
            link.line(&line, Duration::ZERO)
                .unwrap_or_else(|e| panic!("{line}: {e:?}"));
        }
        let (values, mut states, mut numbers) = link.declared();
        assert!(values.is_empty());
        let mut file_states: Vec<(&str, &[String])> = (file.states.iter())
            .map(|s| (s.key.as_str(), s.values.as_slice()))
            .collect();
        let mut file_numbers: Vec<(&str, &str)> = (file.numbers.iter())
            .map(|n| (n.key.as_str(), n.unit.as_str()))
            .collect();
        states.sort_unstable();
        numbers.sort_unstable();
        file_states.sort_unstable();
        file_numbers.sort_unstable();
        assert_eq!(states, file_states);
        assert_eq!(numbers, file_numbers);
        let order: Vec<&str> = (file.states.iter().map(|s| s.key.as_str()))
            .chain(file.numbers.iter().map(|n| n.key.as_str()))
            .collect();
        let ours: Vec<String> = (declare().iter())
            .map(|l| l.split(' ').nth(1).unwrap().to_string())
            .collect();
        assert_eq!(order, ours, "the same order");
        // Format 2: every number says its short word; the flaps take whole notches.
        assert!(file.numbers.iter().all(|n| n.shown.is_some()));
        let flaps = file.numbers.iter().find(|n| n.key == "flaps").unwrap();
        assert!(flaps.whole && flaps.shown_many.is_some());
    }

    /// The SDK's engine types by their number, anything else `other`; the count capped at `more`.
    #[test]
    fn engines_read_as_their_states() {
        let name = |v| ENGINE_TYPES[engine_type(v)];
        assert_eq!(
            [0.0, 1.0, 2.0, 3.0, 5.0].map(name),
            ["piston", "jet", "none", "helicopter", "turboprop"]
        );
        assert_eq!([4.0, 6.0, -1.0, 1.5, f64::NAN].map(name), ["other"; 5]);
        let count = |v| ENGINE_COUNTS[engine_count(v)];
        assert_eq!([0.0, 2.0, 4.0, 8.0].map(count), ["0", "2", "4", "more"]);
    }

    /// The texts come after every number variable: the numbers' data is matched to [`VARS`] by position.
    #[test]
    fn the_texts_come_last() {
        let first_text = VARS.iter().position(|v| matches!(v.kind, Kind::Text(..)));
        let first_text = first_text.unwrap_or(VARS.len());
        assert!(
            VARS[first_text..]
                .iter()
                .all(|v| matches!(v.kind, Kind::Text(..)))
        );
        assert_eq!(numeric().count(), first_text);
    }

    #[test]
    fn the_category_reads_as_its_state() {
        let name = |t| CATEGORIES[category(t)];
        assert_eq!(
            ["Airplane", "Helicopter", "Boat", ""].map(name),
            ["airplane", "helicopter", "other", "other"]
        );
    }
}

#[cfg(test)]
mod catalogue_tests {
    use super::*;
    use sidestick_core::game::catalogue::{Catalogue, Side};

    /// The catalogue the add-on ships (`tools/catalogue.ps1`'s result) reads, and has every number the add-on
    /// reads itself, in the unit it asks (a text, `CATEGORY`, isn't a number: not in it).
    #[test]
    fn the_shipped_catalogue() {
        let c = Catalogue::parse_strict(include_str!("../catalogue.toml"))
            .expect("catalogue.toml reads, strictly: no field of the maker's");
        assert!(
            c.len_of(Side::Reads) > 1000,
            "{} names",
            c.len_of(Side::Reads)
        );
        for v in VARS.iter().filter(|v| !matches!(v.kind, Kind::Text(..))) {
            let (name, n) = match v.simvar.rsplit_once(':') {
                Some((name, n)) => (name, Some(n)),
                None => (v.simvar, None),
            };
            let hit = c
                .find(v.simvar, Side::Reads)
                .unwrap_or_else(|| panic!("{} not in the catalogue", v.simvar));
            let e = c.entry(hit);
            assert_eq!(e.name, name);
            assert!(e.numbered || n.is_none(), "{}", v.simvar);
        }
        // Every name the list offers is one the form takes, with its unit (a numbered one with its 1).
        use sidestick_core::game::typed::{TypedKind, TypedName};
        for (_, cat) in c.categories_of(Side::Reads) {
            for e in &cat.entries {
                let name = if e.numbered {
                    e.with_number(1)
                } else {
                    e.name.clone()
                };
                let def = TypedName::new(&name, Some(&e.unit), TypedKind::Plain);
                assert!(
                    def.problems().is_empty(),
                    "{name} ({}): {:?}",
                    e.unit,
                    def.problems()
                );
            }
        }
    }
}

#[cfg(test)]
mod send_once_tests {
    use super::*;

    /// The brakes have no one-shot; a one-shot and a trim do.
    #[test]
    fn the_brakes_are_never_sent_once() {
        let brakes = COMMANDS
            .iter()
            .find(|c| c.how == How::Holds)
            .expect("the brakes");
        assert!(!sendable_once(brakes.key));
        assert!(sendable_once("gear_toggle"));
        let trim = COMMANDS
            .iter()
            .find(|c| c.how == How::Repeat)
            .expect("a trim");
        assert!(sendable_once(trim.key));
        assert!(!sendable_once("not_ours"));
    }
}

#[cfg(test)]
mod catalogue_command_tests {
    use super::*;
    use sidestick_core::game::catalogue::{Catalogue, Side};
    use sidestick_core::game::command::GameCommand;

    /// The controls catalogue's rule on the SDK's whole list (IDEAS.md "The controls catalogue", the review of the
    /// planning pass, points 1 and 2): the words place about half, the SDK's pages the rest, and the names that read two
    /// ways land where they should.
    #[test]
    fn the_rule_files_the_sdks_events() {
        use sidestick_core::game::addon::AddonFile;
        let c = Catalogue::parse_strict(include_str!("../catalogue.toml")).unwrap();
        let file = AddonFile::parse(include_str!("../addon.toml")).unwrap();
        for (name, category) in [
            // A whole part only: LIGHT isn't FLIGHT, COM isn't COMPLETE nor a compass.
            ("TOGGLE_FLIGHT_DIRECTOR", "autopilot"),
            ("ADF_COMPLETE_SET", "radios"),
            ("COM1_RADIO_SWAP", "radios"),
            // Two words: the first category in the file's order.
            ("NAV_LIGHTS_ON", "lights"),
            ("AP_NAV1_HOLD", "autopilot"),
            ("HELICOPTER_ENGINE_1_BEEP_TRIM_SET", "engine"),
            ("AUTOBRAKE_LO_SET", "brakes"),
            ("PARKING_BRAKES", "brakes"),
            ("STROBES_TOGGLE", "lights"),
            ("ELEV_TRIM_UP", "trim"),
            ("AXIS_SPOILER_SET", "spoilers"),
            // No word: the SDK's page.
            ("YAW_DAMPER_TOGGLE", "autopilot"),
            ("AILERONS_LEFT", "flight-controls"),
            // In no list: a word still files it, else "Other".
            ("A32NX_GEAR_LEVER", "gear"),
            ("MY_OWN_EVENT", "other"),
        ] {
            assert_eq!(file.rule(name, Some(&c)), category, "{name}");
        }
        // Every page the file names is one of the SDK's, and only "Miscellaneous" has no category of ours.
        let pages: Vec<&str> = (c.categories.iter().filter(|c| c.side == Side::Sends))
            .map(|c| c.name.as_str())
            .collect();
        let named: Vec<&str> = (file.control_categories.iter().flat_map(|c| &c.pages))
            .map(String::as_str)
            .collect();
        assert!(named.iter().all(|p| pages.contains(p)), "{named:?}");
        let left: Vec<&&str> = pages.iter().filter(|p| !named.contains(p)).collect();
        assert_eq!(left, [&"Miscellaneous"]);
        // How many the words alone place, of the commands and of the values.
        let placed = |side| {
            (c.categories_of(side)
                .map(|(i, _)| i)
                .collect::<Vec<_>>()
                .into_iter())
            .flat_map(|i| c.entries_of(i, side))
            .filter(|h| file.rule(&c.entry(*h).name, None) != "other")
            .count()
        };
        // (673 and 262 counted in the review, STROBE and the add-on's own values since).
        assert_eq!((placed(Side::Sends), placed(Side::Values)), (676, 271));
        // Whether a name takes a value: the SDK's list says it, else its form.
        assert!(
            !file.takes_value("AUTOBRAKE_LO_SET", Some(&c)),
            "a plain command"
        );
        assert!(file.takes_value("AXIS_MIXTURE_SET", Some(&c)));
        assert!(
            file.takes_value("axis_my_own", Some(&c)) && file.takes_value("MY_LEVER_SET", None)
        );
        assert!(!file.takes_value("MY_SETTING_TOGGLE", Some(&c)));
    }

    /// No control is grayed as another's name: what each moves depends on the aircraft, so all of them are the user's to pick.
    #[test]
    fn no_control_is_the_same_as_another() {
        let file =
            sidestick_core::game::addon::AddonFile::parse(include_str!("../addon.toml")).unwrap();
        for v in &file.value_commands {
            assert!(v.same.is_empty(), "{}", v.event);
        }
        // Each name the measuring probe knows is one, sent as itself.
        for name in [
            "AXIS_FLAPS_SET",
            "AXIS_MIXTURE_SET",
            "AILERON_TRIM_SET",
            "RUDDER_SET",
        ] {
            let key = &file.value_named(name).unwrap().key;
            assert!(
                VALUES.iter().any(|v| v.key == key && v.event == name),
                "{name}"
            );
        }
    }

    /// The sim's three families of throttles, each sending its own event.
    #[test]
    fn the_throttles_are_controls_of_their_own() {
        let file =
            sidestick_core::game::addon::AddonFile::parse(include_str!("../addon.toml")).unwrap();
        for n in ["", "1", "2", "3", "4"] {
            for (event, half) in [
                (format!("THROTTLE{n}_AXIS_SET_EX1"), 0.0),
                (format!("AXIS_THROTTLE{n}_SET"), 0.0),
                (format!("THROTTLE{n}_SET"), 8192.0),
            ] {
                let said = file.value_named(&event).unwrap();
                let ours = VALUES.iter().find(|v| v.key == said.key).unwrap();
                assert_eq!(ours.event, event);
                assert_eq!(ours.sim_number(50.0), half, "{event}");
                assert_eq!(ours.covers.len(), if n.is_empty() { 4 } else { 0 });
            }
        }
    }

    /// The catalogue's commands (its out entries, IDEAS.md "The add-on's catalogue", point 10): about the SDK's 1,900
    /// events, each one a typed command takes as it is (sent the way "Type a name…" sends one), and every event the
    /// add-on sends itself among them (its commands and its axes): the script read the right tables.
    #[test]
    fn the_shipped_commands() {
        let c = Catalogue::parse_strict(include_str!("../catalogue.toml")).unwrap();
        let n = c.len_of(Side::Sends) + c.len_of(Side::Values);
        assert!(n > 1500, "{n} commands");
        assert!(
            c.find("GEAR_TOGGLE", Side::Sends).is_some()
                && c.find("AXIS_THROTTLE_SET", Side::Sends).is_none()
        );
        let mut seen = std::collections::HashSet::new();
        assert!(
            c.len_of(Side::Values) > 300,
            "{} values",
            c.len_of(Side::Values)
        );
        for cat in c.categories.iter().filter(|c| c.side == Side::Sends) {
            for e in &cat.entries {
                // A value by its name (`AXIS_…`, `…_SET`), never a button's command.
                let named = e.name.starts_with("AXIS_") || e.name.contains("_SET");
                assert!(!e.value || named, "{} a value", e.name);
                assert!(seen.insert(e.name.as_str()), "{} twice", e.name);
                let typed = GameCommand::typed("msfs", &e.name)
                    .unwrap_or_else(|why| panic!("{} not taken: {why}", e.name));
                assert_eq!(typed.name, e.name, "taken as it is");
            }
        }
        for cmd in COMMANDS {
            assert!(
                c.find(cmd.event, Side::Sends)
                    .or(c.find(cmd.event, Side::Values))
                    .is_some(),
                "{} not in the catalogue's commands",
                cmd.event
            );
        }
        let file =
            sidestick_core::game::addon::AddonFile::parse(include_str!("../addon.toml")).unwrap();
        let names =
            (file.value_commands.iter()).flat_map(|v| std::iter::once(&v.event).chain(&v.same));
        for name in names {
            assert!(c.find(name, Side::Values).is_some(), "{} a value", name);
        }
    }
}

#[cfg(test)]
mod value_tests {
    use super::*;

    fn value(key: &str) -> &'static ValueOut {
        VALUES.iter().find(|v| v.key == key).unwrap()
    }

    /// The numbers the probe sent and what the sim read back (its log): each value's own line gives them.
    #[test]
    fn the_numbers_measured() {
        for (key, v, sent) in [
            ("mixture_set", 50.0, 8192.0),
            ("mixture_set", 100.0, 16384.0),
            ("flaps_set", 100.0, 16383.0),
            ("flaps_set", 0.0, 0.0),
            ("elevator_trim_set", -100.0, -16383.0),
            ("elevator_trim_set", 0.0, 0.0),
            ("aileron_trim_set_ex1", 0.2, 33.0),
            ("throttle", 0.0, -16384.0),
            ("throttle", 100.0, 16384.0),
            ("throttle2", 50.0, 0.0),
            ("axis_left_brake_set", 0.0, -16383.0),
            ("axis_right_brake_set", 100.0, 16383.0),
            ("heading_bug_set", 270.0, 270.0),
            ("ap_vs_var_set_english", -2500.0, -2500.0),
            ("kohlsman_set", 1013.0, 16208.0),
            ("ap_alt_var_set_english", 10_000.4, 10_000.0),
            ("strobes_set", 1.0, 1.0),
            // The other way round.
            ("ailerons", -100.0, 16383.0),
            ("elevator", -100.0, -16383.0),
            // Never past an end: a negative flaps number reads full, a negative speed 990.
            ("flaps_set", -20.0, 0.0),
            ("ap_spd_var_set", -50.0, 0.0),
        ] {
            assert_eq!(value(key).sim_number(v), sent, "{key} at {v}");
        }
        // A stick mapped straight, as before the values: the same numbers from the same -1 to 1.
        for (key, at, sent) in [
            ("throttle", -1.0, -16384.0),
            ("throttle", 0.0, 0.0),
            ("ailerons", -1.0, 16383.0),
            ("ailerons", 1.0, -16383.0),
            ("rudder", 7.0, 16383.0),
        ] {
            let v = value(key);
            assert_eq!(v.sim_number(v.of_axis(at)), sent, "{key} at {at}");
        }
    }

    /// SideStick's `Span` says the same of an end and of a turn.
    #[test]
    fn ends_and_turns_as_sidesticks() {
        use sidestick_core::game::addon::AddonFile;
        use sidestick_core::game::value::Amount;
        let file = AddonFile::parse(include_str!("../addon.toml")).unwrap();
        let a = |v: f64| Amount::new(v).unwrap();
        for (theirs, ours) in file.value_commands.iter().zip(VALUES) {
            for v in [
                -6000.0, -50.0, -0.3, 0.0, 42.0, 357.0, 359.5, 360.0, 60_000.0,
            ] {
                assert_eq!(theirs.span.fit(a(v)), a(ours.fit(v)), "{} {v}", ours.key);
                let now = ours.fit(v);
                for (by, wrap) in [(5.0, true), (-5.0, true), (5.0, false), (-0.2, false)] {
                    let to = theirs.span.step(a(now), a(by), wrap);
                    assert_eq!(to, a(ours.step(now, by, wrap)), "{} {now} {by}", ours.key);
                }
            }
        }
    }
}
