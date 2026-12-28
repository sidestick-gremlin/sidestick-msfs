// SPDX-License-Identifier: GPL-3.0-only
// With an additional permission for SimConnect (GPL section 7): see SIMCONNECT-PERMISSION.txt.

//! `--send-check`: the send probe (IDEAS.md "Output to the game: the planning pass", "Checked in MSFS"), run
//! by hand with a flight loaded, before output to the game is built on its answers. It sends to the sim and reads back
//! what it moved, once a sim frame, so the answers are numbers, not judged by eye:
//!
//! 1. **the curve**: an axis event over its whole range, step by step; a straight line read back means the sim's own
//!    sensitivity curve (a device binding's) isn't applied to it;
//! 2. **brakes**: one `BRAKES`, watched for 3 s (does it fall back by itself?), then sent every 100 ms;
//! 3. **trim**: one `ELEV_TRIM_UP`, then twenty at 50 ms, then as many `ELEV_TRIM_DN` (back where it was);
//! 4. **the rate**: the elevator moved at 50, 200 and 1,000 sends a second: the values the sim showed against those
//!    sent, a frame's length and the frames until the last value shows;
//! 5. **an unknown name**: which call the sim refuses, and its exception.
//! 6. **the axes** (output to the game, its axes): the throttle, the ailerons and the rudder, each sent its low end, a
//!    quarter, the middle, three quarters and its high end, read back: each event's range (the docs say 0 to 16383 for
//!    the throttle) and direction. Each put back after (the throttle to idle, the others centered).
//!
//! The elevator is put back as it was read before, the trim by as many steps down as up. This part is pure (the script
//! and the reading of the results, tested anywhere); `simconnect::send_check` plays it.

use std::time::Duration;

/// An axis event's range (the SDK's Event IDs: -16383 to 16384).
pub const AXIS_MIN: i32 = -16383;
pub const AXIS_MAX: i32 = 16383;

/// The events the probe sends, their client ID their place here (from [`EVENT_FIRST`]).
pub const EVENTS: &[&str] = &[
    "AXIS_ELEVATOR_SET",
    "ELEVATOR_SET",
    "BRAKES",
    "ELEV_TRIM_UP",
    "ELEV_TRIM_DN",
    "SIDESTICK_NO_SUCH_EVENT",
    // Output to the game, its axes: each axis event's range and direction (6).
    "AXIS_THROTTLE_SET",
    "AXIS_AILERONS_SET",
    "AXIS_RUDDER_SET",
];
pub const EVENT_FIRST: u32 = 200;

/// What it reads back, once a sim frame, in this order.
pub const READS: &[(&str, &str)] = &[
    ("ELEVATOR POSITION", "position"),
    ("BRAKE LEFT POSITION", "position"),
    ("ELEVATOR TRIM POSITION", "radians"),
    ("GENERAL ENG THROTTLE LEVER POSITION:1", "percent"),
    ("AILERON POSITION", "position"),
    ("RUDDER POSITION", "position"),
];

/// One send of the script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Send {
    /// From the test's start.
    pub at: Duration,
    pub event: &'static str,
    pub value: i32,
}

/// One test: what it says before it moves anything, its sends, and how long it watches after the last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Test {
    pub name: &'static str,
    pub moves: &'static str,
    pub sends: Vec<Send>,
    pub watch: Duration,
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// Evenly spread over the axis's range, `n` steps (both ends included).
pub fn steps(n: i32) -> Vec<i32> {
    (0..n)
        .map(|i| AXIS_MIN + ((AXIS_MAX - AXIS_MIN) as i64 * i as i64 / (n - 1) as i64) as i32)
        .collect()
}

/// A triangle over the whole range, `per_second` sends for one second (one way up, one down).
pub fn triangle(per_second: u64) -> Vec<i32> {
    let n = per_second as i64;
    let span = (AXIS_MAX - AXIS_MIN) as i64;
    (0..n)
        .map(|i| {
            let half = n / 2;
            let up = if i < half { i } else { n - i };
            AXIS_MIN + (span * up / half.max(1)) as i32
        })
        .collect()
}

