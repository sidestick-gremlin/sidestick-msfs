// SPDX-License-Identifier: GPL-3.0-only
// With an additional permission for SimConnect (GPL section 7): see SIMCONNECT-PERMISSION.txt.

//! SideStick's values (IDEAS.md "Value commands", format 10): the one place that decides what each control taking a number is
//! at, whoever asks: an axis (`axis flaps_set 0.25`), a button's "Set to" (`put`), "Hold at" (`start`, `stop`) or "Step"
//! (`step`), or another hand in the sim (its autopilot, the mouse). The rules ("The review of the second
//! pass", points 16 to 21):
//!
//! - **the last one moved wins**; an axis takes back only on a **real move**, [`MOVE`] of its travel from where it stood when the
//!   other acted: a jitter at rest never undoes a button;
//! - **a hold wins while it lasts**, the last pressed over the others; let go, its axis takes back at once, else the value rests;
//! - a **step** adds to the sim's reading; its own target counts until the sim has had [`FRAMES`] frames to answer;
//! - **another hand**: a value read for "Step" that moves while its axis has sent nothing for [`STILL`] makes the axis wait too;
//! - the general throttle **covers** each engine's: worked out per engine (a *lane* here), sent as the general event when it
//!   alone drives them all, as MSFS does for a bound axis. "Brakes" is a hold on two lanes.
//!
//! Sent to the sim at most once every [`PACE`] (the sim takes 1,000 a second: the pace is for our CPU), the last value always
//! sent. Pure: the SimConnect calls are `simconnect.rs`'s.

use std::time::{Duration, Instant};

use crate::list::{BRAKES, BRAKES_AT, MAX_OWN, VALUES, ValueOut};

/// The shortest time between two sends: about a sim frame.
pub const PACE: Duration = Duration::from_millis(4);
/// An axis's real move: 2 % of its travel (-1 to 1). A first number, to be judged by hand.
pub const MOVE: f64 = 0.04;
/// How many sim frames a step's target counts before the reading does again: longer, steps would run past an aircraft's own
/// end (the 172's trim stops at -46 %) and the way back would seem dead.
pub const FRAMES: u8 = 2;
/// How long an axis has sent nothing before a reading that moves is another hand's.
pub const STILL: Duration = Duration::from_millis(500);

/// Who a lane follows; the number: the value it was asked on (its place in [`VALUES`]), the lane's own or the one covering it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Source {
    /// Nobody of ours (nothing asked yet, or another hand in the sim).
    #[default]
    Nobody,
    Axis(usize),
    Hold(usize),
    /// A button's "Set to" or "Step".
    Button(usize),
    /// Let go with no axis on it: its rest.
    Rest(usize),
}

impl Source {
    fn on(self) -> Option<usize> {
        match self {
            Self::Nobody => None,
            Self::Axis(i) | Self::Hold(i) | Self::Button(i) | Self::Rest(i) => Some(i),
        }
    }
}

/// One value that covers no other: what the sim has one of.
#[derive(Debug, Clone, Default)]
struct Lane {
    source: Source,
    /// Where it should be, in its own unit, and the sim's number last sent for it.
    want: Option<f64>,
    sent: Option<f64>,
    /// The axis that drove it last: what takes back when a hold lets go.
    axis: Option<usize>,
    /// An axis moved it in the sim: at Off it goes to its rest.
    driven: bool,
    /// Where each axis that waits stood when another acted.
    stood: Vec<(usize, f64)>,
    /// The sim's reading, in its own unit; a step's target and the frames since it went out.
    reading: Option<f64>,
    target: Option<(f64, u8)>,
    /// When an axis last sent it, and its reading once the axis was still.
    axis_sent: Option<Instant>,
    still: Option<f64>,
}

/// A button holding: its key (a value's, or `brakes`), its lanes and the number.
#[derive(Debug, Clone)]
struct Hold {
    key: String,
    on: Vec<(usize, usize)>,
    at: f64,
    /// Where it lets go, told at its start (one of the user's own); None: where the value rests.
    then: Option<f64>,
}

/// One send to the sim: the value ([`VALUES`]), its number, and whether an axis asks (never logged one by one).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Send {
    pub value: usize,
    pub number: f64,
    pub by_axis: bool,
}

/// Why a step does nothing (the log).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoStep {
    NotOurs,
    Held,
    Quiet,
    NoReading,
}

#[derive(Debug)]
pub struct Values {
    /// [`VALUES`], then the user's own as SideStick names them: only ever added to.
    all: Vec<ValueOut>,
    /// By place in `all`; one that covers others has no lane of its own (its entry unused).
    lanes: Vec<Lane>,
    /// Each axis's latest, -1 to 1, by its value's place.
    axes: Vec<Option<f64>>,
    /// Held now, the last pressed last.
    holds: Vec<Hold>,
    last: Option<Instant>,
    /// Refused by the sim this connect: never sent.
    unknown: Vec<usize>,
}

impl Default for Values {
    fn default() -> Self {
        Self {
            all: VALUES.to_vec(),
            lanes: vec![Lane::default(); VALUES.len()],
            axes: vec![None; VALUES.len()],
            holds: Vec::new(),
            last: None,
            unknown: Vec::new(),
        }
    }
}

fn place(all: &[ValueOut], key: &str) -> Option<usize> {
    all.iter().position(|v| v.key == key)
}

/// The lanes `value` moves: those it covers, else its own.
fn lanes_of(all: &[ValueOut], value: &ValueOut, at: usize) -> Vec<usize> {
    match value.covers {
        [] => vec![at],
        covers => covers.iter().filter_map(|k| place(all, k)).collect(),
    }
}

