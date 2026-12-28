# Checking the sim by hand

The add-on has tools of its own, to find out what the sim really does. Each prints what it does. `cargo run -- <options>` from this repo or `msfs-telemetry.exe <options>` from the
add-on's folder. SideStick Off or closed. A name like IDEAS.md leads to [SideStick's docs](https://github.com/sidestick-gremlin/sidestick/tree/main/docs).

**The log** of the last two runs that SideStick started: `%APPDATA%\SideStick\logs\msfs.log` and `msfs-before.log` (a crash: the second one, as SideStick starts the add-on again within
seconds). `sim:` is what the sim says, `asked:` what SideStick asks, `sent:` a number as the sim gets it, `wire:` what SideStick is told. `SimConnect exception 7 at the map of <key>: unknown`: a command this sim doesn't know. A tool run by
hand from elsewhere has no log.

**SimConnect by hand**: `msfs-telemetry.exe --needs <absolute path to SimConnect.dll>` loads the sim's own DLL first,
that one only when the sim's won't load (a relative path: refused, exit code 2); none there: exit code 3; one there
that won't load: exit code 4.

**Any name, read**: MSFS running, `cargo run -- --probe --try "L:XMLVAR_YokeHidden1" --try "GEAR HANDLE POSITON|percent over 100"` prints each
name's value as it changes or the sim's exception naming it ("the define of …"); the unit after a `|` (`number` when none).

**The measuring probe** (IDEAS.md value commands, "the review of the measuring probe"): MSFS running, a flight loaded
**on the ground, parked** (parking brake set), **engine off, battery and avionics on** (the autopilot's values need
them), SideStick Off. **hands off the axes** (your own stick or throttle would overwrite the pair being measured). It checks first and refuses
a plane in the air, an engine running or the parking brake released (`--force` goes on anyway).
`cargo run -- --measure "Cessna 172"` (the name is only for the report): 54
pairs, about 10 minutes (`--only <event>`, repeatable, for some of them), the levers, trims, lights and radios moving on their own and each put back. A throttle not back where it was ends on idle (the sim's F1). Each pair prints
what it sent, what it read, its verdict ("a line … clamps", "steps", "ignored") and "put back: yes"; a summary at the
end. Ctrl-C (or closing the window) puts the pair in progress back and stops. Then the same on the A320neo.

**The radio check** (the radios and the transponder): MSFS running, on the ground, battery and avionics on, SideStick Off, hands off
the radios: `cargo run -- --radios "Cessna 172"` (the name is only for the report). About 2 minutes: odd channels in both spacings,
frequencies past the ends, the sim's own knob commands, the second radios and the swaps, odd transponder codes. Each step says what it
sent and what every radio reads (`124.35 -> 124.005`, `(unmoved)`). Then a number stays on each screen: compare the cockpit with the last
lines, note what differs and press Enter: everything is put back (`yes` or `NOT BACK`). Ctrl-C puts it back too. Then the same on the
A320neo.

**Writing an aircraft's own name** (IDEAS.md value commands, the two sim tests): a flight loaded, on the ground, parked:
`cargo run -- --write L:INI_HEADING_DIAL_UP_COMMAND 1`: the name is read, set once, watched for 3 s (each
change printed), then put back unless it went back by itself ("taken, then back by itself": a knob's click). `--write`
repeats for several, a unit after a `|` in quotes; `--try <name>` reads another name before and after. An `L:` name the plane
does not have reads 0 with no error: watch the plane itself. In the air it refuses (`--force` goes on anyway).

**The throttles, gently** (IDEAS.md value commands: the add-on's against the ones MSFS sends for a bound axis): a jet on the ground, engines running, **parking brake set**, SideStick Off, hands off
the levers: `cargo run -- --gentle --try "L:INI_AUTOTHRUST_TLA:1" --try "L:INI_AUTOTHRUST_TLA:2"` (the A320neo's own lever angles): each throttle at 10, 30 then
0 % for 2 s, then cut; about 50 s (`--only <event>`, repeatable, for some of them). It refuses with the parking brake released and cuts everything if the plane moves or a lever reads past 40 %.

**Which reading is the lever?** `cargo run -- --watch-lever target/lever.tsv [--seconds 180] [--try "L:NAME"]`: a
flight loaded, it only listens (nothing sent) while you move **one** throttle lever; each change of the 258 engine
readings, the throttle commands going by and the `--try` names is a line of the file (milliseconds, name, value).

**The names probe** (IDEAS.md idea 12, for MSFS 2024 on another PC): `cargo build --release --bin
msfs-names-probe`, then send `target\release\msfs-names-probe.exe` alone. Double-clicked, the sim closed: it prints where
the sim keeps its command names and how many of our 1,838 events it names, then writes `msfs-names-probe-report.txt`
beside itself (on the Desktop when opened inside a zip; a second run writes `-2`), no path of the user's (only its
drive), no word of the sim's, to send back as is; Enter closes it. On
MSFS 2020: "1296 of 1402" commands and "393 of 436" values, 2024 "not on disk". Windows may warn before it runs
(an unsigned exe): "More info", "Run anyway".

**The catalogue, made again** (once per sim update, not at run time): `powershell -NoProfile -ExecutionPolicy Bypass -File
tools\catalogue.ps1` reads the SDK's 2020 pages and writes `catalogue.toml` (facts only: no
description); `-Cache <folder outside the repo>` keeps the pages between runs. A unit its table doesn't know stops it,
listing each one ("add them to the table"), nothing written; so do a page with no rows, fewer than 1,000 variables in all
(1,191 today) or none settable: the docs' markup changed. `cargo test catalogue` checks the
result reads strictly (a field it doesn't know, a `description`, refuses it: the license), has every variable the
add-on reads itself and that the form takes every name.

**The send probe**: a flight loaded, **on the ground, not paused**, the
engine off, `msfs-telemetry.exe --send-check` (from `target\debug`). It says what each test moves, waits 2 s, then
sends and reads back once a sim frame: the elevator over its range (`AXIS_ELEVATOR_SET`, `ELEVATOR_SET`: "straight (no
curve applied)" or "CURVED"), one `BRAKES` then one every 100 ms (does it fall back by itself?), the trim 21 steps up
and down, the elevator at 50, 200 and 1,000 sends a second (frames, values shown, the last value's lag), an unknown
event's exception. About 30 s; the elevator and the trim are put back, the last line compares before and after. Your
stick moving the elevator meanwhile spoils the curve: hands off.