/// The tests, in order.
pub fn script() -> Vec<Test> {
    let curve = |event: &'static str, name: &'static str| Test {
        name,
        moves: "the elevator, full down to full up in 9 steps",
        sends: (steps(9).into_iter().enumerate())
            .map(|(i, value)| Send {
                at: ms(600 * i as u64),
                event,
                value,
            })
            .collect(),
        watch: ms(600),
    };
    let mut tests = vec![
        curve("AXIS_ELEVATOR_SET", "curve AXIS_ELEVATOR_SET"),
        curve("ELEVATOR_SET", "curve ELEVATOR_SET"),
    ];
    let mut brakes = vec![Send {
        at: ms(0),
        event: "BRAKES",
        value: 0,
    }];
    brakes.extend((0..20).map(|i| Send {
        at: ms(3000 + 100 * i),
        event: "BRAKES",
        value: 0,
    }));
    tests.push(Test {
        name: "brakes",
        moves: "the brakes: one press, watched 3 s, then one every 100 ms for 2 s",
        sends: brakes,
        watch: ms(3000),
    });
    let mut trim = vec![Send {
        at: ms(0),
        event: "ELEV_TRIM_UP",
        value: 0,
    }];
    trim.extend((0..20).map(|i| Send {
        at: ms(1000 + 50 * i),
        event: "ELEV_TRIM_UP",
        value: 0,
    }));
    trim.extend((0..21).map(|i| Send {
        at: ms(3000 + 50 * i),
        event: "ELEV_TRIM_DN",
        value: 0,
    }));
    tests.push(Test {
        name: "trim",
        moves: "the elevator trim: 21 steps up, then 21 down (back where it was)",
        sends: trim,
        watch: ms(1000),
    });
    for per_second in [50, 200, 1000] {
        let gap = 1_000_000 / per_second;
        tests.push(Test {
            name: match per_second {
                50 => "rate 50/s",
                200 => "rate 200/s",
                _ => "rate 1000/s",
            },
            moves: "the elevator, full down to full up and back in 1 s",
            sends: (triangle(per_second).into_iter().enumerate())
                .map(|(i, value)| Send {
                    at: Duration::from_micros(gap * i as u64),
                    event: "AXIS_ELEVATOR_SET",
                    value,
                })
                .collect(),
            watch: ms(1000),
        });
    }
    // The axes (6): low end to high end in 5 steps, 600 ms each.
    for event in ["AXIS_THROTTLE_SET", "AXIS_AILERONS_SET", "AXIS_RUDDER_SET"] {
        tests.push(Test {
            name: event,
            moves: match event {
                "AXIS_THROTTLE_SET" => "the throttle: its low end to its high end in 5 steps (on the ground, brakes set)",
                "AXIS_AILERONS_SET" => "the ailerons: full one way to full the other in 5 steps",
                _ => "the rudder: full one way to full the other in 5 steps",
            },
            sends: (steps(5).into_iter().enumerate())
                .map(|(i, value)| Send {
                    at: ms(600 * i as u64),
                    event,
                    value,
                })
                .collect(),
            watch: ms(600),
        });
    }
    tests.push(Test {
        name: "unknown name",
        moves: "nothing (a name the sim doesn't have)",
        sends: vec![Send {
            at: ms(0),
            event: "SIDESTICK_NO_SUCH_EVENT",
            value: 0,
        }],
        watch: ms(1000),
    });
    tests
}

/// `--axes-only`: the elevator, the ailerons and the rudder, slowly, for the eyes: each at its event's low end for 4 s,
/// then the middle, then the high end (which way does each move first?).
pub fn slow_axes() -> Vec<Test> {
    ["AXIS_ELEVATOR_SET", "AXIS_AILERONS_SET", "AXIS_RUDDER_SET"]
        .into_iter()
        .map(|event| Test {
            name: event,
            moves: "slowly: its low end (-16383) 4 s, the middle 4 s, its high end (16383) 4 s",
            sends: [AXIS_MIN, 0, AXIS_MAX]
                .into_iter()
                .enumerate()
                .map(|(i, value)| Send {
                    at: ms(4000 * i as u64),
                    event,
                    value,
                })
                .collect(),
            watch: ms(4000),
        })
        .collect()
}