/// What a hold's key is on: each lane with the value it was asked on. Empty: not one of ours.
fn held_on(all: &[ValueOut], key: &str) -> Vec<(usize, usize)> {
    if key == "brakes" {
        return (BRAKES.iter().filter_map(|k| place(all, k)))
            .map(|i| (i, i))
            .collect();
    }
    let Some(i) = place(all, key) else {
        return Vec::new();
    };
    lanes_of(all, &all[i], i)
        .into_iter()
        .map(|l| (l, i))
        .collect()
}

impl Values {
    /// Whether `key` is held by a value (`start`, `stop`): one of [`VALUES`], one of the user's, or "Brakes".
    pub fn is_held_here(&self, key: &str) -> bool {
        key == "brakes" || place(&self.all, key).is_some()
    }

    /// The value at `i` ([`Send::value`]).
    pub fn get(&self, i: usize) -> &ValueOut {
        &self.all[i]
    }

    /// Every value, ours then the user's own, in their places.
    pub fn all(&self) -> &[ValueOut] {
        &self.all
    }

    /// A value of the user's own (`value typed-5 COWLFLAP1_SET`): a lane of its own under `key`, for good. Its place when it's
    /// new, to name to the sim; None: known already (told again at our start), or past [`MAX_OWN`].
    pub fn name(&mut self, key: &str, name: &str) -> Option<usize> {
        if place(&self.all, key).is_some() || self.all.len() >= VALUES.len() + MAX_OWN {
            return None;
        }
        self.all.push(ValueOut::own(key, name));
        self.lanes.push(Lane::default());
        self.axes.push(None);
        Some(self.all.len() - 1)
    }

    /// An axis's ends on one of the user's own (`ends typed-5 0 16383 0`), and where it rests: what its axis drives goes where
    /// the new ones say. False: not one of theirs.
    pub fn ends(&mut self, key: &str, (low, high): (f64, f64), rest: f64) -> bool {
        let Some(i) = place(&self.all, key).filter(|i| *i >= VALUES.len()) else {
            return false;
        };
        let v = &mut self.all[i];
        (v.low, v.high, v.rest) = (low, high, rest);
        if let (Source::Axis(_), Some(at)) = (self.lanes[i].source, self.axes[i]) {
            self.lanes[i].want = Some(self.all[i].of_axis(at));
        }
        true
    }

    /// SideStick's axis for `key`, -1 to 1. False: not one of ours.
    pub fn axis(&mut self, key: &str, at: f64) -> bool {
        let Some(i) = place(&self.all, key) else {
            return false;
        };
        self.axes[i] = Some(at);
        for l in lanes_of(&self.all, &self.all[i], i) {
            let held = self.is_held(l);
            let lane = &mut self.lanes[l];
            let stood = lane.stood.iter().find(|(a, _)| *a == i).map(|s| s.1);
            // The first value of an axis takes at once; one that waits, on a real move.
            let moved = stood.is_none_or(|s| (at - s).abs() >= MOVE - 1e-9);
            if held {
                if lane.axis.is_none() || moved && stood.is_some() {
                    lane.axis = Some(i);
                }
            } else if lane.source == Source::Axis(i) {
                lane.want = Some(self.all[i].of_axis(at));
            } else if moved {
                self.follow(l, i, at);
            }
        }
        true
    }

    /// Lane `l` follows axis `i`, at `at`: sent even if it was the last number we sent (another hand may have moved it).
    fn follow(&mut self, l: usize, i: usize, at: f64) {
        self.wait(l);
        let lane = &mut self.lanes[l];
        lane.stood.retain(|(a, _)| *a != i);
        lane.source = Source::Axis(i);
        lane.axis = Some(i);
        lane.want = Some(self.all[i].of_axis(at));
        lane.sent = None;
        lane.target = None;
    }

    /// Every axis on lane `l` waits from where it stands: something else moves it.
    fn wait(&mut self, l: usize) {
        let stood = (self.axes.iter().enumerate())
            .filter(|(i, _)| lanes_of(&self.all, &self.all[*i], *i).contains(&l))
            .filter_map(|(i, at)| Some((i, (*at)?)))
            .collect();
        self.lanes[l].stood = stood;
        self.lanes[l].still = None;
    }

    fn is_held(&self, l: usize) -> bool {
        self.holds.iter().any(|h| h.on.iter().any(|(x, _)| *x == l))
    }

    /// SideStick no longer drives this axis: never told again at a new flight. Either no profile drives it any more, and it's at
    /// its rest already, or it gave way to another on the same engines (K16: the general throttle, an engine's), wherever it was:
    /// what it still moved goes to the other axis on it, to the rest with none.
    pub fn free(&mut self, key: &str) {
        let Some(i) = place(&self.all, key) else {
            return;
        };
        self.axes[i] = None;
        let mut handed = Vec::new();
        for (l, lane) in self.lanes.iter_mut().enumerate() {
            let other = (self.axes.iter().enumerate())
                .filter(|(a, _)| lanes_of(&self.all, &self.all[*a], *a).contains(&l))
                .find_map(|(a, at)| Some((a, (*at)?)));
            lane.stood.retain(|(a, _)| *a != i);
            if lane.axis == Some(i) {
                lane.axis = other.map(|o| o.0);
                lane.driven &= other.is_some();
            }
            if lane.source == Source::Axis(i) {
                match other {
                    Some((a, at)) => handed.push((l, a, at)),
                    None => {
                        lane.source = Source::Rest(i);
                        lane.want = Some(self.all[l].rest);
                    }
                }
            }
        }
        for (l, a, at) in handed {
            self.follow(l, a, at);
        }
    }

