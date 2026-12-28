// SPDX-License-Identifier: GPL-3.0-only
// With an additional permission for SimConnect (GPL section 7): see SIMCONNECT-PERMISSION.txt.

//! `--measure <aircraft>`: the measuring probe (IDEAS.md "Value commands", "Data before design" and "The review of the
//! measuring probe"), run by hand with a flight loaded, on the ground. Per pair (a value
//! event and the reading that shows it, paired by hand: [`PAIRS`]), it sends a few numbers and reads back what the sim
//! shows, once a sim frame, then tries the reading set directly when the SDK marks it settable. Facts only, our own:
//! what moved, how far, in which direction, whether it holds. Everything put back after its pair.
//!
//! This part is pure (the pairs, the numbers sent, the reading of the answers: tested anywhere); `simconnect::measure`
//! plays it.

/// What a pair sends: a range's ends (the probe sends the ends, the quarters, the middle and one past each end), or
/// a few values as they are (a coded one: the radios' Hz, BCD).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Sends {
    Range(i64, i64),
    Values(&'static [i64]),
}

/// A value event and the reading that shows it, with the reading's unit as the probe asks it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pair {
    pub event: &'static str,
    pub read: &'static str,
    pub unit: &'static str,
    pub sends: Sends,
    /// The SDK marks the reading settable: the probe sets it directly too.
    pub settable: bool,
}

const fn pair(
    event: &'static str,
    read: &'static str,
    unit: &'static str,
    sends: Sends,
    settable: bool,
) -> Pair {
    Pair {
        event,
        read,
        unit,
        sends,
        settable,
    }
}

const AXIS: Sends = Sends::Range(-16383, 16383);
const HALF: Sends = Sends::Range(0, 16383);
const BOOL: Sends = Sends::Values(&[1, 0]);