/// A straight line through `(sent, read)`: its slope, where it crosses 0 and the worst point's distance from it, as a
/// share of the reads' span (0: a straight line, the sim's curve not applied).
pub fn line(points: &[(f64, f64)]) -> Option<(f64, f64, f64)> {
    let n = points.len() as f64;
    if points.len() < 2 {
        return None;
    }
    let (sx, sy) = points
        .iter()
        .fold((0.0, 0.0), |(a, b), (x, y)| (a + x, b + y));
    let (mx, my) = (sx / n, sy / n);
    let sxx: f64 = points.iter().map(|(x, _)| (x - mx) * (x - mx)).sum();
    let sxy: f64 = points.iter().map(|(x, y)| (x - mx) * (y - my)).sum();
    if sxx == 0.0 {
        return None;
    }
    let slope = sxy / sxx;
    let cross = my - slope * mx;
    let (lo, hi) = points.iter().fold((f64::MAX, f64::MIN), |(l, h), (_, y)| {
        (l.min(*y), h.max(*y))
    });
    let span = (hi - lo).max(f64::EPSILON);
    let worst = points
        .iter()
        .map(|(x, y)| (y - (slope * x + cross)).abs())
        .fold(0.0, f64::max);
    Some((slope, cross, worst / span))
}

/// Each step's value as the sim showed it: the last reading before the next step (it had the step's time to settle).
pub fn settled(sends: &[Send], reads: &[(Duration, f64)]) -> Vec<(f64, f64)> {
    sends
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let end = sends.get(i + 1).map_or(Duration::MAX, |n| n.at);
            let read = reads.iter().rfind(|(t, _)| *t > s.at && *t < end)?;
            Some((s.value as f64, read.1))
        })
        .collect()
}

/// What the rate test saw.
#[derive(Debug, Clone, PartialEq)]
pub struct Rate {
    pub sent: usize,
    /// Readings (sim frames) while sending.
    pub frames: usize,
    /// A frame's length, from the readings' arrival.
    pub frame_ms: f64,
    /// Different values the sim showed while sending.
    pub distinct: usize,
    /// Frames after the last send until the sim shows its value (None: never, within the watch).
    pub lag_frames: Option<usize>,
}

/// `last`: the last value sent as the sim reads it (from the curve's line).
pub fn rate(sends: &[Send], reads: &[(Duration, f64)], last: f64) -> Rate {
    let end = sends.last().map_or(Duration::ZERO, |s| s.at);
    let during: Vec<&(Duration, f64)> = reads.iter().filter(|(t, _)| *t <= end).collect();
    let mut distinct: Vec<f64> = Vec::new();
    for (_, v) in &during {
        if !distinct.iter().any(|d| (d - v).abs() < 1e-6) {
            distinct.push(*v);
        }
    }
    let frame_ms = match (during.first(), during.last()) {
        (Some(a), Some(b)) if during.len() > 1 => {
            (b.0 - a.0).as_secs_f64() * 1000.0 / (during.len() - 1) as f64
        }
        _ => 0.0,
    };
    let tolerance = 0.01 * (1.0 + last.abs());
    let lag_frames = reads
        .iter()
        .filter(|(t, _)| *t > end)
        .position(|(_, v)| (v - last).abs() <= tolerance)
        .map(|p| p + 1);
    Rate {
        sent: sends.len(),
        frames: during.len(),
        frame_ms,
        distinct: distinct.len(),
        lag_frames,
    }
}