    /// "Set to". The lanes held keep their hold. False: not one of ours.
    pub fn put(&mut self, key: &str, to: f64) -> bool {
        let Some(i) = place(&self.all, key) else {
            return false;
        };
        for l in lanes_of(&self.all, &self.all[i], i) {
            if !self.is_held(l) {
                self.press(l, i, self.all[i].fit(to));
            }
        }
        true
    }

    fn press(&mut self, l: usize, i: usize, to: f64) {
        self.wait(l);
        let lane = &mut self.lanes[l];
        lane.source = Source::Button(i);
        lane.want = Some(to);
        lane.sent = None;
        lane.target = Some((to, 0));
    }

    /// "Step": from the sim's reading, or the last step's target while the sim hasn't answered it. `quiet`: the sim is paused or
    /// in a menu, the step is dropped, never played later (K12). Ok: where it goes.
    pub fn step(&mut self, key: &str, by: f64, wrap: bool, quiet: bool) -> Result<f64, NoStep> {
        let i = (place(&self.all, key).filter(|i| self.all[*i].read.is_some()))
            .ok_or(NoStep::NotOurs)?;
        if self.is_held(i) {
            return Err(NoStep::Held);
        }
        if quiet {
            return Err(NoStep::Quiet);
        }
        let lane = &self.lanes[i];
        let now = (lane.target.map(|t| t.0).or(lane.reading)).ok_or(NoStep::NoReading)?;
        let to = self.all[i].step(now, by, wrap);
        self.press(i, i, to);
        Ok(to)
    }

    /// "Hold at" (`at`; "Brakes" has its own number). Told again with the same number (a connect): its turn among the holds kept;
    /// another number is another press. `then`: where it lets go, one of the user's own. False: not one of ours, or a value
    /// with no number (never taken as 0).
    pub fn start(&mut self, key: &str, at: Option<f64>, then: Option<f64>) -> bool {
        let on = held_on(&self.all, key);
        let at = match (key, on.first()) {
            ("brakes", Some(_)) => BRAKES_AT,
            (_, Some(&(_, i))) => match at {
                Some(at) => self.all[i].fit(at),
                None => return false,
            },
            _ => return false,
        };
        if let Some(h) = (self.holds.iter_mut()).find(|h| h.key == key && h.at == at) {
            h.then = then;
        } else {
            self.holds.retain(|h| h.key != key);
            let (key, on) = (key.to_string(), on.clone());
            self.holds.push(Hold { key, on, at, then });
        }
        for (l, _) in on {
            self.wait(l);
            self.hold(l);
        }
        true
    }

    /// Lane `l` to its last pressed hold. False: none.
    fn hold(&mut self, l: usize) -> bool {
        let top = (self.holds.iter().rev())
            .find_map(|h| h.on.iter().find(|(x, _)| *x == l).map(|(_, i)| (*i, h.at)));
        let Some((i, at)) = top else {
            return false;
        };
        let lane = &mut self.lanes[l];
        lane.source = Source::Hold(i);
        lane.want = Some(at);
        lane.sent = None;
        lane.target = None;
        true
    }

    /// A hold let go: each lane to the hold under it, else to its axis, at once, else to its rest. **Also for one we don't hold**: a stop
    /// owed from before our own start (we died holding it) lets go of what the sim still has. False: not one of ours.
    pub fn stop(&mut self, key: &str) -> bool {
        let on = held_on(&self.all, key);
        let then = (self.holds.iter().find(|h| h.key == key)).and_then(|h| h.then);
        self.holds.retain(|h| h.key != key);
        for &(l, i) in &on {
            if self.hold(l) {
                continue;
            }
            let axis = self.lanes[l].axis;
            match axis.and_then(|a| Some((a, self.axes[a]?))) {
                Some((a, at)) => self.follow(l, a, at),
                None => {
                    let lane = &mut self.lanes[l];
                    lane.source = Source::Rest(i);
                    lane.want = Some(then.unwrap_or(self.all[i].rest));
                    lane.sent = None;
                    lane.target = None;
                }
            }
        }
        !on.is_empty()
    }

    /// A new flight (it starts from its own values): every axis takes back and is told again, every hold too; a button's
    /// "Set to" is not (point 19).
    pub fn new_flight(&mut self) {
        for l in 0..self.lanes.len() {
            let lane = &mut self.lanes[l];
            (lane.sent, lane.target, lane.reading, lane.still) = (None, None, None, None);
            if self.is_held(l) {
                continue;
            }
            let axis = self.lanes[l].axis;
            match axis.and_then(|a| Some((a, self.axes[a]?))) {
                Some((a, at)) => {
                    self.follow(l, a, at);
                    self.lanes[l].stood.clear();
                }
                None => {
                    self.lanes[l].source = Source::Nobody;
                    self.lanes[l].want = None;
                }
            }
        }
    }

    /// The same flight going on (back from a menu): what drives now told again, an axis that waits still waiting.
    pub fn again(&mut self) {
        for lane in &mut self.lanes {
            if matches!(lane.source, Source::Axis(_) | Source::Hold(_)) {
                lane.sent = None;
            }
        }
    }

    /// A new connect: every value tried again, the sim's own to start from.
    pub fn connected(&mut self) {
        self.unknown.clear();
        self.new_flight();
    }

    /// The sim refused this value: never sent this connect. True the first time.
    pub fn refused(&mut self, i: usize) -> bool {
        let new = !self.unknown.contains(&i);
        if new {
            self.unknown.push(i);
        }
        new
    }