/// The pairs, by hand (IDEAS.md: what pilots map): names and units from `catalogue.toml` (the SDK's
/// facts), the ranges sent from the SDK's event pages (to be measured: that's the point).
pub const PAIRS: &[Pair] = &[
    // Trims.
    pair(
        "AXIS_ELEV_TRIM_SET",
        "ELEVATOR TRIM PCT",
        "percent over 100",
        AXIS,
        false,
    ),
    pair(
        "ELEVATOR_TRIM_SET",
        "ELEVATOR TRIM PCT",
        "percent over 100",
        AXIS,
        false,
    ),
    pair(
        "AILERON_TRIM_SET",
        "AILERON TRIM PCT",
        "percent over 100",
        Sends::Range(-100, 100),
        true,
    ),
    pair(
        "RUDDER_TRIM_SET",
        "RUDDER TRIM PCT",
        "percent over 100",
        Sends::Range(-100, 100),
        true,
    ),
    // Their finer twins: a range as the elevator's, where the two above take whole percents.
    pair(
        "AILERON_TRIM_SET_EX1",
        "AILERON TRIM PCT",
        "percent over 100",
        AXIS,
        true,
    ),
    pair(
        "RUDDER_TRIM_SET_EX1",
        "RUDDER TRIM PCT",
        "percent over 100",
        AXIS,
        true,
    ),
    // Flight controls.
    pair(
        "AXIS_ELEVATOR_SET",
        "ELEVATOR POSITION",
        "position 16k",
        AXIS,
        true,
    ),
    pair(
        "ELEVATOR_SET",
        "ELEVATOR POSITION",
        "position 16k",
        AXIS,
        true,
    ),
    pair(
        "AXIS_AILERONS_SET",
        "AILERON POSITION",
        "position 16k",
        AXIS,
        true,
    ),
    pair(
        "AILERON_SET",
        "AILERON POSITION",
        "position 16k",
        AXIS,
        true,
    ),
    pair(
        "AXIS_RUDDER_SET",
        "RUDDER POSITION",
        "position 16k",
        AXIS,
        true,
    ),
    pair("RUDDER_SET", "RUDDER POSITION", "position 16k", AXIS, true),
    // Flaps and spoilers.
    pair(
        "AXIS_FLAPS_SET",
        "FLAPS HANDLE PERCENT",
        "percent over 100",
        AXIS,
        false,
    ),
    pair(
        "FLAPS_SET",
        "FLAPS HANDLE PERCENT",
        "percent over 100",
        HALF,
        false,
    ),
    pair("FLAPS_SET", "FLAPS HANDLE INDEX", "number", HALF, true),
    pair(
        "AXIS_SPOILER_SET",
        "SPOILERS HANDLE POSITION",
        "percent over 100",
        AXIS,
        true,
    ),
    pair(
        "SPOILERS_SET",
        "SPOILERS HANDLE POSITION",
        "percent over 100",
        HALF,
        true,
    ),
    pair("SPOILERS_ARM_SET", "SPOILERS ARMED", "bool", BOOL, false),
    // Brakes.
    pair(
        "AXIS_LEFT_BRAKE_SET",
        "BRAKE LEFT POSITION",
        "position 32k",
        AXIS,
        true,
    ),
    pair(
        "AXIS_RIGHT_BRAKE_SET",
        "BRAKE RIGHT POSITION",
        "position 32k",
        AXIS,
        true,
    ),
    pair(
        "AXIS_LEFT_BRAKE_LINEAR_SET",
        "BRAKE LEFT POSITION",
        "position 32k",
        AXIS,
        true,
    ),
    pair(
        "AXIS_RIGHT_BRAKE_LINEAR_SET",
        "BRAKE RIGHT POSITION",
        "position 32k",
        AXIS,
        true,
    ),
    pair(
        "PARKING_BRAKE_SET",
        "BRAKE PARKING POSITION",
        "bool",
        BOOL,
        false,
    ),
    // Engine levers (engine 1).
    pair(
        "AXIS_THROTTLE_SET",
        "GENERAL ENG THROTTLE LEVER POSITION:1",
        "percent",
        AXIS,
        true,
    ),
    pair(
        "THROTTLE_SET",
        "GENERAL ENG THROTTLE LEVER POSITION:1",
        "percent",
        HALF,
        true,
    ),
    pair(
        "AXIS_THROTTLE1_SET",
        "GENERAL ENG THROTTLE LEVER POSITION:1",
        "percent",
        AXIS,
        true,
    ),
    pair(
        "THROTTLE1_SET",
        "GENERAL ENG THROTTLE LEVER POSITION:1",
        "percent",
        HALF,
        true,
    ),
    pair(
        "AXIS_MIXTURE_SET",
        "GENERAL ENG MIXTURE LEVER POSITION:1",
        "percent",
        AXIS,
        true,
    ),
    pair(
        "MIXTURE_SET",
        "GENERAL ENG MIXTURE LEVER POSITION:1",
        "percent",
        HALF,
        true,
    ),
    pair(
        "AXIS_MIXTURE1_SET",
        "GENERAL ENG MIXTURE LEVER POSITION:1",
        "percent",
        AXIS,
        true,
    ),
    pair(
        "AXIS_PROPELLER_SET",
        "GENERAL ENG PROPELLER LEVER POSITION:1",
        "percent",
        AXIS,
        true,
    ),
    pair(
        "PROP_PITCH_SET",
        "GENERAL ENG PROPELLER LEVER POSITION:1",
        "percent",
        HALF,
        true,
    ),
    pair(
        "COWLFLAP1_SET",
        "RECIP ENG COWL FLAP POSITION:1",
        "percent",
        HALF,
        true,
    ),
    // Autopilot.
    pair(
        "HEADING_BUG_SET",
        "AUTOPILOT HEADING LOCK DIR",
        "degrees",
        Sends::Range(0, 359),
        true,
    ),
    pair(
        "AP_ALT_VAR_SET_ENGLISH",
        "AUTOPILOT ALTITUDE LOCK VAR",
        "feet",
        Sends::Range(0, 40000),
        true,
    ),
    pair(
        "AP_SPD_VAR_SET",
        "AUTOPILOT AIRSPEED HOLD VAR",
        "knots",
        Sends::Range(0, 400),
        false,
    ),
    pair(
        "AP_VS_VAR_SET_ENGLISH",
        "AUTOPILOT VERTICAL HOLD VAR",
        "feet/minute",
        Sends::Range(-5000, 5000),
        true,
    ),
    pair(
        "AP_MAX_BANK_SET",
        "AUTOPILOT MAX BANK ID",
        "number",
        Sends::Values(&[0, 1, 2, 3, 4]),
        false,
    ),
    // The baro: millibars × 16 (the SDK's page).
    pair(
        "KOHLSMAN_SET",
        "KOHLSMAN SETTING MB:1",
        "millibars",
        Sends::Values(&[15200, 16208, 16800]),
        false,
    ),
    // Radios: in Hz, and the older BCD (118.50 as 0x1850).
    pair(
        "COM_RADIO_SET_HZ",
        "COM ACTIVE FREQUENCY:1",
        "MHz",
        Sends::Values(&[118_000_000, 121_500_000, 136_975_000]),
        false,
    ),
    pair(
        "COM_STBY_RADIO_SET_HZ",
        "COM STANDBY FREQUENCY:1",
        "MHz",
        Sends::Values(&[118_000_000, 124_350_000, 136_975_000]),
        false,
    ),
    pair(
        "COM_RADIO_SET",
        "COM ACTIVE FREQUENCY:1",
        "MHz",
        Sends::Values(&[0x1850, 0x2150, 0x3297]),
        false,
    ),
    pair(
        "NAV1_RADIO_SET_HZ",
        "NAV ACTIVE FREQUENCY:1",
        "MHz",
        Sends::Values(&[108_000_000, 112_300_000, 117_950_000]),
        false,
    ),
    pair(
        "NAV1_STBY_SET_HZ",
        "NAV STANDBY FREQUENCY:1",
        "MHz",
        Sends::Values(&[108_000_000, 112_300_000, 117_950_000]),
        false,
    ),
    pair(
        "NAV2_RADIO_SET_HZ",
        "NAV ACTIVE FREQUENCY:2",
        "MHz",
        Sends::Values(&[108_000_000, 112_300_000, 117_950_000]),
        false,
    ),
    pair(
        "ADF_ACTIVE_SET",
        "ADF ACTIVE FREQUENCY:1",
        "kHz",
        Sends::Values(&[0x0200_0000, 0x0350_0000, 0x1500_0000]),
        false,
    ),
    // The transponder: its code in BCD (1200 as 0x1200), read as a number.
    pair(
        "XPNDR_SET",
        "TRANSPONDER CODE:1",
        "number",
        Sends::Values(&[0x1200, 0x7000, 0x2345]),
        false,
    ),
    // Lights: on, off; the panel's dimmer.
    pair("LANDING_LIGHTS_SET", "LIGHT LANDING", "bool", BOOL, true),
    pair("TAXI_LIGHTS_SET", "LIGHT TAXI", "bool", BOOL, true),
    pair("NAV_LIGHTS_SET", "LIGHT NAV", "bool", BOOL, true),
    pair("BEACON_LIGHTS_SET", "LIGHT BEACON", "bool", BOOL, true),
    pair("STROBES_SET", "LIGHT STROBE", "bool", BOOL, true),
    pair("PANEL_LIGHTS_SET", "LIGHT PANEL", "bool", BOOL, true),
    // Not PANEL_LIGHTS_POWER_SETTING_SET: on the 172 every number put the dimmer at 0, none brought it back.
    pair(
        "ADF_CARD_SET",
        "ADF CARD",
        "degrees",
        Sends::Range(0, 359),
        false,
    ),
];

/// The numbers a pair sends, in order: for a range, its low end, a quarter, the middle, three quarters, its high end,
/// then one past each end (an eighth of the span beyond), then the first quarter again: a value that depends on the ones
/// before it (a step per send) would pass for a line otherwise. Values as they are.
pub fn numbers(sends: Sends) -> Vec<i64> {
    match sends {
        Sends::Values(v) => v.to_vec(),
        Sends::Range(lo, hi) => {
            let span = hi - lo;
            vec![
                lo,
                lo + span / 4,
                lo + span / 2,
                hi - span / 4,
                hi,
                hi + span / 8,
                lo - span / 8,
                lo + span / 4,
            ]
        }
    }
}

/// How many of [`numbers`] are inside the range (the past-the-ends ones come after).
fn inside(sends: Sends) -> usize {
    match sends {
        Sends::Values(v) => v.len(),
        Sends::Range(..) => 5,
    }
}

