// SPDX-License-Identifier: GPL-3.0-only
// With an additional permission for SimConnect (GPL section 7): see SIMCONNECT-PERMISSION.txt.

//! SideStick's held commands (IDEAS.md "Held commands", format 8; one held by a value, "Brakes" too, is `values.rs`'s): `start <key>` and `stop <key>` on our stdin. What's
//! held is kept here, across the sim's connects (a sim started again gets it again), and a
//! "while held" one is repeated at the sim's rate, **never while the sim is quiet** (paused, a menu, loading: a
//! paused sim would play every repeat at the unpause, K12). Pure: the sends are `simconnect.rs`'s.

use std::time::{Duration, Instant};

use crate::list::How;

/// How often a "while held" command is sent again: the brakes' rate the send probe measured (one `BRAKES` every 100 ms
/// builds to 66 %); a trim step each.
pub const REPEAT: Duration = Duration::from_millis(100);

/// The commands held now: each key (a listed one, or `typed-4`) with how it holds and, for a "while held" one, when its
/// next repeat is due: **one clock per key** (with one for all, a second trim started 90 ms into
/// another would get its first send, then a repeat 10 ms later).
#[derive(Debug, Default)]
pub struct Held {
    keys: Vec<(String, How, Option<Instant>)>,
}

impl Held {
    /// `key` started. False: already held (SideStick tells them again at a connect: nothing new then).
    pub fn start(&mut self, key: &str, how: How, now: Instant) -> bool {
        if self.keys.iter().any(|(k, _, _)| k == key) {
            return false;
        }
        let next = (how == How::Repeat).then_some(now + REPEAT);
        self.keys.push((key.to_string(), how, next));
        true
    }

    /// `key` stopped.
    pub fn stop(&mut self, key: &str) {
        self.keys.retain(|(k, _, _)| k != key);
    }

    /// The "while held" ones due to be sent again at `now`, each once (a late wake sends one, never a burst), each on its
    /// own clock. While the sim is `quiet`: none, each clock starting again when it's back.
    pub fn due(&mut self, now: Instant, quiet: bool) -> Vec<String> {
        let mut due = Vec::new();
        for (key, _, next) in &mut self.keys {
            let Some(at) = next else {
                continue;
            };
            if quiet {
                *next = Some(now + REPEAT);
            } else if now >= *at {
                *next = Some(now + REPEAT);
                due.push(key.clone());
            }
        }
        due
    }

    /// How long until the next repeat (for the loop's wait).
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        (self.keys.iter())
            .filter_map(|(_, _, next)| *next)
            .min()
            .map(|n| n.saturating_duration_since(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repeat_every_100_ms_none_while_quiet_and_a_start_again_is_nothing() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut h = Held::default();
        assert!(h.start("elev_trim_up", How::Repeat, t0));
        assert!(
            !h.start("elev_trim_up", How::Repeat, at(10)),
            "told again: nothing new"
        );
        assert!(h.start("typed-4", How::Once, at(10)));
        assert!(h.due(at(50), false).is_empty());
        assert_eq!(h.due(at(100), false), ["elev_trim_up"]);
        // A late wake: one, never a burst.
        assert_eq!(h.due(at(450), false), ["elev_trim_up"]);
        assert!(h.due(at(500), false).is_empty());
        // Paused: nothing, then the clock starts again.
        assert!(h.due(at(600), true).is_empty());
        assert!(h.due(at(650), false).is_empty());
        assert_eq!(h.due(at(700), false), ["elev_trim_up"]);
        h.stop("elev_trim_up");
        assert_eq!(h.wait(at(700)), None, "no repeat left");
    }

    /// Two "while held" keys, each on its own clock: the second's first repeat 100 ms after its own start, never the
    /// first's next tick.
    #[test]
    fn each_key_repeats_on_its_own_clock() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut h = Held::default();
        h.start("elev_trim_up", How::Repeat, t0);
        h.start("aileron_trim_left", How::Repeat, at(90));
        assert_eq!(h.due(at(100), false), ["elev_trim_up"]);
        assert_eq!(h.wait(at(100)), Some(Duration::from_millis(90)));
        assert_eq!(h.due(at(190), false), ["aileron_trim_left"]);
        assert_eq!(h.due(at(200), false), ["elev_trim_up"]);
        h.stop("elev_trim_up");
        assert_eq!(h.due(at(290), false), ["aileron_trim_left"]);
    }
}