/// A one-shot's effect over time: its highest reading and how long it took to fall back under a tenth of it (None:
/// it stayed).
pub fn decay(reads: &[(Duration, f64)], from: Duration, to: Duration) -> (f64, Option<Duration>) {
    let window: Vec<&(Duration, f64)> = reads
        .iter()
        .filter(|(t, _)| *t >= from && *t < to)
        .collect();
    let base = window.first().map_or(0.0, |r| r.1);
    let (peak_at, peak) = window.iter().fold(
        (from, base),
        |(at, p), (t, v)| if *v > p { (*t, *v) } else { (at, p) },
    );
    let rise = peak - base;
    let back = (rise > 0.0)
        .then(|| {
            window
                .iter()
                .find(|(t, v)| *t > peak_at && *v - base < rise / 10.0)
                .map(|(t, _)| *t - from)
        })
        .flatten();
    (peak, back)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_steps_cover_the_range() {
        assert_eq!(steps(3), [AXIS_MIN, 0, AXIS_MAX]);
        assert_eq!(steps(9).len(), 9);
        let t = triangle(200);
        assert_eq!(t.len(), 200);
        assert_eq!((t[0], t[100], t[199]), (AXIS_MIN, AXIS_MAX, AXIS_MIN + 327));
    }

    /// Every test's sends in time order, the trim back where it was, every event known.
    #[test]
    fn the_script_is_sound() {
        for t in script() {
            assert!(t.sends.windows(2).all(|w| w[0].at <= w[1].at), "{}", t.name);
            assert!(
                t.sends.iter().all(|s| EVENTS.contains(&s.event)),
                "{}",
                t.name
            );
        }
        let trim = script().into_iter().find(|t| t.name == "trim").unwrap();
        let count = |e| trim.sends.iter().filter(|s| s.event == e).count();
        assert_eq!(count("ELEV_TRIM_UP"), count("ELEV_TRIM_DN"));
        let fast = script()
            .into_iter()
            .find(|t| t.name == "rate 1000/s")
            .unwrap();
        assert_eq!(fast.sends.len(), 1000);
        assert!(fast.sends.last().unwrap().at < Duration::from_secs(1));
    }

    #[test]
    fn a_straight_line_and_a_curve() {
        let straight: Vec<(f64, f64)> = steps(9)
            .iter()
            .map(|&x| (x as f64, x as f64 / 16383.0))
            .collect();
        let (slope, cross, worst) = line(&straight).unwrap();
        assert!((slope - 1.0 / 16383.0).abs() < 1e-9 && cross.abs() < 1e-6 && worst < 1e-6);
        let curved: Vec<(f64, f64)> = steps(9)
            .iter()
            .map(|&x| {
                let v = x as f64 / 16383.0;
                (x as f64, v * v * v)
            })
            .collect();
        assert!(line(&curved).unwrap().2 > 0.05);
    }

    #[test]
    fn each_step_settles_on_its_last_reading() {
        let sends = [
            Send {
                at: ms(0),
                event: "ELEVATOR_SET",
                value: -100,
            },
            Send {
                at: ms(600),
                event: "ELEVATOR_SET",
                value: 100,
            },
        ];
        let reads = [
            (ms(10), -0.5),
            (ms(500), -1.0),
            (ms(610), 0.5),
            (ms(900), 1.0),
        ];
        assert_eq!(settled(&sends, &reads), [(-100.0, -1.0), (100.0, 1.0)]);
    }

    #[test]
    fn the_rate_counts_frames_and_the_lag() {
        let sends: Vec<Send> = (0..10)
            .map(|i| Send {
                at: ms(10 * i),
                event: "AXIS_ELEVATOR_SET",
                value: i as i32,
            })
            .collect();
        // A frame each 30 ms: four frames while sending, the last value two frames after.
        let reads = [
            (ms(0), 0.0),
            (ms(30), 3.0),
            (ms(60), 6.0),
            (ms(90), 9.0),
            (ms(120), 8.0),
            (ms(150), 9.0),
        ];
        let r = rate(&sends, &reads, 9.0);
        assert_eq!((r.sent, r.frames, r.distinct), (10, 4, 4));
        assert!((r.frame_ms - 30.0).abs() < 1e-9);
        assert_eq!(r.lag_frames, Some(2));
    }

    #[test]
    fn a_press_that_falls_back_and_one_that_stays() {
        let falls = [
            (ms(0), 0.0),
            (ms(100), 1.0),
            (ms(500), 0.5),
            (ms(900), 0.05),
        ];
        assert_eq!(decay(&falls, ms(0), ms(3000)), (1.0, Some(ms(900))));
        let stays = [(ms(0), 0.0), (ms(100), 1.0), (ms(900), 1.0)];
        assert_eq!(decay(&stays, ms(0), ms(3000)), (1.0, None));
    }
}