/// What the lever watch listens to, from the catalogue: the engine readings with their units (a numbered one for engines 1
/// and 2) and the throttle commands.
pub fn watched() -> (Vec<(String, String)>, Vec<String>) {
    let catalogue = include_str!("../catalogue.toml");
    let (read, commands) = catalogue
        .split_once("\n[[command_category]]")
        .unwrap_or((catalogue, ""));
    let field = |line: &str, key: &str| {
        let rest = line.split_once(&format!("{key} = \""))?.1;
        Some(rest.split_once('"')?.0.to_string())
    };
    let entries = |part: &str| -> Vec<String> {
        (part.lines().map(str::trim))
            .filter(|l| l.starts_with("{ name = "))
            .map(String::from)
            .collect()
    };
    let engine = ["THROTTLE", "THRUST", "LEVER", "ENG ", "REVERSE"];
    let mut reads = Vec::new();
    for line in entries(read) {
        let (Some(name), Some(unit)) = (field(&line, "name"), field(&line, "unit")) else {
            continue;
        };
        if !engine.iter().any(|w| name.contains(w)) {
            continue;
        }
        if line.contains("numbered = true") {
            reads.extend([1, 2].map(|n| (format!("{name}:{n}"), unit.clone())));
        } else {
            reads.push((name, unit));
        }
    }
    let events = (entries(commands).iter())
        .filter_map(|l| field(l, "name"))
        .filter(|n| n.contains("THROTTLE") || n.contains("REVERS") || n.contains("THRUST"))
        .collect();
    (reads, events)
}

/// The number sent as the event's data (a DWORD: a negative one as its two's complement).
pub fn as_data(n: i64) -> u32 {
    n as i32 as u32
}

/// How much a reading at rest may tremble, in its unit: more is still moving.
pub fn grain(pair: &Pair) -> f64 {
    match pair.unit {
        "percent" => 0.05,
        "percent over 100" => 0.0005,
        "position 16k" => 8.0,
        "position 32k" => 16.0,
        _ => 0.0,
    }
}

/// The last reading of a watch, and whether it has held for `hold` (a sim moving a lever over a few frames: the watch
/// ends early once it holds). None: nothing read.
pub fn settled(
    reads: &[(std::time::Duration, f64)],
    hold: std::time::Duration,
    grain: f64,
) -> Option<(f64, bool)> {
    let &(last_at, last) = reads.last()?;
    let still = |v: f64| (v - last).abs() <= grain.max(1e-9 * last.abs());
    let since = reads
        .iter()
        .rev()
        .take_while(|(_, v)| still(*v))
        .last()
        .map_or(last_at, |(t, _)| *t);
    Some((last, last_at.saturating_sub(since) >= hold))
}

/// What a pair does, read from its answers.
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// Nothing read after any send (the sim quiet or closed): nothing to say.
    NotRead,
    /// Nothing moved.
    Ignored,
    /// A few positions only (a bool, an index): the distinct values read, in order.
    Steps(Vec<f64>),
    /// A straight line: read = slope × sent + offset, how straight (r², 1 is a line), the reads at the range's ends,
    /// and what one past each end did.
    Line {
        slope: f64,
        offset: f64,
        r2: f64,
        low: f64,
        high: f64,
        past: Past,
    },
    /// A line once the number sent is read as BCD (0x2150 as 2150): read = slope × digits + offset.
    Coded { slope: f64, offset: f64 },
    /// Still moving when the watch ended: its numbers are caught on the way, no shape read from them (the A320neo's
    /// throttle, engines running: it follows the thrust for seconds).
    Moving,
    /// The same number read two different values: what it does depends on where it was (the 172's autopilot altitude,
    /// 1000 ft closer per send), not a set.
    Walks { first: f64, again: f64 },
    /// Moved, but not as a line (a curve, a coding we don't know): the pairs as they are.
    Other,
}

/// What a number past a range's end did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Past {
    /// Held at the end.
    Clamps,
    /// Went on past it.
    Goes,
    /// Something else (back to the start: a wrap; refused).
    Other,
    /// Nothing sent past the ends (values as they are), or not read there.
    NotTried,
}

/// The verdict from the reading before and each number sent with what it read.
pub fn verdict(sends: Sends, before: f64, points: &[(i64, f64)]) -> Verdict {
    let tol = |a: f64| 1e-6 * a.abs().max(1.0);
    // A send with no reading (NaN) says nothing: out of every test below.
    let n = inside(sends).min(points.len());
    let within: Vec<(i64, f64)> = read_only(&points[..n]);
    if within.is_empty() {
        return Verdict::NotRead;
    }
    if read_only(points)
        .iter()
        .all(|(_, r)| (r - before).abs() <= tol(before))
    {
        return Verdict::Ignored;
    }
    if let (Sends::Range(..), Some(&(_, first)), Some(&(_, again))) =
        (sends, points.get(1), points.get(7))
    {
        let span = within
            .iter()
            .map(|(_, r)| *r)
            .fold(f64::NEG_INFINITY, f64::max)
            - within.iter().map(|(_, r)| *r).fold(f64::INFINITY, f64::min);
        if (first - again).abs() > 0.01 * span {
            return Verdict::Walks { first, again };
        }
    }
    let mut distinct: Vec<f64> = Vec::new();
    for (_, r) in &within {
        if !distinct.iter().any(|d| (d - r).abs() <= tol(*d)) {
            distinct.push(*r);
        }
    }
    // Two values sent (a bool), or a range read as three positions at most (an index).
    let few = match sends {
        Sends::Values(_) => within.len() <= 2,
        Sends::Range(..) => distinct.len() <= 3,
    };
    if few {
        return Verdict::Steps(distinct);
    }
    let raw = line(&within);
    if let Some((slope, offset, r2)) = coded(sends, &within)
        && r2 > 0.9999
        && raw.is_none_or(|(_, _, raw)| r2 > raw + 1e-6)
    {
        return Verdict::Coded { slope, offset };
    }
    let Some((slope, offset, r2)) = raw.filter(|(_, _, r2)| *r2 >= 0.99) else {
        return Verdict::Other;
    };
    let (low, high) = (within[0].1, within[within.len() - 1].1);
    let past = match (sends, points.get(n), points.get(n + 1)) {
        (Sends::Range(..), Some(&(_, over)), Some(&(_, under)))
            if over.is_finite() && under.is_finite() && within.len() == n =>
        {
            // A hair past the end is still held there (16384 for a range to 16383): an eighth of the span was asked.
            let hair = 1e-3 * (high - low).abs();
            let clamped = (over - high).abs() <= hair && (under - low).abs() <= hair;
            let goes = (over - high) * (high - low) > 0.0 && (low - under) * (high - low) > 0.0;
            if clamped {
                Past::Clamps
            } else if goes {
                Past::Goes
            } else {
                Past::Other
            }
        }
        _ => Past::NotTried,
    };
    Verdict::Line {
        slope,
        offset,
        r2,
        low,
        high,
        past,
    }
}