    /// One sim frame's readings, by [`stepped`]'s order. `quiet`: the sim is paused, loading or in a menu: what moves then is no hand.
    pub fn frame(&mut self, readings: &[f64], quiet: bool, now: Instant) {
        for ((i, times), &r) in stepped().zip(readings) {
            let v = &self.all[i];
            let reading = Some(r * times).filter(|r| r.is_finite());
            let lane = &mut self.lanes[i];
            lane.reading = reading;
            if let Some((to, frames)) = &mut lane.target
                && lane.sent == Some(v.sim_number(*to))
            {
                *frames += 1;
                if *frames >= FRAMES {
                    lane.target = None;
                }
            }
            let still = (lane.axis_sent).is_some_and(|t| now.duration_since(t) >= STILL);
            let (Source::Axis(_), false, true, Some(reading)) =
                (lane.source, quiet, still, reading)
            else {
                lane.still = None;
                continue;
            };
            let was = *lane.still.get_or_insert(reading);
            // Its smallest step or more, a hair of rounding aside.
            if (reading - was).abs() >= v.least * 0.999 {
                lane.source = Source::Nobody;
                lane.want = None;
                self.wait(i);
            }
        }
    }

    /// What goes to the sim now, marked sent: nothing within [`PACE`] of the last send.
    pub fn due(&mut self, now: Instant) -> Vec<Send> {
        if self.last.is_some_and(|l| now.duration_since(l) < PACE) {
            return Vec::new();
        }
        let due = self.pending();
        for s in &due {
            for l in lanes_of(&self.all, &self.all[s.value], s.value) {
                let lane = &mut self.lanes[l];
                lane.sent = Some(s.number);
                if s.by_axis {
                    (lane.axis_sent, lane.still) = (Some(now), None);
                    lane.driven = true;
                }
            }
        }
        if !due.is_empty() {
            self.last = Some(now);
        }
        due
    }

    /// The sends waiting: the covering value's own when every lane follows it, else each lane's.
    fn pending(&self) -> Vec<Send> {
        let mut out = Vec::new();
        let mut done = vec![false; self.all.len()];
        let number = |l: usize| Some(self.all[l].sim_number(self.lanes[l].want?));
        let send = |value: usize, l: usize, number: f64| Send {
            value,
            number,
            by_axis: matches!(self.lanes[l].source, Source::Axis(_)),
        };
        for (g, v) in self.all.iter().enumerate() {
            if v.covers.is_empty() {
                continue;
            }
            done[g] = true;
            let lanes = lanes_of(&self.all, v, g);
            let Some(n) = number(lanes[0]).filter(|_| !self.unknown.contains(&g)) else {
                continue;
            };
            let together = (lanes.iter())
                .all(|&l| self.lanes[l].source.on() == Some(g) && number(l) == Some(n));
            if together {
                lanes.iter().for_each(|&l| done[l] = true);
                if lanes.iter().any(|&l| self.lanes[l].sent != Some(n)) {
                    out.push(send(g, lanes[0], n));
                }
            }
        }
        for (l, lane) in self.lanes.iter().enumerate() {
            if done[l] || self.unknown.contains(&l) {
                continue;
            }
            if let Some(n) = number(l).filter(|n| lane.sent != Some(*n)) {
                out.push(send(l, l, n));
            }
        }
        out
    }

    /// How long until a value held back by the pace may go (None: none).
    pub fn wait_for(&self, now: Instant) -> Option<Duration> {
        let last = self.last?;
        (!self.pending().is_empty()).then(|| PACE.saturating_sub(now.duration_since(last)))
    }

    /// SideStick gone (our stdin closed: Off, or it crashed): what an axis drove and what's held to their rest, once; a
    /// button's "Set to" stays, nothing holds it (K11, point 21).
    pub fn rests(&mut self) -> Vec<Send> {
        for (l, lane) in self.lanes.iter_mut().enumerate() {
            let held = matches!(lane.source, Source::Hold(_)) && lane.sent.is_some();
            // Let go a moment ago, its rest not sent yet: it still goes, where it was going.
            if matches!(lane.source, Source::Rest(_)) && lane.sent.is_none() {
                lane.driven = false;
                continue;
            }
            lane.source = Source::Nobody;
            lane.want = None;
            let then = (self.holds.iter().rev().filter(|_| held && !lane.driven))
                .find(|h| h.on.iter().any(|(x, _)| *x == l))
                .and_then(|h| h.then);
            if held || std::mem::take(&mut lane.driven) {
                // Under the value covering it: all of them resting go as one event.
                let over = self
                    .all
                    .iter()
                    .position(|v| v.covers.contains(&self.all[l].key));
                lane.source = Source::Rest(over.unwrap_or(l));
                (lane.want, lane.sent) = (Some(then.unwrap_or(self.all[l].rest)), None);
            }
        }
        self.holds.clear();
        self.last = None;
        self.due(Instant::now())
    }
}