/// A least-squares line through (sent, read): slope, offset, r². None for fewer than two points or no spread.
pub fn line(points: &[(i64, f64)]) -> Option<(f64, f64, f64)> {
    let n = points.len() as f64;
    if points.len() < 2 {
        return None;
    }
    let mx = points.iter().map(|(x, _)| *x as f64).sum::<f64>() / n;
    let my = points.iter().map(|(_, y)| *y).sum::<f64>() / n;
    let sxx: f64 = points.iter().map(|(x, _)| (*x as f64 - mx).powi(2)).sum();
    let sxy: f64 = points
        .iter()
        .map(|(x, y)| (*x as f64 - mx) * (y - my))
        .sum();
    let syy: f64 = points.iter().map(|(_, y)| (y - my).powi(2)).sum();
    if sxx == 0.0 {
        return None;
    }
    let slope = sxy / sxx;
    let r2 = if syy == 0.0 {
        1.0
    } else {
        sxy * sxy / (sxx * syy)
    };
    Some((slope, my - slope * mx, r2))
}

/// The points with a reading.
fn read_only(points: &[(i64, f64)]) -> Vec<(i64, f64)> {
    points
        .iter()
        .copied()
        .filter(|(_, r)| r.is_finite())
        .collect()
}

/// The decimal digits of a BCD number (0x2150 → 2150). None: a digit past 9, not BCD.
pub fn bcd_decode(n: i64) -> Option<i64> {
    let (mut n, mut out, mut place) = (u64::try_from(n).ok()?, 0i64, 1i64);
    while n > 0 {
        let digit = (n & 0xf) as i64;
        if digit > 9 {
            return None;
        }
        out += digit * place;
        place *= 10;
        n >>= 4;
    }
    Some(out)
}

/// A number as BCD (2150 → 0x2150). None: negative, or more than the 8 digits an event's data holds.
pub fn bcd_encode(n: i64) -> Option<i64> {
    if !(0..=99_999_999).contains(&n) {
        return None;
    }
    let (mut n, mut out, mut shift) = (n, 0i64, 0);
    while n > 0 {
        out |= (n % 10) << shift;
        shift += 4;
        n /= 10;
    }
    Some(out)
}

/// The line through (digits, read), when the values sent are all BCD (three at least, or anything fits).
fn coded(sends: Sends, within: &[(i64, f64)]) -> Option<(f64, f64, f64)> {
    if !matches!(sends, Sends::Values(_)) || within.len() < 3 {
        return None;
    }
    let digits: Option<Vec<(i64, f64)>> = within
        .iter()
        .map(|&(n, r)| Some((bcd_decode(n)?, r)))
        .collect();
    line(&digits?)
}

/// Whether a reading is back where it was: a thousandth, but a frequency to its kHz, and a surface to a
/// thousandth of its travel (one that rests trembles around 0).
pub fn is_back(pair: &Pair, after: f64, before: f64) -> bool {
    let tol = match pair.unit {
        "percent" => 0.1,
        "MHz" => 1e-3,
        "position 16k" => 16.0,
        _ => 1e-3 * before.abs().max(1.0),
    };
    (after - before).abs() <= tol
}

/// The event that puts every throttle at idle (the sim's F1). Not an axis' low end: on an Airbus the axis can cover the
/// reverse too, idle somewhere above it.
pub const IDLE_EVENT: &str = "THROTTLE_CUT";

/// Whether a pair moves a throttle.
pub fn throttle(pair: &Pair) -> bool {
    pair.event.contains("THROTTLE")
}

/// A way to put a reading back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Way {
    /// The event, with this number: first, since it moves all it moved (`AXIS_THROTTLE_SET`: every engine).
    Send(i64),
    /// The reading set directly.
    Set(f64),
    /// Every throttle at idle ([`IDLE_EVENT`]).
    Idle,
}

/// The ways to put a reading back, in the order to try them, each checked before the next: worked out from whatever was
/// read so far (a run stopped after two sends too); `rested`: every reading had stopped moving, or its numbers say
/// nothing. **A throttle ends on idle** when nothing else brought it back: never left with the engines up. Empty: nothing known yet (send the rest of the range to learn it).
pub fn ways_back(pair: &Pair, before: f64, points: &[(i64, f64)], rested: bool) -> Vec<Way> {
    let mut ways = Vec::new();
    let mut add = |w: Way| {
        if !ways.contains(&w) {
            ways.push(w);
        }
    };
    let n = inside(pair.sends).min(points.len());
    let mut within = read_only(&points[..n]);
    let verdict = verdict(pair.sends, before, points);
    // One that walks: no number of its brings it back.
    let moved = rested
        && !matches!(
            verdict,
            Verdict::Ignored | Verdict::NotRead | Verdict::Walks { .. }
        );
    if moved {
        // A number that read it exactly.
        if let Some(&(n, _)) = within
            .iter()
            .find(|(_, r)| (r - before).abs() <= 1e-6 * before.abs().max(1.0))
        {
            add(Way::Send(n));
        }
        let values = matches!(pair.sends, Sends::Values(_));
        match verdict {
            Verdict::Coded { slope, offset } => {
                let digits = (before - offset) / slope;
                if digits.is_finite()
                    && let Some(n) = bcd_encode(digits.round() as i64)
                {
                    add(Way::Send(n));
                }
            }
            // A frequency can sit outside the few values sent: the line says where.
            Verdict::Line { slope, offset, .. } if values => {
                let n = (before - offset) / slope;
                if n.is_finite() {
                    // In Hz: to the kHz, the reading's own noise (136.975008) would name a channel that isn't one.
                    let grid = if pair.unit == "MHz" { 1000.0 } else { 1.0 };
                    add(Way::Send(((n / grid).round() * grid) as i64));
                }
            }
            _ if values => {}
            // A range: between the two sends that read either side of it (a line, a curve, a range half sent).
            _ => {
                within.sort_by_key(|(n, _)| *n);
                for w in within.windows(2) {
                    let ((a, ra), (b, rb)) = (w[0], w[1]);
                    if ra != rb && (before - ra) * (before - rb) <= 0.0 {
                        let n = a as f64 + (before - ra) / (rb - ra) * (b - a) as f64;
                        add(Way::Send(n.round() as i64));
                    }
                }
            }
        }
    }
    if pair.settable {
        add(Way::Set(before));
    }
    // Nothing exact: the nearest it read.
    if moved
        && let Some(&(n, _)) = within
            .iter()
            .min_by(|(_, a), (_, b)| (a - before).abs().total_cmp(&(b - before).abs()))
    {
        add(Way::Send(n));
    }
    if throttle(pair) && !points.is_empty() {
        // At idle before: idle is the way back. A number that read the same could be the reverse.
        if before <= 1.0 {
            return vec![Way::Idle];
        }
        ways.push(Way::Idle);
    }
    ways
}

/// The plane as the start check reads it. None: not read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Start {
    pub on_ground: Option<bool>,
    pub parking_brake: Option<bool>,
    /// Engines 1 to 4, running or not.
    pub engines: [Option<bool>; 4],
}

/// Why the run can't start on this plane (empty: it can). Something not read counts as wrong.
pub fn start_refused(s: &Start) -> Vec<String> {
    let mut why = Vec::new();
    match s.on_ground {
        Some(true) => {}
        Some(false) => why.push("the plane is in the air".into()),
        None => why.push("on the ground or not: not read".into()),
    }
    match s.parking_brake {
        Some(true) => {}
        Some(false) => why.push("the parking brake is released".into()),
        None => why.push("the parking brake: not read".into()),
    }
    for (i, e) in s.engines.iter().enumerate() {
        match e {
            Some(false) => {}
            Some(true) => why.push(format!("engine {} is running", i + 1)),
            None => why.push(format!("engine {}: not read", i + 1)),
        }
    }
    why
}

/// What setting the reading directly did, from every reading of the second after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direct {
    /// Read back as set, and still a second later.
    Holds,
    /// Read back as set, then the sim put its own value back.
    Overwritten,
    /// Never read back as set.
    Refused,
}

pub fn direct(set: f64, reads: &[f64]) -> Direct {
    let near = |v: &f64| (v - set).abs() <= 1e-4 * set.abs().max(1.0);
    match (reads.iter().any(near), reads.last().is_some_and(near)) {
        (_, true) => Direct::Holds,
        (true, false) => Direct::Overwritten,
        (false, false) => Direct::Refused,
    }
}

/// The readings to set directly after `verdict`, `now` the reading at this moment: each one away from the reading before
/// it, or a set the sim refused would look held.
pub fn targets(verdict: &Verdict, points: &[(i64, f64)], now: f64) -> Vec<f64> {
    let mut all: Vec<f64> = match verdict {
        Verdict::Line { low, high, .. } => vec![*low, (low + high) / 2.0, *high],
        Verdict::Steps(d) => d.clone(),
        _ => read_only(points).iter().map(|(_, r)| *r).take(3).collect(),
    };
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-3 * b.abs().max(1.0);
    if all.first().is_some_and(|t| near(*t, now)) {
        all.reverse();
    }
    let mut last = now;
    all.retain(|t| {
        let away = !near(*t, last);
        if away {
            last = *t;
        }
        away
    });
    all
}