/// The values read for "Step", in [`VALUES`]' order: their place and what a reading is multiplied by.
pub fn stepped() -> impl Iterator<Item = (usize, f64)> {
    (VALUES.iter().enumerate()).filter_map(|(i, v)| Some((i, v.read?.times)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sim to play against: the clock, and what each value's event last got.
    struct Sim {
        v: Values,
        now: Instant,
    }

    impl Sim {
        fn new() -> Self {
            Self {
                v: Values::default(),
                now: Instant::now(),
            }
        }

        fn after(&mut self, ms: u64) {
            self.now += Duration::from_millis(ms);
        }

        /// What goes out now, as (key, the number in the value's own unit).
        fn sent(&mut self) -> Vec<(&'static str, f64)> {
            self.after(10);
            shown(self.v.due(self.now))
        }

        /// A frame with `key`'s reading at `at`, in its own unit, the others at 0.
        fn frame(&mut self, key: &str, at: f64) {
            self.after(16);
            let readings: Vec<f64> = stepped()
                .map(|(i, times)| {
                    if VALUES[i].key == key {
                        at / times
                    } else {
                        0.0
                    }
                })
                .collect();
            self.v.frame(&readings, false, self.now);
        }
    }

    /// Each send, its number back in the value's own unit (to the percent, the degree, …).
    fn shown(sends: Vec<Send>) -> Vec<(&'static str, f64)> {
        (sends.iter())
            .map(|s| {
                let v = &VALUES[s.value];
                let (low, high) = (v.sim_number(v.low), v.sim_number(v.high));
                let at = v.low + (s.number - low) / (high - low) * (v.high - v.low);
                (v.key, (at * 10.0).round() / 10.0)
            })
            .collect()
    }

    const NONE: [(&str, f64); 0] = [];

    /// Many values within a pace: one send, the last; nothing when nothing changed.
    #[test]
    fn paced_and_the_last_always_sent() {
        let mut v = Values::default();
        let t = Instant::now();
        assert!(v.axis("ailerons", 0.5) && !v.axis("nope", 0.5));
        assert_eq!(shown(v.due(t)), [("ailerons", 50.0)]);
        v.axis("ailerons", 0.6);
        v.axis("ailerons", 0.7);
        assert!(v.due(t + Duration::from_millis(1)).is_empty());
        let left = v.wait_for(t + Duration::from_millis(1));
        assert_eq!(left, Some(Duration::from_millis(3)));
        assert_eq!(shown(v.due(t + PACE)), [("ailerons", 70.0)]);
        assert!(v.due(t + PACE * 3).is_empty());
        assert_eq!(v.wait_for(t + PACE * 3), None);
    }

    /// "Set to" stays and always goes, the same number again too (the mouse may have moved it); a jitter of the axis never
    /// undoes it, a real move does, a slow one as well; then the axis is followed as finely as ever.
    #[test]
    fn an_axis_takes_back_on_a_real_move() {
        let mut s = Sim::new();
        s.v.axis("flaps_set", -0.5);
        assert_eq!(s.sent(), [("flaps_set", 25.0)]);
        s.v.put("flaps_set", 100.0);
        assert_eq!(s.sent(), [("flaps_set", 100.0)]);
        s.v.put("flaps_set", 100.0);
        assert_eq!(s.sent(), [("flaps_set", 100.0)], "sent again");
        // From where it stood, not from its last value: small moves add up when they go somewhere.
        for at in [-0.48, -0.52, -0.49, -0.47] {
            s.v.axis("flaps_set", at);
            assert_eq!(s.sent(), NONE, "{at}");
        }
        s.v.axis("flaps_set", -0.46);
        assert_eq!(s.sent(), [("flaps_set", 27.0)]);
        s.v.axis("flaps_set", -0.458);
        assert_eq!(s.sent(), [("flaps_set", 27.1)]);
    }

    /// Under a hold the axis waits, however far it goes; let go, it takes back at once, from where it is now. With no axis: its
    /// rest.
    #[test]
    fn a_hold_wins_then_the_axis_or_the_rest() {
        let mut s = Sim::new();
        s.v.axis("axis_left_brake_set", -0.8);
        s.sent();
        assert!(s.v.start("axis_left_brake_set", Some(60.0), None));
        assert_eq!(s.sent(), [("axis_left_brake_set", 60.0)]);
        s.v.axis("axis_left_brake_set", 0.8);
        assert_eq!(s.sent(), NONE);
        s.v.put("axis_left_brake_set", 10.0);
        assert_eq!(s.sent(), NONE, "a set on a held value is dropped");
        // Another number: a second start.
        s.v.start("axis_left_brake_set", Some(100.0), None);
        assert_eq!(s.sent(), [("axis_left_brake_set", 100.0)]);
        s.v.stop("axis_left_brake_set");
        assert_eq!(s.sent(), [("axis_left_brake_set", 90.0)]);
        s.v.start("spoilers_set", Some(50.0), None);
        s.sent();
        s.v.stop("spoilers_set");
        assert_eq!(s.sent(), [("spoilers_set", 0.0)]);
        // A value with no number is never held at 0, a control of the user's isn't ours.
        assert!(!s.v.start("spoilers_set", None, None) && !s.v.start("typed-4", None, None));
        assert_eq!(s.sent(), NONE);
    }

    /// "Brakes" of an old profile and one brake held at 60 %: the last pressed wins on that brake, the other takes back.
    #[test]
    fn brakes_is_two_holds() {
        let (left, right) = (BRAKES[0], BRAKES[1]);
        let mut s = Sim::new();
        s.v.start("brakes", None, None);
        assert_eq!(s.sent(), [(left, 100.0), (right, 100.0)]);
        s.v.start(left, Some(60.0), None);
        assert_eq!(s.sent(), [(left, 60.0)]);
        // Told again (a connect): its turn kept.
        s.v.start("brakes", None, None);
        assert_eq!(s.sent(), [(left, 60.0), (right, 100.0)]);
        s.v.stop(left);
        assert_eq!(s.sent(), [(left, 100.0)]);
        s.v.stop("brakes");
        assert_eq!(s.sent(), [(left, 0.0), (right, 0.0)]);
    }

    /// A stop for what this process never held (the one before it died holding it, the stop owed): let go all the same.
    #[test]
    fn a_stop_owed_lets_go() {
        let mut s = Sim::new();
        s.v.stop("axis_left_brake_set");
        assert_eq!(s.sent(), [("axis_left_brake_set", 0.0)]);
        s.v.axis("spoilers_set", 0.0);
        s.sent();
        s.v.stop("spoilers_set");
        assert_eq!(s.sent(), [("spoilers_set", 50.0)], "its axis");
        assert!(!s.v.stop("typed-4"));
    }

    /// The general throttle alone: its own event only, as MSFS sends it. Held over two levers: let go, each engine goes back to
    /// its own, the ones with none to idle; an engine's own hold wins on that engine only.
    #[test]
    fn the_general_throttle_covers_each_engine() {
        let mut s = Sim::new();
        s.v.axis("throttle", 0.0);
        assert_eq!(s.sent(), [("throttle", 50.0)]);

        let mut s = Sim::new();
        s.v.axis("throttle1", -0.4);
        s.v.axis("throttle2", -0.6);
        assert_eq!(s.sent(), [("throttle1", 30.0), ("throttle2", 20.0)]);
        s.v.start("throttle", Some(100.0), None);
        assert_eq!(s.sent(), [("throttle", 100.0)]);
        // The levers move meanwhile: they wait.
        s.v.axis("throttle1", 0.2);
        assert_eq!(s.sent(), NONE);
        // Then 30 % on engine 1: only it.
        s.v.start("throttle1", Some(30.0), None);
        assert_eq!(s.sent(), [("throttle1", 30.0)]);
        s.v.stop("throttle1");
        assert_eq!(s.sent(), [("throttle", 100.0)], "together again: one event");
        s.v.stop("throttle");
        let back = [
            ("throttle1", 60.0),
            ("throttle2", 20.0),
            ("throttle3", 0.0),
            ("throttle4", 0.0),
        ];
        assert_eq!(s.sent(), back);
    }

    /// The general throttle gives way to two engines' levers and back (K16; the wire's order: the new values, then `free`): no
    /// engine leaves its lever, the ones with none left to idle. The lever then moves them without a "real move" first.
    #[test]
    fn the_throttles_hand_over_to_each_other() {
        let mut s = Sim::new();
        s.v.axis("throttle", 0.6);
        assert_eq!(s.sent(), [("throttle", 80.0)]);
        s.v.axis("throttle1", 0.6);
        s.v.axis("throttle2", 0.6);
        s.v.free("throttle");
        let two = [
            ("throttle1", 80.0),
            ("throttle2", 80.0),
            ("throttle3", 0.0),
            ("throttle4", 0.0),
        ];
        assert_eq!(s.sent(), two);
        s.v.axis("throttle1", 0.61);
        assert_eq!(s.sent(), [("throttle1", 80.5)], "followed at once");
        s.v.axis("throttle", 0.6);
        s.v.free("throttle1");
        s.v.free("throttle2");
        assert_eq!(s.sent(), [("throttle", 80.0)]);
        s.v.axis("throttle", 0.61);
        assert_eq!(s.sent(), [("throttle", 80.5)]);
        // A new flight: the one that drives now, alone.
        s.v.new_flight();
        assert_eq!(s.sent(), [("throttle", 80.5)]);
        assert_eq!(shown(s.v.rests()), [("throttle", 0.0)]);
    }

    /// `free` hands what the axis still moved to the other axis on it (the order the other way round too), also under a hold and a
    /// button's "Set to"; with none, to its rest.
    #[test]
    fn a_freed_axis_leaves_its_engines_to_the_other() {
        let mut s = Sim::new();
        s.v.axis("throttle1", 0.2);
        s.v.axis("throttle", 0.6);
        s.sent();
        s.v.free("throttle");
        let left = [
            ("throttle1", 60.0),
            ("throttle2", 0.0),
            ("throttle3", 0.0),
            ("throttle4", 0.0),
        ];
        assert_eq!(s.sent(), left);

        // Held as the general one hands over: engine 1 goes back to its own lever.
        let mut s = Sim::new();
        s.v.axis("throttle", 0.6);
        s.v.start("throttle1", Some(30.0), None);
        s.sent();
        s.v.axis("throttle1", 0.5);
        s.v.free("throttle");
        s.sent();
        s.v.stop("throttle1");
        assert_eq!(s.sent(), [("throttle1", 75.0)]);

        // A button's number stays until the lever left really moves.
        let mut s = Sim::new();
        s.v.axis("throttle1", 0.5);
        s.v.axis("throttle", 0.6);
        s.v.put("throttle1", 10.0);
        s.sent();
        s.v.free("throttle");
        s.v.axis("throttle1", 0.51);
        assert!(!s.sent().iter().any(|(k, _)| *k == "throttle1"));
        s.v.axis("throttle1", 0.6);
        assert_eq!(s.sent(), [("throttle1", 80.0)]);
    }

    /// One engine held while the general lever flies the others; a general "Set to" and two levers: each waits for a real move.
    #[test]
    fn a_covering_axis_and_its_engines() {
        let mut s = Sim::new();
        s.v.axis("throttle", 0.0);
        s.sent();
        s.v.start("throttle1", Some(0.0), None);
        assert_eq!(s.sent(), [("throttle1", 0.0)]);
        s.v.axis("throttle", 0.5);
        let others = [
            ("throttle2", 75.0),
            ("throttle3", 75.0),
            ("throttle4", 75.0),
        ];
        assert_eq!(s.sent(), others);
        s.v.stop("throttle1");
        assert_eq!(s.sent(), [("throttle", 75.0)], "one lever again");

        let mut s = Sim::new();
        s.v.axis("throttle1", 0.0);
        s.v.axis("throttle2", 0.0);
        s.sent();
        s.v.put("throttle", 80.0);
        assert_eq!(s.sent(), [("throttle", 80.0)]);
        s.v.axis("throttle1", 0.02);
        assert_eq!(s.sent(), NONE);
        s.v.axis("throttle1", 0.1);
        assert_eq!(s.sent(), [("throttle1", 55.0)]);
        assert_eq!(s.sent(), NONE, "engine 2 still where the button put it");
    }

    /// A step adds to the reading; two within a frame both count; its target counts two frames, then the reading again (past the
    /// 172's trim end, the way back is at once). No reading yet, paused, held: dropped.
    #[test]
    fn a_step_adds_to_what_the_sim_has() {
        let trim = "elevator_trim_set";
        let mut s = Sim::new();
        assert_eq!(s.v.step(trim, 0.2, false, false), Err(NoStep::NoReading));
        s.frame(trim, -46.0);
        assert_eq!(s.v.step(trim, -0.2, false, false), Ok(-46.2));
        assert_eq!(s.v.step(trim, -0.2, false, false), Ok(-46.400000000000006));
        assert_eq!(s.sent(), [(trim, -46.4)]);
        // The sim hasn't answered yet: from the target.
        s.frame(trim, -46.0);
        s.v.step(trim, -0.2, false, false).unwrap();
        assert_eq!(s.sent(), [(trim, -46.6)]);
        // Two frames on, it stopped at its own end: the way back starts there.
        s.frame(trim, -46.4);
        s.frame(trim, -46.4);
        s.v.step(trim, 0.2, false, false).unwrap();
        assert_eq!(s.sent(), [(trim, -46.2)]);
        assert_eq!(s.v.step(trim, 0.2, false, true), Err(NoStep::Quiet));
        assert_eq!(
            s.v.step("flaps_set", 10.0, false, false),
            Err(NoStep::NotOurs)
        );
        s.frame("spoilers_set", 0.0);
        s.v.start("spoilers_set", Some(50.0), None);
        assert_eq!(
            s.v.step("spoilers_set", 10.0, false, false),
            Err(NoStep::Held)
        );
    }

    #[test]
    fn a_heading_steps_round_only_when_asked() {
        let mut s = Sim::new();
        s.frame("heading_bug_set", 357.0);
        assert_eq!(s.v.step("heading_bug_set", 5.0, false, false), Ok(359.0));
        assert_eq!(s.v.step("heading_bug_set", 5.0, true, false), Ok(4.0));
    }

    /// The autopilot turns the trim while the wheel rests: the wheel's jitter no longer undoes it, a real move does. The wheel's own
    /// sends never count as another hand, nor what moves while the sim is paused or loading.
    #[test]
    fn another_hand_makes_the_axis_wait() {
        let trim = "elevator_trim_set";
        let mut s = Sim::new();
        s.v.axis(trim, 0.1);
        s.sent();
        s.frame(trim, 4.0);
        s.frame(trim, 10.0);
        s.v.axis(trim, 0.102);
        assert_eq!(s.sent(), [(trim, 10.2)], "its own move, still followed");
        s.after(600);
        s.frame(trim, 10.2);
        s.frame(trim, 10.25);
        s.v.axis(trim, 0.1);
        assert_eq!(s.sent(), [(trim, 10.0)], "a hair is no hand");
        s.after(600);
        s.frame(trim, 10.0);
        s.v.frame(&vec![0.5; stepped().count()], true, s.now);
        s.v.axis(trim, 0.102);
        assert_eq!(s.sent(), [(trim, 10.2)], "paused: no hand");
        s.after(600);
        s.frame(trim, 10.2);
        s.frame(trim, 11.0);
        s.v.axis(trim, 0.1);
        assert_eq!(s.sent(), NONE, "the autopilot's now");
        s.v.axis(trim, 0.15);
        assert_eq!(s.sent(), [(trim, 15.0)]);
        // And a hand's place is where a step starts.
        s.frame(trim, 15.0);
        assert!(s.v.step(trim, 1.0, false, false).is_ok());
    }

    /// A new flight: every axis and hold again, the axis even if it waited; a "Set to" not. Back from a menu: only what drives.
    #[test]
    fn a_new_flight_and_a_menu() {
        let mut s = Sim::new();
        s.v.axis("flaps_set", -1.0);
        s.v.start("brakes", None, None);
        s.sent();
        s.v.put("flaps_set", 50.0);
        s.v.put("mixture_set", 80.0);
        s.sent();
        let brakes = [(BRAKES[0], 100.0), (BRAKES[1], 100.0)];
        s.v.again();
        assert_eq!(s.sent(), brakes, "the flaps stay where the button put them");
        s.v.new_flight();
        assert_eq!(s.sent(), [brakes[0], brakes[1], ("flaps_set", 0.0)]);
        // No longer SideStick's (another profile): not told again.
        s.v.free("flaps_set");
        s.v.new_flight();
        assert_eq!(s.sent(), brakes);
    }

    /// One the sim refused is never sent this connect; a new connect tries it again.
    #[test]
    fn a_refused_value_is_never_sent() {
        let mut s = Sim::new();
        assert!(
            s.v.refused(place(VALUES, "rudder").unwrap())
                && !s.v.refused(place(VALUES, "rudder").unwrap())
        );
        s.v.axis("rudder", 0.5);
        assert_eq!(s.sent(), NONE);
        assert_eq!(s.v.wait_for(s.now), None);
        s.v.new_flight();
        assert_eq!(s.sent(), NONE);
        s.v.connected();
        assert_eq!(s.sent(), [("rudder", 50.0)]);
    }

    /// SideStick gone: what an axis drove and what's held to their rest, once; a "Set to" stays, and what a hold let go before.
    #[test]
    fn the_rests_at_the_end() {
        let mut s = Sim::new();
        s.v.axis("throttle", 0.6);
        s.v.axis("ailerons", 0.3);
        s.v.start("axis_left_brake_set", Some(60.0), None);
        s.v.start("spoilers_set", Some(50.0), None);
        s.v.put("mixture_set", 80.0);
        s.sent();
        s.v.stop("spoilers_set");
        s.sent();
        let rests = [
            ("throttle", 0.0),
            ("ailerons", 0.0),
            ("axis_left_brake_set", 0.0),
        ];
        assert_eq!(shown(s.v.rests()), rests);
        assert!(s.v.rests().is_empty(), "once");
        // Two levers of four engines: theirs only.
        let mut s = Sim::new();
        s.v.axis("throttle1", 0.6);
        s.v.axis("throttle2", 0.6);
        s.sent();
        assert_eq!(shown(s.v.rests()), [("throttle1", 0.0), ("throttle2", 0.0)]);
    }

    /// Only a value on its own is stepped, and none that covers others is read.
    #[test]
    fn what_steps_has_one_lane() {
        assert!(stepped().all(|(i, _)| VALUES[i].covers.is_empty()));
        assert!(stepped().count() == 13);
    }

    /// What goes out now, raw, by key.
    fn raw(s: &mut Sim) -> Vec<(&'static str, f64)> {
        s.after(10);
        let due = s.v.due(s.now);
        due.iter()
            .map(|d| (s.v.get(d.value).key, d.number))
            .collect()
    }

    /// The user's own: lanes made while it runs, their numbers raw and never held to the ends; an event's whole, a
    /// variable's as they are; an axis over the ends, which may change under it.
    #[test]
    fn the_users_own_values() {
        let mut s = Sim::new();
        assert!(!s.v.put("typed-1", 1.0) && !s.v.is_held_here("typed-1"));
        assert_eq!(s.v.name("typed-1", "COWLFLAP1_SET"), Some(VALUES.len()));
        assert_eq!(s.v.name("typed-1", "COWLFLAP1_SET"), None, "told again");
        assert_eq!(s.v.name("typed-2", "l:DIAL"), Some(VALUES.len() + 1));
        s.v.put("typed-1", 20000.0);
        s.v.put("typed-2", 0.25);
        assert_eq!(raw(&mut s), [("typed-1", 20000.0), ("typed-2", 0.25)]);
        assert_eq!(s.v.step("typed-1", 1.0, false, false), Err(NoStep::NotOurs));
        assert!(s.v.ends("typed-1", (0.0, 16383.0), 100.0));
        assert!(!s.v.ends("flaps_set", (0.0, 1.0), 0.0), "ours keep theirs");
        s.v.axis("typed-1", -1.0);
        assert_eq!(raw(&mut s), [("typed-1", 0.0)]);
        s.v.axis("typed-1", 0.0);
        assert_eq!(raw(&mut s), [("typed-1", 8192.0)], "whole");
        s.v.ends("typed-1", (0.0, 100.0), 10.0);
        assert_eq!(raw(&mut s), [("typed-1", 50.0)]);
        // SideStick gone: what its axis drove rests, the other stays set.
        assert_eq!(
            (s.v.rests().iter().map(|d| d.number)).collect::<Vec<_>>(),
            [10.0]
        );
        for i in 2..MAX_OWN {
            assert!(s.v.name(&format!("typed-{}", i + 1), "X").is_some());
        }
        assert_eq!(s.v.name("typed-999", "X"), None, "64 at most");
    }

    /// A hold of the user's own lets go where its start said, not where the value rests; its axis first; SideStick gone while it
    /// holds, the same.
    #[test]
    fn an_own_hold_lets_go_where_it_said() {
        let mut s = Sim::new();
        s.v.name("typed-1", "LIGHT_SET");
        let start = |s: &mut Sim, at, then| {
            assert!(s.v.start("typed-1", Some(at), Some(then)));
            raw(s)
        };
        assert_eq!(start(&mut s, 1.0, 5.0), [("typed-1", 1.0)]);
        s.v.stop("typed-1");
        assert_eq!(raw(&mut s), [("typed-1", 5.0)]);
        // Only where it lets go changed: the hold's.
        start(&mut s, 1.0, 5.0);
        start(&mut s, 1.0, 7.0);
        s.v.stop("typed-1");
        assert_eq!(raw(&mut s), [("typed-1", 7.0)]);
        start(&mut s, 1.0, 5.0);
        let gone = |s: &mut Sim| s.v.rests().iter().map(|d| d.number).collect::<Vec<_>>();
        assert_eq!(gone(&mut s), [5.0]);
        start(&mut s, 1.0, 5.0);
        s.v.stop("typed-1");
        assert_eq!(gone(&mut s), [5.0], "let go just before, not sent yet");
        s.v.ends("typed-1", (0.0, 10.0), 0.0);
        s.v.axis("typed-1", 0.0);
        raw(&mut s);
        start(&mut s, 1.0, 5.0);
        s.v.stop("typed-1");
        assert_eq!(raw(&mut s), [("typed-1", 5.0)], "its axis, halfway");
    }
}