/// The verdict in a few words, for the report.
pub fn words(v: &Verdict) -> String {
    match v {
        Verdict::NotRead => "not read (no answer after any send)".into(),
        Verdict::Moving => "moves, still on its way when read: its numbers mean nothing".into(),
        Verdict::Walks { first, again } => format!(
            "not a set: the same number read {first:.4}, then {again:.4}, depending on where it was"
        ),
        Verdict::Coded { slope, offset } => {
            format!("BCD: read = {slope:.6e} x digits + {offset:.4}")
        }
        Verdict::Ignored => "ignored (nothing moved)".into(),
        Verdict::Steps(d) => format!(
            "steps: {}",
            d.iter()
                .map(|x| format!("{x:.4}"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Verdict::Line {
            slope,
            offset,
            r2,
            low,
            high,
            past,
        } => format!(
            "a line: read = {slope:.6e} x sent + {offset:.4} (r2 {r2:.5}), {low:.4} to {high:.4}, past the ends: {}",
            match past {
                Past::Clamps => "clamps",
                Past::Goes => "goes on",
                Past::Other => "something else",
                Past::NotTried => "not tried",
            }
        ),
        Verdict::Other => "moved, not as a line (see the numbers)".into(),
    }
}

/// The readings where the value changed, the first one included.
pub fn changes(reads: &[(std::time::Duration, f64)]) -> Vec<(std::time::Duration, f64)> {
    let mut out: Vec<(std::time::Duration, f64)> = Vec::new();
    for &(at, v) in reads {
        if out.last().is_none_or(|(_, was)| *was != v) {
            out.push((at, v));
        }
    }
    out
}

/// What writing `value` over `before` did, in a few words, from every reading of the seconds after it.
pub fn written(before: f64, value: f64, reads: &[f64]) -> &'static str {
    if reads.is_empty() {
        return "not read after the write";
    }
    let back = |v: f64| (v - before).abs() <= 1e-6 * before.abs().max(1.0);
    if back(value) {
        return "written as it already was: says nothing, try another number";
    }
    match direct(value, reads) {
        Direct::Holds => "it holds",
        Direct::Overwritten if reads.last().is_some_and(|v| back(*v)) => {
            "taken, then back by itself (a knob's click does that)"
        }
        Direct::Overwritten => "taken, then another value put there",
        Direct::Refused if reads.iter().any(|v| !back(*v)) => "moved, never to the number written",
        Direct::Refused => {
            "never seen there: refused, or taken and cleared within a frame (look at the plane)"
        }
    }
}

/// `<name>[|<unit>]` and its number, as `--write` takes them. None: no name, or not a number.
pub fn write_arg(name: &str, number: &str) -> Option<(String, String, f64)> {
    let (name, unit) = name.split_once('|').unwrap_or((name, "number"));
    let value: f64 = number.trim().parse().ok()?;
    let name = name.trim();
    (!name.is_empty() && value.is_finite()).then(|| (name.into(), unit.trim().into(), value))
}

/// The throttles `--gentle` moves, each with the numbers of its idle and its full power: the add-on's (`AXIS_…`), the ones MSFS itself sends
/// for a bound axis (`…_AXIS_SET_EX1`, heard with the probe), then what it sends right after them, and when the cockpit's lever is dragged
/// (`THROTTLE1_SET`): which engines and which levers does each move?
pub const GENTLE: [(&str, i64, i64); 7] = [
    ("AXIS_THROTTLE_SET", -16383, 16383),
    ("AXIS_THROTTLE1_SET", -16383, 16383),
    ("THROTTLE_AXIS_SET_EX1", -16383, 16383),
    ("THROTTLE1_AXIS_SET_EX1", -16383, 16383),
    ("THROTTLE2_AXIS_SET_EX1", -16383, 16383),
    ("THROTTLE_SET", 0, 16383),
    ("THROTTLE1_SET", 0, 16383),
];

/// What each is sent, in percent of the axis' range: never more than 30, engines running. Not less than 30 once: the A320neo's
/// levers stay at idle up to about a quarter.
pub const GENTLE_PERCENT: [i64; 3] = [10, 30, 0];

/// A percent of a throttle's range, from its idle to its full power.
pub fn throttle_percent((_, idle, full): (&str, i64, i64), percent: i64) -> i64 {
    idle + percent * (full - idle) / 100
}

/// Why `--gentle` stops at once, every throttle cut: the plane moves, or an engine's lever reads far above what was sent.
pub fn gentle_stop(ground_knots: f64, levers: &[f64]) -> Option<String> {
    if !ground_knots.is_finite() || levers.iter().any(|l| !l.is_finite()) {
        return Some("the speed or a lever isn't read".into());
    }
    if ground_knots.abs() > 1.0 {
        return Some(format!("the plane moves ({ground_knots:.1} kt)"));
    }
    (levers.iter().position(|l| l.abs() > 40.0))
        .map(|i| format!("engine {}'s lever reads {:.0} %", i + 1, levers[i]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn gentle_is_thirty_percent_at_most_and_stops() {
        assert_eq!(throttle_percent(GENTLE[0], 0), -16383);
        assert_eq!(throttle_percent(GENTLE[0], 100), 16383);
        assert_eq!(throttle_percent(GENTLE[0], 10), -13107);
        assert_eq!(throttle_percent(GENTLE[6], 30), 4914);
        assert!(GENTLE_PERCENT.iter().all(|p| (0..=30).contains(p)));
        assert_eq!(gentle_stop(0.2, &[10.0, -20.0]), None);
        assert!(gentle_stop(f64::NAN, &[0.0]).is_some());
        assert!(gentle_stop(0.0, &[0.0, f64::NAN]).is_some());
        assert!(gentle_stop(1.5, &[0.0]).unwrap().contains("moves"));
        assert!(gentle_stop(0.0, &[0.0, 45.0]).unwrap().contains("engine 2"));
        let catalogue = include_str!("../catalogue.toml");
        for (e, ..) in GENTLE {
            assert!(catalogue.contains(&format!("{{ name = \"{e}\"")), "{e}");
        }
    }

    #[test]
    fn what_a_write_did() {
        assert_eq!(written(0.0, 1.0, &[]), "not read after the write");
        assert_eq!(written(0.0, 1.0, &[0.0, 1.0, 1.0]), "it holds");
        assert!(written(0.0, 1.0, &[0.0, 1.0, 0.0]).starts_with("taken, then back"));
        assert!(written(0.0, 1.0, &[1.0, 5.0]).starts_with("taken, then another"));
        assert!(written(0.0, 1.0, &[0.0, 0.0]).starts_with("never seen"));
        assert!(written(0.0, 1.0, &[0.0, 0.4]).starts_with("moved, never"));
        assert!(written(1.0, 1.0, &[1.0]).starts_with("written as it already was"));
        let ms = Duration::from_millis;
        assert_eq!(
            changes(&[(ms(1), 0.0), (ms(2), 0.0), (ms(3), 1.0), (ms(4), 0.0)]),
            [(ms(1), 0.0), (ms(3), 1.0), (ms(4), 0.0)]
        );
    }

    #[test]
    fn a_write_is_a_name_and_a_number() {
        assert_eq!(
            write_arg("L:INI_HEADING_DIAL_UP_COMMAND", "1"),
            Some(("L:INI_HEADING_DIAL_UP_COMMAND".into(), "number".into(), 1.0))
        );
        assert_eq!(
            write_arg("AILERON TRIM PCT|percent over 100", "0.002"),
            Some(("AILERON TRIM PCT".into(), "percent over 100".into(), 0.002))
        );
        assert_eq!(write_arg("L:X", "--force"), None);
        assert_eq!(write_arg("L:X", "NaN"), None);
        assert_eq!(write_arg("|bool", "1"), None);
    }

    #[test]
    fn the_pairs_are_about_fifty_with_names_from_the_catalogue() {
        assert!((45..=60).contains(&PAIRS.len()), "{}", PAIRS.len());
        let catalogue = include_str!("../catalogue.toml");
        for p in PAIRS {
            assert!(
                catalogue.contains(&format!("{{ name = \"{}\"", p.event)),
                "{} not an event of the catalogue",
                p.event
            );
            let read = p.read.split(':').next().unwrap();
            assert!(
                catalogue.contains(&format!("{{ name = \"{read}\"")),
                "{read} not a reading of the catalogue"
            );
            // Settable as the catalogue says.
            let line = catalogue
                .lines()
                .find(|l| l.contains(&format!("{{ name = \"{read}\"")))
                .unwrap();
            assert_eq!(line.contains("settable = true"), p.settable, "{read}");
        }
    }

    #[test]
    fn a_range_sends_its_ends_quarters_middle_and_past_each_end() {
        assert_eq!(
            numbers(Sends::Range(-16383, 16383)),
            [-16383, -8192, 0, 8192, 16383, 20478, -20478, -8192]
        );
        assert_eq!(numbers(BOOL), [1, 0]);
        assert_eq!(as_data(-1), u32::MAX);
    }

    #[test]
    fn a_line_that_clamps() {
        // The trim: -16383 → -1, 16383 → 1, held at the ends past them.
        let sends = AXIS;
        let pts: Vec<(i64, f64)> = numbers(sends)
            .into_iter()
            .map(|n| (n, (n as f64 / 16383.0).clamp(-1.0, 1.0)))
            .collect();
        let v = verdict(sends, 0.1, &pts);
        let Verdict::Line {
            slope,
            low,
            high,
            past,
            ..
        } = v.clone()
        else {
            panic!("{v:?}");
        };
        assert!((slope - 1.0 / 16383.0).abs() < 1e-9);
        assert_eq!((low, high, past), (-1.0, 1.0, Past::Clamps));
        // The elevator on the 172: 16384 past 16383 is held too, and reversed.
        let surface: Vec<(i64, f64)> = numbers(sends)
            .into_iter()
            .map(|n| (n, -(n.clamp(-16384, 16384) as f64)))
            .collect();
        assert!(matches!(
            verdict(sends, -1.0, &surface),
            Verdict::Line {
                past: Past::Clamps,
                ..
            }
        ));
        let pair = &PAIRS[0];
        assert_eq!(ways_back(pair, 0.1, &pts, true)[0], Way::Send(1638));
    }

    #[test]
    fn nothing_moved_is_ignored_and_two_positions_are_steps() {
        assert_eq!(verdict(AXIS, 0.5, &[(0, 0.5), (1, 0.5)]), Verdict::Ignored);
        assert_eq!(
            verdict(BOOL, 0.0, &[(1, 1.0), (0, 0.0)]),
            Verdict::Steps(vec![1.0, 0.0])
        );
        // An index: a range read as three positions (flaps 0, 1, 2).
        let pts = [
            (0, 0.0),
            (4095, 0.0),
            (8191, 1.0),
            (12287, 1.0),
            (16383, 2.0),
            (18430, 2.0),
            (-2047, 0.0),
        ];
        assert_eq!(
            verdict(HALF, 0.0, &pts),
            Verdict::Steps(vec![0.0, 1.0, 2.0])
        );
    }

    #[test]
    fn a_step_per_send_is_no_line() {
        // The 172's AP_ALT_VAR_SET_ENGLISH, as read: straight, until a number is sent again.
        let alt = of("AP_ALT_VAR_SET_ENGLISH");
        let reads = [0.0, 1000.0, 2000.0, 3000.0, 4000.0, 5000.0, 4000.0, 5000.0];
        let pts: Vec<(i64, f64)> = numbers(alt.sends).into_iter().zip(reads).collect();
        assert_eq!(
            verdict(alt.sends, 0.0, &pts),
            Verdict::Walks {
                first: 1000.0,
                again: 5000.0
            }
        );
        assert_eq!(ways_back(alt, 0.0, &pts, true), [Way::Set(0.0)]);
    }

    #[test]
    fn a_throttle_never_ends_up() {
        // The A320neo's, as read on its way: no number of it to trust, the direct set refused, idle the last sent.
        let axis = of("AXIS_THROTTLE_SET");
        let pts = [(-16383, 0.25), (-8192, 13.9), (0, 35.2), (8192, 60.2)];
        assert_eq!(ways_back(axis, 0.25, &pts, false), [Way::Idle]);
        for p in PAIRS.iter().filter(|p| p.event.contains("THROTTLE")) {
            let Sends::Range(lo, _) = p.sends else {
                panic!("{}", p.event);
            };
            // Whatever was read, from idle or not, rested or not: a throttle's last way is idle.
            for before in [0.0, 30.0] {
                for rested in [true, false] {
                    let pts: Vec<(i64, f64)> = numbers(p.sends)
                        .into_iter()
                        .map(|n| (n, (n - lo) as f64 / 400.0 + 3.0))
                        .collect();
                    let ways = ways_back(p, before, &pts, rested);
                    assert_eq!(ways.last(), Some(&Way::Idle), "{}", p.event);
                }
            }
        }
        assert!(!throttle(of("MIXTURE_SET")));
        assert!(include_str!("../catalogue.toml").contains(&format!("{{ name = \"{IDLE_EVENT}\"")));
    }

    #[test]
    fn a_reading_that_creeps_isnt_at_rest() {
        let ms = Duration::from_millis;
        let creep: Vec<(Duration, f64)> = (0..100u32)
            .map(|i| (ms(u64::from(i) * 10), 75.0 + f64::from(i) * 0.01))
            .collect();
        let throttle = of("AXIS_THROTTLE_SET");
        assert!(!settled(&creep, ms(300), grain(throttle)).unwrap().1);
        let tremble: Vec<(Duration, f64)> = (0..100u32)
            .map(|i| (ms(u64::from(i) * 10), -7.0 - f64::from(i) * 0.02))
            .collect();
        assert!(
            settled(&tremble, ms(300), grain(of("RUDDER_SET")))
                .unwrap()
                .1
        );
    }

    #[test]
    fn the_lever_watch_listens_to_both_engines_and_the_throttle_commands() {
        let (reads, events) = watched();
        let has = |n: &str| reads.iter().any(|(r, _)| r == n);
        assert!(has("GENERAL ENG THROTTLE LEVER POSITION:1"));
        assert!(has("TURB ENG THROTTLE COMMANDED N1:2"));
        assert!(events.iter().any(|e| e == "THROTTLE1_SET"));
        assert!(
            reads.len() < 400 && events.len() < 200,
            "{} {}",
            reads.len(),
            events.len()
        );
    }

    #[test]
    fn a_frequency_is_back_to_its_khz() {
        let com = of("COM_RADIO_SET");
        assert!(!is_back(com, 118.66, 118.655));
        assert!(is_back(com, 118.655, 118.655));
        assert!(is_back(of("ELEVATOR_TRIM_SET"), 0.10712, 0.10714));
        assert!(is_back(of("RUDDER_SET"), -9.07, -7.83));
        assert!(!is_back(of("RUDDER_SET"), 300.0, 0.0));
    }

    #[test]
    fn a_settled_value_is_the_last_one() {
        let ms = Duration::from_millis;
        assert_eq!(
            settled(&[(ms(0), 0.0), (ms(20), 0.5), (ms(40), 0.5)], ms(250), 0.0),
            Some((0.5, false))
        );
        assert_eq!(
            settled(&[(ms(0), 0.0), (ms(20), 0.5), (ms(300), 0.5)], ms(250), 0.0),
            Some((0.5, true))
        );
        assert_eq!(settled(&[], ms(250), 0.0), None);
    }

    #[test]
    fn a_reading_set_directly_holds_or_not() {
        assert_eq!(direct(0.5, &[0.0, 0.5, 0.5]), Direct::Holds);
        assert_eq!(direct(0.5, &[0.0, 0.5, 0.0]), Direct::Overwritten);
        assert_eq!(direct(0.5, &[0.0, 0.0]), Direct::Refused);
        assert_eq!(direct(0.5, &[]), Direct::Refused);
    }

    fn of(event: &str) -> &'static Pair {
        PAIRS.iter().find(|p| p.event == event).unwrap()
    }

    #[test]
    fn a_reading_that_never_came_is_no_line() {
        let nan = f64::NAN;
        assert_eq!(verdict(AXIS, 0.0, &[(0, nan), (1, nan)]), Verdict::NotRead);
        assert_eq!(verdict(AXIS, 0.0, &[]), Verdict::NotRead);
        // One missing: the line from the others, nothing said past the ends.
        let pts: Vec<(i64, f64)> = numbers(AXIS)
            .into_iter()
            .map(|n| (n, if n == 16383 { nan } else { n as f64 }))
            .collect();
        let v = verdict(AXIS, 5.0, &pts);
        assert!(
            matches!(v, Verdict::Line { slope, past: Past::NotTried, .. } if (slope - 1.0).abs() < 1e-9),
            "{v:?}"
        );
        for p in PAIRS {
            for w in ways_back(p, 0.5, &[(0, nan), (1, 0.2), (2, nan)], true) {
                assert!(!matches!(w, Way::Set(v) if v.is_nan()));
            }
        }
    }

    #[test]
    fn a_run_stopped_early_still_finds_its_way_back() {
        // The elevator trim, not settable: two sends either side of it are enough.
        let trim = of("ELEVATOR_TRIM_SET");
        assert_eq!(
            ways_back(trim, -0.75, &[(-16383, -1.0), (-8192, -0.5)], true)[0],
            Way::Send(-12288)
        );
        // Not between them: the nearest only, so the player sends the rest of the range and asks again.
        assert_eq!(
            ways_back(trim, 0.2, &[(-16383, -1.0), (-8192, -0.5)], true),
            [Way::Send(-8192)]
        );
        // Nothing sent: nothing known, or the direct way.
        assert!(ways_back(trim, 0.2, &[], true).is_empty());
        let throttle = of("AXIS_THROTTLE_SET");
        assert_eq!(ways_back(throttle, 0.2, &[], true), [Way::Set(0.2)]);
        // A bool stopped after its first send, not settable: nothing read it, the "off" still to send.
        let brake = of("PARKING_BRAKE_SET");
        assert_eq!(
            ways_back(brake, 1.0, &[(1, 1.0), (0, 0.0)], true)[0],
            Way::Send(1)
        );
    }

    #[test]
    fn the_event_puts_back_first_then_the_direct_set() {
        // Every engine moved by the event: the event first, the reading of engine 1 alone after.
        let pts: Vec<(i64, f64)> = numbers(AXIS)
            .into_iter()
            .map(|n| (n, ((n as f64 + 16383.0) / 327.66).clamp(0.0, 100.0)))
            .collect();
        let ways = ways_back(of("AXIS_THROTTLE_SET"), 40.0, &pts, true);
        assert_eq!(ways[..2], [Way::Send(-3277), Way::Set(40.0)]);
    }

    #[test]
    fn a_coded_value_is_named_and_encoded_back() {
        assert_eq!(bcd_decode(0x2150), Some(2150));
        assert_eq!(bcd_decode(0x21A0), None);
        assert_eq!(bcd_encode(2150), Some(0x2150));
        assert_eq!(bcd_encode(-1), None);
        let com = of("COM_RADIO_SET");
        let pts = [(0x1850, 118.5), (0x2150, 121.5), (0x3297, 132.975)];
        let v = verdict(com.sends, 124.85, &pts);
        assert!(matches!(v, Verdict::Coded { .. }), "{v:?}");
        assert_eq!(ways_back(com, 124.85, &pts, true)[0], Way::Send(0x2485));
        // The transponder, read as its digits or as its raw code.
        let xpndr = of("XPNDR_SET");
        let digits = [(0x1200, 1200.0), (0x7000, 7000.0), (0x2345, 2345.0)];
        assert_eq!(
            ways_back(xpndr, 4321.0, &digits, true)[0],
            Way::Send(0x4321)
        );
        let raw = [(0x1200, 4608.0), (0x7000, 28672.0), (0x2345, 9029.0)];
        assert!(matches!(
            verdict(xpndr.sends, 1.0, &raw),
            Verdict::Line { .. }
        ));
        // In Hz: a plain line, the frequency before outside the three sent.
        let hz = of("NAV1_RADIO_SET_HZ");
        let pts = [
            (108_000_000, 108.0),
            (112_300_000, 112.3),
            (117_950_000, 117.95),
        ];
        assert_eq!(ways_back(hz, 110.5, &pts, true)[0], Way::Send(110_500_000));
        // The A320neo's standby radio, as read.
        let stby = of("COM_STBY_RADIO_SET_HZ");
        let pts = [
            (118_000_000, 118.0),
            (124_350_000, 124.35),
            (136_975_000, 136.975_008),
        ];
        assert_eq!(
            ways_back(stby, 122.8, &pts, true)[0],
            Way::Send(122_800_000)
        );
    }

    #[test]
    fn a_direct_set_starts_away_from_the_reading() {
        // After the last send the reading sits at the low end: the high one first.
        let line = Verdict::Line {
            slope: 1.0,
            offset: 0.0,
            r2: 1.0,
            low: 0.0,
            high: 100.0,
            past: Past::Clamps,
        };
        assert_eq!(targets(&line, &[], 0.0), [100.0, 50.0, 0.0]);
        assert_eq!(
            targets(&Verdict::Steps(vec![1.0, 0.0]), &[], 0.0),
            [1.0, 0.0]
        );
        assert!(targets(&Verdict::Ignored, &[(0, 0.5), (1, 0.5)], 0.5).is_empty());
    }

    #[test]
    fn the_start_check_refuses_what_it_cant_read() {
        let parked = Start {
            on_ground: Some(true),
            parking_brake: Some(true),
            engines: [Some(false); 4],
        };
        assert!(start_refused(&parked).is_empty());
        assert_eq!(start_refused(&Start::default()).len(), 6);
        let running = Start {
            engines: [Some(false), Some(true), Some(false), Some(false)],
            ..parked
        };
        assert_eq!(start_refused(&running), ["engine 2 is running"]);
    }
}
