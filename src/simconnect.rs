// SPDX-License-Identifier: GPL-3.0-only
// With an additional permission for SimConnect (GPL section 7): see SIMCONNECT-PERMISSION.txt.

//! The SimConnect binding (IDEAS.md "The MSFS add-on, its first step", point 4 and "The internals"): the running
//! sim found by its process (never a disk walk), `SimConnect.dll` loaded beside its exe by full path (its own
//! dependencies resolved from that folder), nine functions by `GetProcAddress`, and its messages read by
//! `GetNextDispatch`, never `CallDispatch`: no callback, so nothing of ours unwinds through Microsoft's code. Every
//! message is read as bytes at the SDK's documented offsets (docs.flightsimulator.com, SimConnect API reference), then
//! handed to the pure translation as an [`In`].

use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString, c_char, c_void};
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::list::{ValueOut, Way};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, GetExitCodeProcess, OpenProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW, SetEvent, WaitForSingleObject,
};

use crate::list::VARS;
use crate::log::Log;
use crate::translate::{In, Translator};

/// The sims' exe names: MSFS 2020's (checked on a real PC, Steam), then 2024's (from the sim's developer forum, not checked on a PC yet).
const SIM_EXES: &[&str] = &["FlightSimulator.exe", "FlightSimulator2024.exe"];
/// How often the sim's process is looked for, and checked still there.
const SEARCH_EVERY: Duration = Duration::from_secs(3);

/// What `main` asks of it.
#[derive(Debug, Default)]
pub struct Options {
    /// `--probe`: the units check (point 6), printed, no wire.
    pub probe: bool,
    /// `--needs <path>`: the `SimConnect.dll` the user pointed at ("Find it…").
    pub needs: Option<PathBuf>,
    /// `--record <file>`: everything the sim says, in the recorder's lines, replayed by hand on the test PC.
    pub record: Option<PathBuf>,
    /// `--try <name>[|<unit>]` (with `--probe`, repeatable): a name of the user's ("Type a name"), each its own definition,
    /// its value or the sim's exception printed (does a wrong `L:` name raise one?).
    pub tries: Vec<(String, String)>,
}

// The SDK's numbers (docs.flightsimulator.com: SIMCONNECT_RECV_ID, SIMCONNECT_DATATYPE, SIMCONNECT_PERIOD, enum order).
const RECV_EXCEPTION: u32 = 1;
const RECV_OPEN: u32 = 2;
const RECV_QUIT: u32 = 3;
const RECV_EVENT: u32 = 4;
const RECV_EVENT_FILENAME: u32 = 6;
const RECV_SIMOBJECT_DATA: u32 = 8;
const DATATYPE_FLOAT64: u32 = 4;
const DATATYPE_STRING256: u32 = 9;
const PERIOD_NEVER: u32 = 0;
const PERIOD_SIM_FRAME: u32 = 3;
const PERIOD_SECOND: u32 = 4;
const FLAG_CHANGED: u32 = 1;
const OBJECT_ID_USER: u32 = 0;
const UNUSED: u32 = u32::MAX;

/// The system events subscribed to, their ID their place here.
const EVENTS: &[&str] = &[
    "Sim",
    "SimStart",
    "SimStop",
    "Pause",
    "FlightLoaded",
    "AircraftLoaded",
    "Crashed",
    "CrashReset",
    "PositionChanged",
    "View",
];

/// The probe's variables: airspeed and altitude, each in two units (IDEAS.md point 6).
const PROBE: &[(&str, &str, &str)] = &[
    ("AIRSPEED INDICATED", "knots", "kt"),
    ("AIRSPEED INDICATED", "kilometers per hour", "km/h"),
    ("INDICATED ALTITUDE", "feet", "ft"),
    ("INDICATED ALTITUDE", "meters", "m"),
    (
        "GENERAL ENG THROTTLE LEVER POSITION:1",
        "percent",
        "% throttle",
    ),
    // What the engine states read (the SDK's numbers, checked on known aircraft).
    ("ENGINE TYPE", "enum", "engine type"),
    ("NUMBER OF ENGINES", "number", "engines"),
    // Is it electric? (the Volocity reads piston like the C172): no fuel, maybe.
    ("FUEL TOTAL CAPACITY", "gallons", "gal fuel"),
];

/// The texts' definitions and requests start here, one each ([`crate::list::Kind::Text`]); the numbers' are 0.
const TEXT_FIRST: u32 = 1;

type Open =
    unsafe extern "system" fn(*mut HANDLE, *const c_char, *mut c_void, u32, HANDLE, u32) -> i32;
type Close = unsafe extern "system" fn(HANDLE) -> i32;
type AddToDataDefinition =
    unsafe extern "system" fn(HANDLE, u32, *const c_char, *const c_char, u32, f32, u32) -> i32;
type RequestData = unsafe extern "system" fn(HANDLE, u32, u32, u32, u32, u32, u32, u32, u32) -> i32;
type Subscribe = unsafe extern "system" fn(HANDLE, u32, *const c_char) -> i32;
type MapEvent = unsafe extern "system" fn(HANDLE, u32, *const c_char) -> i32;
type AddToGroup = unsafe extern "system" fn(HANDLE, u32, u32, i32) -> i32;
type GroupPriority = unsafe extern "system" fn(HANDLE, u32, u32) -> i32;

/// The probe's throttle watch (for a throttle that goes back to idle by itself): every command that
/// moves it, by name, so the sim tells which control does it. Seen only, never held back (not maskable). IDs from
/// [`THROTTLE_FIRST`], apart from the system events'.
const THROTTLE: &[&str] = &[
    "AXIS_THROTTLE_SET",
    "AXIS_THROTTLE1_SET",
    "THROTTLE_SET",
    "THROTTLE1_SET",
    "THROTTLE_AXIS_SET_EX1",
    "THROTTLE1_AXIS_SET_EX1",
    "THROTTLE_CUT",
    "THROTTLE1_CUT",
    "THROTTLE_DECR",
    "THROTTLE1_DECR",
    "THROTTLE_DECR_SMALL",
    "THROTTLE_INCR",
    "THROTTLE1_INCR",
    "THROTTLE_INCR_SMALL",
    "THROTTLE_FULL",
    "INCREASE_THROTTLE",
    "DECREASE_THROTTLE",
];
const THROTTLE_FIRST: u32 = 100;
const GROUP: u32 = 0;
const GROUP_PRIORITY_HIGHEST: u32 = 1;
/// What `GetProcAddress` gives, found.
type Proc = unsafe extern "system" fn() -> isize;
type NextDispatch = unsafe extern "system" fn(HANDLE, *mut *mut u8, *mut u32) -> i32;
type LastSentPacketId = unsafe extern "system" fn(HANDLE, *mut u32) -> i32;
/// `SimConnect_TransmitClientEvent` (object, event, data, group, flags): only the send probe calls it (`--send-check`).
type Transmit = unsafe extern "system" fn(HANDLE, u32, u32, u32, u32, u32) -> i32;
/// `SimConnect_SetDataOnSimObject` (definition, object, flags, array count, unit size, data): only the measuring probe calls it
/// (`--measure`), to set a reading directly.
type SetData = unsafe extern "system" fn(HANDLE, u32, u32, u32, u32, u32, *mut c_void) -> i32;

/// SimConnect's functions, from the DLL loaded (kept loaded for the run).
struct Library {
    path: PathBuf,
    open: Open,
    close: Close,
    define: AddToDataDefinition,
    request: RequestData,
    subscribe: Subscribe,
    map: MapEvent,
    group: AddToGroup,
    priority: GroupPriority,
    next: NextDispatch,
    last_sent: LastSentPacketId,
    /// Optional: a DLL without it still reads; SideStick's commands then go nowhere (said in the log).
    transmit: Option<Transmit>,
    /// Optional, the measuring probe's only.
    set_data: Option<SetData>,
}

impl Library {
    fn load(path: &Path) -> Result<Self, String> {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: a NUL-terminated wide path; the altered search path resolves its dependencies (VCRUNTIME140_1.dll)
        // from its own folder first.
        let module =
            unsafe { LoadLibraryExW(wide.as_ptr(), null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
        if module.is_null() {
            return Err(format!(
                "can't load {}: {}",
                path.display(),
                std::io::Error::last_os_error()
            ));
        }
        let get = |name: &CStr| {
            // SAFETY: a loaded module and a NUL-terminated name.
            unsafe { GetProcAddress(module, name.as_ptr().cast()) }
                .ok_or_else(|| format!("{} has no {}", path.display(), name.to_string_lossy()))
        };
        // SAFETY: each pointer cast to the signature the SDK documents for that function.
        unsafe {
            Ok(Self {
                path: path.to_path_buf(),
                open: std::mem::transmute::<Proc, Open>(get(c"SimConnect_Open")?),
                close: std::mem::transmute::<Proc, Close>(get(c"SimConnect_Close")?),
                define: std::mem::transmute::<Proc, AddToDataDefinition>(get(
                    c"SimConnect_AddToDataDefinition",
                )?),
                request: std::mem::transmute::<Proc, RequestData>(get(
                    c"SimConnect_RequestDataOnSimObject",
                )?),
                subscribe: std::mem::transmute::<Proc, Subscribe>(get(
                    c"SimConnect_SubscribeToSystemEvent",
                )?),
                next: std::mem::transmute::<Proc, NextDispatch>(get(
                    c"SimConnect_GetNextDispatch",
                )?),
                map: std::mem::transmute::<Proc, MapEvent>(get(
                    c"SimConnect_MapClientEventToSimEvent",
                )?),
                group: std::mem::transmute::<Proc, AddToGroup>(get(
                    c"SimConnect_AddClientEventToNotificationGroup",
                )?),
                priority: std::mem::transmute::<Proc, GroupPriority>(get(
                    c"SimConnect_SetNotificationGroupPriority",
                )?),
                last_sent: std::mem::transmute::<Proc, LastSentPacketId>(get(
                    c"SimConnect_GetLastSentPacketID",
                )?),
                transmit: get(c"SimConnect_TransmitClientEvent")
                    .ok()
                    .map(|p| std::mem::transmute::<Proc, Transmit>(p)),
                set_data: get(c"SimConnect_SetDataOnSimObject")
                    .ok()
                    .map(|p| std::mem::transmute::<Proc, SetData>(p)),
            })
        }
    }
}

/// The running sim: its process and its exe (None: its path not readable, the user's pick the only way then).
#[derive(Debug)]
struct Sim {
    pid: u32,
    exe: Option<PathBuf>,
}

/// The running sim, from the process list (a snapshot, never the disk).
fn find_sim() -> Option<Sim> {
    // SAFETY: a process snapshot, walked then closed.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap as isize == -1 {
            return None;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = None;
        let mut ok = Process32FirstW(snap, &mut entry) != 0;
        while ok {
            let len = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
            if SIM_EXES.iter().any(|e| e.eq_ignore_ascii_case(&name)) {
                found = Some(Sim {
                    pid: entry.th32ProcessID,
                    exe: image_of(entry.th32ProcessID),
                });
                break;
            }
            ok = Process32NextW(snap, &mut entry) != 0;
        }
        CloseHandle(snap);
        found
    }
}

/// A process's exe path.
fn image_of(pid: u32) -> Option<PathBuf> {
    // SAFETY: a handle opened for querying only, closed after.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok =
            QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len)
                != 0;
        CloseHandle(process);
        ok.then(|| PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
    }
}

/// Whether a process still runs.
fn alive(pid: u32) -> bool {
    // SAFETY: as `image_of`.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return false;
        }
        let mut code = 0u32;
        let ok = GetExitCodeProcess(process, &mut code) != 0;
        CloseHandle(process);
        // STILL_ACTIVE
        ok && code == 259
    }
}

/// Where the add-on's lines go, the log and the recording too.
struct Out {
    log: Log,
    record: Option<std::fs::File>,
    start: Instant,
    translator: Translator,
    probe: bool,
    /// The last time a reading was logged, the numbers' data and a name of the user's apart (else one hides the other):
    /// each at most once a second (the sim says them every frame).
    data_logged: [Option<Instant>; 2],
    /// The probe's last texts printed, by key.
    texts: std::collections::BTreeMap<String, String>,
    /// The probe's `--try` names: each with its unit, the packets that defined and requested it (an exception names
    /// its packet), and its last value printed.
    tries: Vec<Tried>,
    /// The names of the user's SideStick asks for ("Type a name"), and its asks still to apply (from our stdin).
    watches: crate::watch::Watches,
    asks: Option<std::sync::mpsc::Receiver<crate::watch::Ask>>,
    /// This connect's commands (output to the game): the packet of each one's map, so an exception there says which the
    /// sim doesn't know (`unknown <key>`), and the ones it refused (never sent).
    command_maps: Vec<(u32, usize)>,
    commands_unknown: Vec<usize>,
    /// SideStick's values, its axes among them ([`crate::values`]): kept across the sim's connects; this connect's map (or
    /// definition) of each (an exception there: the sim doesn't know it, SideStick is told).
    values: crate::values::Values,
    value_maps: Vec<(u32, usize)>,
    /// A flight loaded since the sim was last live: it starts from its own values ([`crate::values::Values::new_flight`]).
    loaded: bool,
    /// SideStick's held commands (format 8): kept across the sim's connects, a "while held" one repeated ([`crate::held`]).
    held: crate::held::Held,
}

/// One `--try` name.
struct Tried {
    name: String,
    unit: String,
    packets: Vec<(u32, &'static str)>,
    last: Option<f64>,
}

/// The `--try` names' definitions and requests start here, one each (apart from the texts').
const TRY_FIRST: u32 = 1000;

impl Out {
    fn now(&self) -> Duration {
        self.start.elapsed()
    }

    /// What the sim said: recorded, logged, translated and written.
    fn take(&mut self, input: In) {
        let now = self.now();
        if let Some(r) = &mut self.record {
            let _ = writeln!(r, "{} {input}", now.as_millis());
        }
        // The readings (the numbers', a name of the user's) every frame: logged once a second at most.
        let reading = match input {
            In::Data(_) => Some(0),
            In::Typed { .. } => Some(1),
            _ => None,
        };
        let log_it = reading.is_none_or(|r| {
            self.data_logged[r].is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
        });
        if log_it {
            if let Some(r) = reading {
                self.data_logged[r] = Some(Instant::now());
            }
            self.log.line(&format!("sim: {input}"));
        }
        if self.probe {
            return;
        }
        let lines = self.translator.input(&input, now);
        self.write(lines);
    }

    fn tick(&mut self) {
        if !self.probe {
            let lines = self.translator.tick(self.now());
            self.write(lines);
        }
    }

    fn write(&mut self, lines: Vec<String>) {
        if lines.is_empty() {
            return;
        }
        let mut out = std::io::stdout().lock();
        for l in &lines {
            // A name of the user's goes out on any change: its reading is logged (`sim: typed …`, once a second), not each line.
            if l != "beat" && !l.starts_with("set typed-") {
                self.log.line(&format!("wire: {l}"));
            }
            if writeln!(out, "{l}").is_err() {
                // SideStick closed our stdout: it stopped.
                std::process::exit(0);
            }
        }
        if out.flush().is_err() {
            std::process::exit(0);
        }
    }

    fn say(&mut self, text: &str) {
        self.log.line(text);
        if self.probe {
            println!("{text}");
        } else {
            eprintln!("{text}");
        }
    }
}

/// How long the loop gets to rest our axes once our stdin closed, before we end anyway: well within SideStick's grace.
const END_AT_MOST: Duration = Duration::from_millis(200);

/// The connected session's event (0: none), for the stdin thread to wake its loop.
static WAKE: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// Runs until SideStick closes our stdin (the probe: until Ctrl+C).
pub fn run(options: Options) -> ! {
    let (asks_in, asks_out) = std::sync::mpsc::channel();
    if !options.probe {
        // Our stdin closing (SideStick stopped or died) ends us, as it must end any add-on.
        std::thread::spawn(move || {
            use std::io::BufRead;
            for line in std::io::stdin().lock().lines() {
                let Ok(line) = line else { break };
                if let Some(ask) = crate::watch::ask(&line) {
                    // The main loop gone: we're ending anyway.
                    let _ = asks_in.send(ask);
                    // Its loop woken, connected: a command waits for no message of the sim's.
                    let event = WAKE.load(std::sync::atomic::Ordering::Acquire);
                    if event != 0 {
                        // SAFETY: the session's event, live while it's stored here (cleared before it's closed).
                        unsafe { SetEvent(event as HANDLE) };
                    }
                }
            }
            // Our axes to their rest first (K11): connected, the loop does it at once and ends us; not connected, nothing to
            // rest, we end now. Well within SideStick's grace (500 ms): its Off never has to kill us.
            let event = WAKE.load(std::sync::atomic::Ordering::Acquire);
            if event == 0 {
                std::process::exit(0);
            }
            let _ = asks_in.send(crate::watch::Ask::End);
            // SAFETY: as above.
            unsafe { SetEvent(event as HANDLE) };
            // The loop stuck in a call (a hung sim): ended anyway.
            std::thread::sleep(END_AT_MOST);
            std::process::exit(0);
        });
    }
    let record = (options.record.as_ref()).and_then(|p| match std::fs::File::create(p) {
        Ok(f) => Some(f),
        Err(e) => {
            // On stderr, never stdout (the wire): `--record` is run by hand, from a console.
            eprintln!("--record {}: {e}", p.display());
            None
        }
    });
    let mut out = Out {
        log: Log::open(),
        record,
        start: Instant::now(),
        translator: Translator::default(),
        probe: options.probe,
        data_logged: [None; 2],
        texts: Default::default(),
        tries: (options.tries.iter())
            .map(|(name, unit)| Tried {
                name: name.clone(),
                unit: unit.clone(),
                packets: Vec::new(),
                last: None,
            })
            .collect(),
        watches: Default::default(),
        asks: (!options.probe).then_some(asks_out),
        command_maps: Vec::new(),
        commands_unknown: Vec::new(),
        values: Default::default(),
        value_maps: Vec::new(),
        loaded: false,
        held: crate::held::Held::default(),
    };
    let mut library: Option<Library> = None;
    let mut waiting_said = false;
    loop {
        let Some(sim) = find_sim() else {
            // Kept while the sim is away: asked for at its next connect.
            asks(None, &mut out);
            if !waiting_said {
                out.say("waiting for the sim");
                waiting_said = true;
            }
            std::thread::sleep(SEARCH_EVERY);
            continue;
        };
        waiting_said = false;
        let dlls = crate::dlls(sim.exe.as_deref(), options.needs.as_deref());
        let loaded = library.as_ref().map(|l| l.path.as_path());
        if crate::load(loaded, &dlls) != crate::Load::Keep {
            // `Library` has no `Drop`: the module of another sim (2020, then 2024 in one run) stays loaded, idle. Harmless
            // (nothing calls it again); freeing it would need every handle from it closed first.
            library = None;
            let mut why = Vec::new();
            for dll in &dlls {
                match Library::load(dll) {
                    Ok(l) => {
                        let exe = sim.exe.as_ref().map(|e| e.display().to_string());
                        out.say(&format!(
                            "sim: {} (pid {}), SimConnect: {}",
                            exe.as_deref().unwrap_or("its path unreadable"),
                            sim.pid,
                            dll.display()
                        ));
                        library = Some(l);
                        break;
                    }
                    // its error names the path already
                    Err(e) => why.push(e),
                }
            }
            if library.is_none() {
                if why.is_empty() {
                    why.push("the sim's folder unreadable, no --needs".into());
                }
                out.say(&format!("SimConnect not loaded: {}", why.join("; ")));
                std::process::exit(crate::none_loaded(&dlls, Path::is_file));
            }
        }
        if let Some(lib) = &library {
            session(lib, &sim, &mut out);
        }
        std::thread::sleep(SEARCH_EVERY);
    }
}

/// One connect, until the sim quits or its process is gone. A connect refused (the sim still booting) returns at once:
/// tried again after [`SEARCH_EVERY`], silent meanwhile.
fn session(lib: &Library, sim: &Sim, out: &mut Out) {
    // SAFETY: an auto-reset event SimConnect signals when a message waits.
    let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
    let mut handle: HANDLE = null_mut();
    // SAFETY: the SDK's signature; no window, no user message, our event.
    let hr = unsafe { (lib.open)(&mut handle, c"SideStick".as_ptr(), null_mut(), 0, event, 0) };
    if hr < 0 || handle.is_null() {
        out.log
            .line(&format!("open refused ({hr:#x}): the sim still starting?"));
        // SAFETY: our own event.
        unsafe { CloseHandle(event) };
        return;
    }
    // SideStick's asks wake the loop too: a `send` goes out at once, the sim quiet or not (paused, a menu).
    WAKE.store(event as isize, std::sync::atomic::Ordering::Release);
    if let Err(e) = subscribe(lib, handle, out.probe) {
        out.say(&e);
    }
    if let Err(e) = try_names(lib, handle, &mut out.tries) {
        out.say(&e);
    }
    out.watches.connected();
    if !out.probe {
        map_commands(lib, handle, out);
        map_values(lib, handle, out);
    }
    for i in 0..out.watches.list.len() {
        define(lib, handle, &mut out.watches.list[i]);
    }
    let mut checked = Instant::now();
    let mut quit = false;
    while !quit {
        loop {
            let mut data: *mut u8 = null_mut();
            let mut size = 0u32;
            // SAFETY: the SDK's signature; the pointer stays valid until the next call.
            let hr = unsafe { (lib.next)(handle, &mut data, &mut size) };
            if hr < 0 || data.is_null() || size < 12 {
                break;
            }
            // SAFETY: SimConnect's buffer of `size` bytes, read before the next call.
            let bytes = unsafe { std::slice::from_raw_parts(data, size as usize) };
            match message(bytes, out) {
                Some(In::Quit) => {
                    out.take(In::Quit);
                    quit = true;
                    break;
                }
                Some(input) => {
                    // An aircraft loaded (or a flight started): a name refused at the menu may be this one's (its maker's `L:`
                    // names exist once it's loaded): asked again under a fresh ID.
                    let again = matches!(&input, In::Event { name, .. } if name == "AircraftLoaded" || name == "SimStart");
                    if matches!(&input, In::Event { name, .. } if name == "AircraftLoaded" || name == "FlightLoaded")
                    {
                        out.loaded = true;
                    }
                    out.take(input);
                    if again {
                        for i in out.watches.ask_again() {
                            define(lib, handle, &mut out.watches.list[i]);
                        }
                        // A new aircraft or flight starts from its own values: our axes and holds again (the stick may be still). Back
                        // from a menu, the flight goes on: an axis a button moved past still waits.
                        match out.loaded {
                            true => out.values.new_flight(),
                            false => out.values.again(),
                        }
                    }
                    out.loaded &= out.translator.quiet();
                }
                None => {}
            }
        }
        if !quit && checked.elapsed() >= SEARCH_EVERY {
            checked = Instant::now();
            if !alive(sim.pid) {
                out.log.line("the sim's process is gone");
                out.take(In::Quit);
                quit = true;
            }
        }
        if !quit {
            asks(Some((lib, handle)), out);
            send_values(lib, handle, out);
            // "While held": each due again, never while the sim is quiet (paused: it would play them all at the unpause).
            let quiet = out.translator.quiet();
            for key in out.held.due(Instant::now(), quiet) {
                if key.starts_with("typed-") {
                    send_typed(Some((lib, handle)), out, &key);
                } else {
                    send_command(Some((lib, handle)), out, &key);
                }
            }
        }
        out.tick();
        if !quit {
            // A name of the user's held back by the rate: due within NUMBER_EVERY, so no longer a wait.
            let wait = if out.translator.typed_held() {
                crate::translate::NUMBER_EVERY.as_millis() as u32
            } else {
                250
            };
            // A value held back by the pace: due within it.
            let wait = match out.values.wait_for(Instant::now()) {
                Some(d) => wait.min(d.as_millis().max(1) as u32),
                None => wait,
            };
            // A "while held" repeat due: within it.
            let wait = match out.held.wait(Instant::now()) {
                Some(d) => wait.min(d.as_millis().max(1) as u32),
                None => wait,
            };
            // SAFETY: our event; at most a beat's wait.
            unsafe { WaitForSingleObject(event, wait) };
        }
    }
    WAKE.store(0, std::sync::atomic::Ordering::Release);
    // SAFETY: our handle and event, closed once.
    unsafe {
        (lib.close)(handle);
        CloseHandle(event);
    }
}

/// The data asked for and the events subscribed to.
fn subscribe(lib: &Library, handle: HANDLE, probe: bool) -> Result<(), String> {
    let cs = |s: &str| CString::new(s).map_err(|e| e.to_string());
    let vars: Vec<(&str, &str)> = if probe {
        PROBE.iter().map(|(v, u, _)| (*v, *u)).collect()
    } else {
        crate::list::numeric()
            .map(|v| (v.simvar, v.sim_unit))
            .collect()
    };
    for (simvar, unit) in vars {
        let (simvar, unit) = (cs(simvar)?, cs(unit)?);
        // SAFETY: the SDK's signature, NUL-terminated strings.
        let hr = unsafe {
            (lib.define)(
                handle,
                0,
                simvar.as_ptr(),
                unit.as_ptr(),
                DATATYPE_FLOAT64,
                0.0,
                UNUSED,
            )
        };
        if hr < 0 {
            return Err(format!("can't ask for {simvar:?} ({hr:#x})"));
        }
    }
    let (period, flags) = if probe {
        (PERIOD_SECOND, 0)
    } else {
        (PERIOD_SIM_FRAME, FLAG_CHANGED)
    };
    // SAFETY: the SDK's signature.
    let hr = unsafe { (lib.request)(handle, 0, 0, OBJECT_ID_USER, period, flags, 0, 0, 0) };
    if hr < 0 {
        return Err(format!("can't request the data ({hr:#x})"));
    }
    // The texts, probe or not: each its own definition and request (a text of 256 bytes, no unit).
    let texts = VARS
        .iter()
        .filter(|v| matches!(v.kind, crate::list::Kind::Text(..)));
    for (id, v) in (TEXT_FIRST..).zip(texts) {
        let simvar = cs(v.simvar)?;
        // SAFETY: the SDK's signatures; a text has no unit (NULL).
        let hr = unsafe {
            (lib.define)(
                handle,
                id,
                simvar.as_ptr(),
                std::ptr::null(),
                DATATYPE_STRING256,
                0.0,
                UNUSED,
            )
        };
        if hr < 0 {
            return Err(format!("can't ask for {simvar:?} ({hr:#x})"));
        }
        // SAFETY: the SDK's signature.
        let hr = unsafe { (lib.request)(handle, id, id, OBJECT_ID_USER, period, flags, 0, 0, 0) };
        if hr < 0 {
            return Err(format!("can't request {simvar:?} ({hr:#x})"));
        }
    }
    for (id, name) in EVENTS.iter().enumerate() {
        let name = cs(name)?;
        // SAFETY: the SDK's signature.
        unsafe { (lib.subscribe)(handle, id as u32, name.as_ptr()) };
    }
    if probe {
        for (i, name) in THROTTLE.iter().enumerate() {
            let (id, name) = (THROTTLE_FIRST + i as u32, cs(name)?);
            // SAFETY: the SDK's signatures; FALSE: seen, never masked.
            unsafe {
                (lib.map)(handle, id, name.as_ptr());
                (lib.group)(handle, GROUP, id, 0);
            }
        }
        // SAFETY: the SDK's signature.
        unsafe { (lib.priority)(handle, GROUP, GROUP_PRIORITY_HIGHEST) };
    }
    Ok(())
}

/// SideStick's asks waiting, applied: a new name defined at once while connected (`sim`), a forgotten one's request
/// stopped and nothing more said of it. Outside a connect, only kept for the next one.
fn asks(sim: Option<(&Library, HANDLE)>, out: &mut Out) {
    let Some(rx) = &out.asks else {
        return;
    };
    let asks: Vec<crate::watch::Ask> = rx.try_iter().collect();
    for ask in asks {
        // An axis's value: as many as SideStick sends, never logged one by one.
        if let crate::watch::Ask::Axis { key, value } = &ask {
            if !out.values.axis(key, *value) {
                out.log.line(&format!("axis {key}: not one of ours"));
            }
            continue;
        }
        if matches!(ask, crate::watch::Ask::End) {
            end(sim, out);
        }
        out.log.line(&format!("asked: {ask:?}"));
        match &ask {
            crate::watch::Ask::Put { key, to } => {
                if !out.values.put(key, *to) {
                    out.log.line(&format!("put {key}: not one of ours"));
                }
                continue;
            }
            crate::watch::Ask::Step { key, by, wrap } => {
                let quiet = out.translator.quiet();
                match out.values.step(key, *by, *wrap, quiet) {
                    Ok(to) => out.log.line(&format!("step {key}: to {to:.3}")),
                    Err(why) => out.log.line(&format!("step {key}: dropped, {why:?}")),
                }
                continue;
            }
            // A value of the user's own: named to the sim now if connected, else at the connect.
            crate::watch::Ask::Value { key, name } => {
                if let Some(i) = out.values.name(key, name)
                    && let Some((lib, handle)) = sim
                {
                    map_value(lib, handle, out, i);
                }
                continue;
            }
            crate::watch::Ask::Ends {
                key,
                low,
                high,
                rest,
            } => {
                if !out.values.ends(key, (*low, *high), *rest) {
                    out.log.line(&format!("ends {key}: not one of the user's"));
                }
                continue;
            }
            crate::watch::Ask::Free { key } => {
                out.values.free(key);
                continue;
            }
            // A value held ("Hold at"), "Brakes" too: `send_values` sends it, now if connected, else at the connect.
            crate::watch::Ask::Start { key, at, then } if out.values.is_held_here(key) => {
                if !out.values.start(key, *at, *then) {
                    out.log.line(&format!("start {key}: no number, not held"));
                }
                continue;
            }
            crate::watch::Ask::Stop { key } if out.values.is_held_here(key) => {
                out.values.stop(key);
                continue;
            }
            crate::watch::Ask::Start { key, .. } => {
                start_held(sim, out, key);
                continue;
            }
            crate::watch::Ask::Stop { key } => {
                out.held.stop(key);
                continue;
            }
            _ => {}
        }
        if let crate::watch::Ask::Send { key } = &ask
            && key.starts_with("typed-")
        {
            send_typed(sim, out, key);
            continue;
        }
        if let crate::watch::Ask::Send { key } = &ask {
            // A command held by a value (the brakes) has no one-shot: sent once it would set its event with 0 (the left
            // brake at half) and never stop. Its `start` and `stop` only.
            if !crate::list::sendable_once(key) {
                out.log
                    .line(&format!("send {key}: held only (start and stop), not sent"));
                continue;
            }
            send_command(sim, out, key);
            continue;
        }
        if let Some(gone) = out.watches.apply(ask) {
            out.translator.forget(&gone.key);
            // A command's map stays the sim's (SimConnect has no unmap): nothing to stop, it's just never sent again.
            if let Some((lib, handle)) = sim.filter(|_| !gone.event) {
                // SAFETY: the SDK's signature; PERIOD_NEVER stops the request.
                unsafe {
                    (lib.request)(
                        handle,
                        gone.id,
                        gone.id,
                        OBJECT_ID_USER,
                        PERIOD_NEVER,
                        0,
                        0,
                        0,
                        0,
                    )
                };
            }
        }
        if let (Some((lib, handle)), Some(w)) = (sim, out.watches.list.last_mut())
            && w.packets.is_empty()
        {
            define(lib, handle, w);
        }
    }
}

/// A name of the user's asked of the sim: its own definition and request (each change, every frame at most), the packet of
/// each call kept, so an exception is told apart by the name it's about.
fn define(lib: &Library, handle: HANDLE, w: &mut crate::watch::Watched) {
    let packet = |packets: &mut Vec<u32>| {
        let mut id = 0u32;
        // SAFETY: the SDK's signature, our handle.
        if unsafe { (lib.last_sent)(handle, &mut id) } >= 0 {
            packets.push(id);
        }
    };
    // A command of the user's: its event mapped under its ID, in our commands' group (an unknown one refused there,
    // exception 7, as the twelve's: the packet kept tells it apart). Never sent by the map.
    if w.event {
        let Ok(name) = CString::new(w.name.as_str()) else {
            return;
        };
        // SAFETY: the SDK's signatures, our handle, a NUL-terminated name; not maskable.
        unsafe {
            (lib.map)(handle, w.id, name.as_ptr());
        }
        packet(&mut w.packets);
        // SAFETY: the SDK's signature.
        unsafe { (lib.group)(handle, COMMAND_GROUP, w.id, 0) };
        return;
    }
    // Checked printable ASCII when asked (`watch::ask`): no NUL inside.
    let (Ok(name), Ok(unit)) = (CString::new(w.name.as_str()), CString::new(w.unit.as_str()))
    else {
        return;
    };
    // SAFETY: the SDK's signatures, NUL-terminated strings.
    unsafe {
        (lib.define)(
            handle,
            w.id,
            name.as_ptr(),
            unit.as_ptr(),
            DATATYPE_FLOAT64,
            0.0,
            UNUSED,
        );
        packet(&mut w.packets);
        (lib.request)(
            handle,
            w.id,
            w.id,
            OBJECT_ID_USER,
            PERIOD_SIM_FRAME,
            FLAG_CHANGED,
            0,
            0,
            0,
        );
        packet(&mut w.packets);
    }
}

/// The probe's `--try` names: each its own definition and request (once a second), the packet of each call kept, so an
/// exception is told apart by the name it's about.
fn try_names(lib: &Library, handle: HANDLE, tries: &mut [Tried]) -> Result<(), String> {
    let cs = |s: &str| CString::new(s).map_err(|e| e.to_string());
    let last = |packets: &mut Vec<(u32, &'static str)>, what| {
        let mut id = 0u32;
        // SAFETY: the SDK's signature, our handle.
        if unsafe { (lib.last_sent)(handle, &mut id) } >= 0 {
            packets.push((id, what));
        }
    };
    for (id, t) in (TRY_FIRST..).zip(tries.iter_mut()) {
        t.packets.clear();
        t.last = None;
        let (name, unit) = (cs(&t.name)?, cs(&t.unit)?);
        // SAFETY: the SDK's signature, NUL-terminated strings.
        let hr = unsafe {
            (lib.define)(
                handle,
                id,
                name.as_ptr(),
                unit.as_ptr(),
                DATATYPE_FLOAT64,
                0.0,
                UNUSED,
            )
        };
        println!("try {:?} ({:?}): defined, hr {hr:#x}", t.name, t.unit);
        last(&mut t.packets, "define");
        // SAFETY: the SDK's signature.
        let hr =
            unsafe { (lib.request)(handle, id, id, OBJECT_ID_USER, PERIOD_SECOND, 0, 0, 0, 0) };
        println!("try {:?}: requested, hr {hr:#x}", t.name);
        last(&mut t.packets, "request");
    }
    Ok(())
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn text_at(b: &[u8], at: usize, len: usize) -> String {
    let field = b.get(at..(at + len).min(b.len())).unwrap_or_default();
    let end = field.iter().position(|&c| c == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).into_owned()
}

/// One message, read at the SDK's offsets (SIMCONNECT_RECV: size, version, ID; then the message's own fields).
fn message(b: &[u8], out: &mut Out) -> Option<In> {
    match u32_at(b, 8)? {
        RECV_OPEN => {
            let app = text_at(b, 12, 256);
            let v: Vec<u32> = (0..8).filter_map(|i| u32_at(b, 268 + 4 * i)).collect();
            let [maj, min, bmaj, bmin, smaj, smin, sbmaj, sbmin] = v[..] else {
                return None;
            };
            out.say(&format!("connected: {app} {maj}.{min}.{bmaj}.{bmin}, SimConnect {smaj}.{smin}.{sbmaj}.{sbmin}"));
            Some(In::Open {
                app,
                version: format!("{maj}.{min}.{bmaj}.{bmin}"),
            })
        }
        RECV_QUIT => Some(In::Quit),
        RECV_EVENT | RECV_EVENT_FILENAME => {
            let id = u32_at(b, 16)?;
            let data = u32_at(b, 20)?;
            if let Some(name) = id
                .checked_sub(THROTTLE_FIRST)
                .and_then(|i| THROTTLE.get(i as usize))
            {
                if out.probe {
                    println!("throttle command: {name} {}", data as i32);
                }
                out.log
                    .line(&format!("throttle command: {name} {}", data as i32));
                return None;
            }
            let name = EVENTS.get(id as usize)?.to_string();
            if out.probe {
                println!("event {name} {data}");
            }
            if u32_at(b, 8)? == RECV_EVENT_FILENAME {
                // The file's path stays in the log only (recordings keep no paths).
                out.log
                    .line(&format!("event {name}: {}", text_at(b, 24, 260)));
            }
            Some(In::Event { name, data })
        }
        RECV_EXCEPTION => {
            let (code, send, index) = (u32_at(b, 12)?, u32_at(b, 16)?, u32_at(b, 20)?);
            // A command the sim doesn't know, refused at its map: SideStick is told once a connect, never sent.
            if let Some(&(_, i)) = out.command_maps.iter().find(|(p, _)| *p == send) {
                let key = crate::list::COMMANDS[i].key;
                out.log.line(&format!(
                    "SimConnect exception {code} at the map of {key}: unknown"
                ));
                if !out.commands_unknown.contains(&i) {
                    out.commands_unknown.push(i);
                    return Some(In::Unknown { key: key.into() });
                }
                return None;
            }
            // A value the sim doesn't know, refused at its map or its definition: SideStick is told once a connect.
            if let Some(&(_, i)) = out.value_maps.iter().find(|(p, _)| *p == send) {
                let key = out.values.get(i).key;
                out.log.line(&format!(
                    "SimConnect exception {code} at the map of value {key}: unknown"
                ));
                return (out.values.refused(i)).then(|| In::Unknown { key: key.into() });
            }
            // A name of the user's the sim refused (an unknown name, a unit it doesn't take): SideStick is told.
            if let Some(key) = out.watches.refused(send) {
                out.say(&format!(
                    "SimConnect exception {code} (send {send}, index {index}): {key} refused"
                ));
                return Some(In::Unknown { key });
            }
            let about = (out.tries.iter())
                .find_map(|t| {
                    let (_, what) = t.packets.iter().find(|(p, _)| *p == send)?;
                    Some(format!(", the {what} of {:?} ({:?})", t.name, t.unit))
                })
                .unwrap_or_default();
            out.say(&format!(
                "SimConnect exception {code} (send {send}, index {index}){about}"
            ));
            None
        }
        RECV_SIMOBJECT_DATA => {
            // A text: 256 bytes, its key by its request (the probe prints it when it changes).
            let request = u32_at(b, 12)?;
            // The values' own readings, one message a frame: never on the wire nor logged. All of them or none: one the sim
            // refused would shift the others.
            if request == READINGS_DEF {
                let readings: Vec<f64> = (b.get(40..)?.as_chunks::<8>().0.iter())
                    .map(|c| f64::from_le_bytes(*c))
                    .collect();
                if u32_at(b, 36)? as usize == crate::values::stepped().count() {
                    let quiet = out.translator.quiet();
                    out.values.frame(&readings, quiet, Instant::now());
                }
                return None;
            }
            if let Some(w) = out.watches.by_id(request) {
                // Refused: its readings (0) are never a value.
                if w.unknown {
                    return None;
                }
                let value = f64::from_le_bytes(b.get(40..48)?.try_into().ok()?);
                return Some(In::Typed {
                    key: w.key.clone(),
                    value,
                });
            }
            if let Some(t) =
                (request.checked_sub(TRY_FIRST)).and_then(|i| out.tries.get_mut(i as usize))
            {
                let v = f64::from_le_bytes(b.get(40..48)?.try_into().ok()?);
                if t.last != Some(v) {
                    t.last = Some(v);
                    let line = format!("try {:?} ({:?}) = {v}", t.name, t.unit);
                    println!("{line}");
                    out.log.line(&line);
                }
                return None;
            }
            if request >= TEXT_FIRST {
                let texts = VARS
                    .iter()
                    .filter(|v| matches!(v.kind, crate::list::Kind::Text(..)));
                let key = texts
                    .clone()
                    .nth((request - TEXT_FIRST) as usize)?
                    .key
                    .to_string();
                let value = text_at(b, 40, 256);
                if out.probe && out.texts.get(&key) != Some(&value) {
                    println!("{key}: {value}");
                    out.texts.insert(key.clone(), value.clone());
                }
                return Some(In::Text { key, value });
            }
            let count = u32_at(b, 36)? as usize;
            let values: Vec<f64> = (0..count)
                .filter_map(|i| {
                    Some(f64::from_le_bytes(
                        b.get(40 + 8 * i..48 + 8 * i)?.try_into().ok()?,
                    ))
                })
                .collect();
            if out.probe {
                let line: Vec<String> = (values.iter().zip(PROBE))
                    .map(|(v, (_, _, short))| format!("{v:.1} {short}"))
                    .collect();
                println!("{}", line.join(" | "));
            }
            Some(In::Data(values))
        }
        _ => None,
    }
}

/// The send probe's definition, request and notification group (apart from the read side's IDs).
const CHECK_DEF: u32 = 2000;
const CHECK_GROUP: u32 = 1;

/// What the send probe heard: its readings (from the test's start) and the sim's exceptions (code, send ID).
#[derive(Default)]
struct Heard {
    reads: Vec<(Duration, [f64; crate::send_check::READS.len()])>,
    exceptions: Vec<(u32, u32)>,
}

/// Every message waiting, read.
fn pump(lib: &Library, handle: HANDLE, start: Instant, heard: &mut Heard) {
    loop {
        let mut data: *mut u8 = null_mut();
        let mut size = 0u32;
        // SAFETY: the SDK's signature; the pointer stays valid until the next call.
        let hr = unsafe { (lib.next)(handle, &mut data, &mut size) };
        if hr < 0 || data.is_null() || size < 12 {
            return;
        }
        // SAFETY: SimConnect's buffer of `size` bytes, read before the next call.
        let b = unsafe { std::slice::from_raw_parts(data, size as usize) };
        match u32_at(b, 8) {
            Some(RECV_SIMOBJECT_DATA) if u32_at(b, 12) == Some(CHECK_DEF) => {
                let f = |at: usize| {
                    b.get(at..at + 8)
                        .and_then(|s| s.try_into().ok())
                        .map(f64::from_le_bytes)
                };
                let mut row = [0.0; crate::send_check::READS.len()];
                let read = (row.iter_mut().enumerate())
                    .all(|(i, v)| f(40 + 8 * i).map(|x| *v = x).is_some());
                if read {
                    heard.reads.push((start.elapsed(), row));
                }
            }
            Some(RECV_EXCEPTION) => {
                if let (Some(code), Some(send)) = (u32_at(b, 12), u32_at(b, 16)) {
                    // Printed as it comes, setup included (one at the map would go unseen otherwise).
                    println!("  the sim's exception {code} on send {send}");
                    heard.exceptions.push((code, send));
                }
            }
            _ => {}
        }
    }
}

/// `--send-check` ([`crate::send_check`]): the send probe played on the running sim, printed and logged. Run by hand,
/// a flight loaded, on the ground.
pub fn send_check(needs: Option<PathBuf>, axes_only: bool) {
    use crate::send_check::{self as check, EVENT_FIRST, EVENTS, READS};
    let mut log = Log::open();
    let mut say = |text: String| {
        println!("{text}");
        log.line(&format!("send check: {text}"));
    };
    let Some(sim) = find_sim() else {
        say("no sim running: load a flight first".into());
        return;
    };
    let dlls = crate::dlls(sim.exe.as_deref(), needs.as_deref());
    let Some(lib) = dlls.iter().find_map(|d| Library::load(d).ok()) else {
        say("SimConnect not loaded (--needs <SimConnect.dll>?)".into());
        return;
    };
    let Some(transmit) = lib.transmit else {
        say(format!(
            "{} has no SimConnect_TransmitClientEvent",
            lib.path.display()
        ));
        return;
    };
    // SAFETY: an auto-reset event SimConnect signals when a message waits.
    let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
    let mut handle: HANDLE = null_mut();
    // SAFETY: the SDK's signature; no window, no user message, our event.
    let hr = unsafe {
        (lib.open)(
            &mut handle,
            c"SideStick send check".as_ptr(),
            null_mut(),
            0,
            event,
            0,
        )
    };
    if hr < 0 || handle.is_null() {
        say(format!(
            "the sim refused the connection ({hr:#x}): still starting?"
        ));
        return;
    }
    let packet = || {
        let mut id = 0u32;
        // SAFETY: the SDK's signature.
        unsafe { (lib.last_sent)(handle, &mut id) };
        id
    };
    // Our events in our own group, at the highest priority: sent as a client of that priority (the SDK's default use of
    // GroupID), so no flag whose number the docs don't give.
    let mut unknown_map = None;
    for (i, name) in EVENTS.iter().enumerate() {
        let (id, name_c) = (
            EVENT_FIRST + i as u32,
            CString::new(*name).unwrap_or_default(),
        );
        // SAFETY: the SDK's signatures; not maskable.
        unsafe {
            (lib.map)(handle, id, name_c.as_ptr());
            if name.starts_with("SIDESTICK_") {
                unknown_map = Some(packet());
            }
            (lib.group)(handle, CHECK_GROUP, id, 0);
        }
    }
    // SAFETY: the SDK's signature.
    unsafe { (lib.priority)(handle, CHECK_GROUP, GROUP_PRIORITY_HIGHEST) };
    say(format!(
        "set up: the unknown name's map was send {}, the last setup send {}",
        unknown_map.map_or("?".into(), |p| p.to_string()),
        packet()
    ));
    for (simvar, unit) in READS {
        let (s, u) = (
            CString::new(*simvar).unwrap_or_default(),
            CString::new(*unit).unwrap_or_default(),
        );
        // SAFETY: the SDK's signature, NUL-terminated strings.
        unsafe {
            (lib.define)(
                handle,
                CHECK_DEF,
                s.as_ptr(),
                u.as_ptr(),
                DATATYPE_FLOAT64,
                0.0,
                UNUSED,
            )
        };
    }
    // SAFETY: the SDK's signature; every sim frame, changed or not (the frames are counted).
    unsafe {
        (lib.request)(
            handle,
            CHECK_DEF,
            CHECK_DEF,
            OBJECT_ID_USER,
            PERIOD_SIM_FRAME,
            0,
            0,
            0,
            0,
        )
    };
    let send = |name: &str, value: i32| {
        let i = EVENTS.iter().position(|e| *e == name).unwrap_or(0) as u32;
        // SAFETY: the SDK's signature; the user's aircraft, our group.
        unsafe {
            transmit(
                handle,
                OBJECT_ID_USER,
                EVENT_FIRST + i,
                value as u32,
                CHECK_GROUP,
                0,
            )
        };
        packet()
    };
    // What the aircraft shows before anything moves (put back at the end).
    let mut heard = Heard::default();
    let start = Instant::now();
    while heard.reads.is_empty() && start.elapsed() < Duration::from_secs(5) {
        pump(&lib, handle, start, &mut heard);
        std::thread::sleep(Duration::from_millis(5));
    }
    let Some(&(_, before)) = heard.reads.first() else {
        say("no reading from the sim in 5 s: is a flight loaded (not the menu)?".into());
        // SAFETY: our handle.
        unsafe { (lib.close)(handle) };
        return;
    };
    say(format!(
        "before: elevator {:.4}, left brake {:.4}, trim {:.5} rad",
        before[0], before[1], before[2]
    ));
    // The elevator's line (from the first curve): how a sent value reads, to put it back and to know the last value.
    let mut fit: Option<(f64, f64)> = None;
    let script = if axes_only {
        check::slow_axes()
    } else {
        check::script()
    };
    for test in script {
        say(format!("--- {}: moves {}", test.name, test.moves));
        std::thread::sleep(Duration::from_secs(2));
        let mut heard = Heard::default();
        let start = Instant::now();
        let mut late = Duration::ZERO;
        let mut packets = Vec::new();
        let mut next = 0;
        let end = test.sends.last().map_or(Duration::ZERO, |s| s.at) + test.watch;
        loop {
            pump(&lib, handle, start, &mut heard);
            let now = start.elapsed();
            while let Some(s) = test.sends.get(next).filter(|s| s.at <= now) {
                packets.push(send(s.event, s.value));
                late = late.max(start.elapsed() - s.at);
                next += 1;
            }
            if next == test.sends.len() && now >= end {
                break;
            }
            // Sleep only when the next send is far: Windows sleeps 1 to 15 ms.
            match test.sends.get(next) {
                Some(s) if s.at.saturating_sub(now) < Duration::from_millis(20) => {
                    std::thread::yield_now()
                }
                _ => std::thread::sleep(Duration::from_millis(1)),
            }
        }
        let column = |c: usize| -> Vec<(Duration, f64)> {
            heard.reads.iter().map(|(t, v)| (*t, v[c])).collect()
        };
        say(format!(
            "{} sends, {} readings, the latest send {:.1} ms late",
            test.sends.len(),
            heard.reads.len(),
            late.as_secs_f64() * 1000.0
        ));
        match test.name {
            n if n.starts_with("curve") => {
                let points = check::settled(&test.sends, &column(0));
                for (sent, read) in &points {
                    say(format!("  sent {sent:>7} → read {read:.4}"));
                }
                if let Some((slope, cross, worst)) = check::line(&points) {
                    say(format!(
                        "  line: read = {slope:.3e} × sent + {cross:.4}, worst point {:.1} % of the span off it: {}",
                        worst * 100.0,
                        if worst < 0.02 {
                            "straight (no curve applied)"
                        } else {
                            "CURVED"
                        }
                    ));
                    fit.get_or_insert((slope, cross));
                }
            }
            "brakes" => {
                let brake = column(1);
                let (peak, back) = check::decay(&brake, Duration::ZERO, Duration::from_secs(3));
                say(format!(
                    "  one press: peak {peak:.4}, back under a tenth after {}",
                    back.map_or("never (it stayed)".into(), |b| format!(
                        "{} ms",
                        b.as_millis()
                    ))
                ));
                let (peak, back) = check::decay(&brake, Duration::from_secs(3), end);
                say(format!(
                    "  pressed every 100 ms: peak {peak:.4}, back under a tenth {} after the run started",
                    back.map_or("never".into(), |b| format!("{} ms", b.as_millis()))
                ));
                for at in [100u64, 500, 1000, 2900, 3500, 4900, 5500, 7000] {
                    let v = brake.iter().rfind(|(t, _)| t.as_millis() as u64 <= at);
                    say(format!("  at {at} ms: {:.4}", v.map_or(f64::NAN, |v| v.1)));
                }
            }
            "trim" => {
                let trim = column(2);
                for (at, what) in [
                    (0u64, "before"),
                    (900, "after 1 up"),
                    (2900, "after 21 up"),
                    (5000, "after 21 down"),
                ] {
                    let v = trim
                        .iter()
                        .rfind(|(t, _)| t.as_millis() as u64 <= at.max(1));
                    say(format!("  {what}: {:.5} rad", v.map_or(f64::NAN, |v| v.1)));
                }
            }
            // The axes (6): each step as the sim showed it, its own column.
            n if n.starts_with("AXIS_") => {
                let c = match n {
                    "AXIS_ELEVATOR_SET" => 0,
                    "AXIS_THROTTLE_SET" => 3,
                    "AXIS_AILERONS_SET" => 4,
                    _ => 5,
                };
                for (sent, read) in check::settled(&test.sends, &column(c)) {
                    say(format!("  sent {sent:>7} → read {read:.4}"));
                }
                // Put back: the throttle to idle, the others centered.
                send(n, if c == 3 { check::AXIS_MIN } else { 0 });
            }
            n if n.starts_with("rate") => {
                let last = test.sends.last().map_or(0, |s| s.value) as f64;
                let expected = fit.map_or(last / 16383.0, |(s, c)| s * last + c);
                let r = check::rate(&test.sends, &column(0), expected);
                say(format!(
                    "  {} sent, {} frames ({:.1} ms each), {} values shown, the last {}",
                    r.sent,
                    r.frames,
                    r.frame_ms,
                    r.distinct,
                    r.lag_frames.map_or("never shown".into(), |f| format!(
                        "shown {f} frame(s) after"
                    ))
                ));
            }
            _ => {
                let map = unknown_map.map_or("?".into(), |p| p.to_string());
                let sent: Vec<String> = packets.iter().map(u32::to_string).collect();
                say(format!(
                    "  exceptions (code, send): {:?}; the map was send {map}, the transmit send {}",
                    heard.exceptions,
                    sent.join(", ")
                ));
            }
        }
        // The elevator back where it was, after a test that moved it.
        if test.sends.iter().any(|s| s.event.contains("ELEVATOR")) {
            let value = fit.map_or(0.0, |(s, c)| (before[0] - c) / s);
            send(
                "AXIS_ELEVATOR_SET",
                value
                    .round()
                    .clamp(check::AXIS_MIN as f64, check::AXIS_MAX as f64) as i32,
            );
        }
    }
    std::thread::sleep(Duration::from_millis(500));
    let mut heard = Heard::default();
    let start = Instant::now();
    while heard.reads.is_empty() && start.elapsed() < Duration::from_secs(2) {
        pump(&lib, handle, start, &mut heard);
        std::thread::sleep(Duration::from_millis(5));
    }
    if let Some(&(_, after)) = heard.reads.first() {
        say(format!(
            "after: elevator {:.4}, left brake {:.4}, trim {:.5} rad (before: {:.4}, {:.4}, {:.5})",
            after[0], after[1], after[2], before[0], before[1], before[2]
        ));
    }
    // SAFETY: our handle and event, closed once.
    unsafe {
        (lib.close)(handle);
        CloseHandle(event);
    }
}

/// The commands' client event IDs (apart from the probe's and the send check's) and their notification group.
const COMMAND_FIRST: u32 = 300;
const COMMAND_GROUP: u32 = 2;

/// Each command SideStick may send ([`crate::list::COMMANDS`]) named to the sim, at each connect: the packet of each map
/// kept (an unknown event is refused there, exception 7: the send probe), sent as a client of the highest priority.
fn map_commands(lib: &Library, handle: HANDLE, out: &mut Out) {
    out.command_maps.clear();
    out.commands_unknown.clear();
    for (i, c) in crate::list::COMMANDS.iter().enumerate() {
        let Ok(event) = CString::new(c.event) else {
            continue;
        };
        let id = COMMAND_FIRST + i as u32;
        let mut packet = 0u32;
        // SAFETY: the SDK's signatures, our handle, a NUL-terminated name; not maskable.
        unsafe {
            (lib.map)(handle, id, event.as_ptr());
            (lib.last_sent)(handle, &mut packet);
            (lib.group)(handle, COMMAND_GROUP, id, 0);
        }
        out.command_maps.push((packet, i));
    }
    // SAFETY: the SDK's signature.
    unsafe { (lib.priority)(handle, COMMAND_GROUP, GROUP_PRIORITY_HIGHEST) };
}

/// SideStick's `start <key>` (a held command, format 8): a listed one by its `how`, a command of the user's by its mark (a
/// "while held" one repeated; a "holdable" one sent once: MSFS's events have no stop). Sent at once; told again (a connect):
/// nothing new. One held by a value ("Brakes" too) is [`crate::values`]'s.
fn start_held(sim: Option<(&Library, HANDLE)>, out: &mut Out, key: &str) {
    use crate::list::How;
    let how = if key.starts_with("typed-") {
        match out.watches.list.iter().find(|w| w.key == key && w.event) {
            Some(w) if w.repeat => How::Repeat,
            Some(_) => How::Once,
            None => {
                out.log
                    .line(&format!("start {key}: not one of the user's commands"));
                return;
            }
        }
    } else {
        match crate::list::COMMANDS.iter().find(|c| c.key == key) {
            Some(c) => c.how,
            None => {
                out.log.line(&format!("start {key}: not one of ours"));
                return;
            }
        }
    };
    let new = out.held.start(key, how, Instant::now());
    match how {
        // Not here ([`crate::values`]).
        How::Holds => {}
        _ if !new => {}
        _ if key.starts_with("typed-") => send_typed(sim, out, key),
        _ => send_command(sim, out, key),
    }
}

/// SideStick's `send <key>`: its event to the sim, now. Not connected, a key we don't list, one the sim refused at the
/// map, or a SimConnect.dll with no `TransmitClientEvent`: nothing (SideStick drops and counts what can't go out).
fn send_command(sim: Option<(&Library, HANDLE)>, out: &mut Out, key: &str) {
    let Some(i) = crate::list::COMMANDS.iter().position(|c| c.key == key) else {
        out.log.line(&format!("send {key}: not one of ours"));
        return;
    };
    let Some((lib, handle)) = sim else {
        out.log
            .line(&format!("send {key}: the sim isn't connected"));
        return;
    };
    if out.commands_unknown.contains(&i) {
        return;
    }
    let Some(transmit) = lib.transmit else {
        out.log
            .line("send: this SimConnect.dll has no TransmitClientEvent");
        return;
    };
    // SAFETY: the SDK's signature; the user's aircraft, our group.
    unsafe {
        transmit(
            handle,
            OBJECT_ID_USER,
            COMMAND_FIRST + i as u32,
            0,
            COMMAND_GROUP,
            0,
        )
    };
}

/// SideStick's `send typed-4`: a command of the user's (`map`), its event to the sim now. Not connected, not mapped, refused
/// at its map, or no `TransmitClientEvent`: nothing, as [`send_command`]. Sent with 0: a command that takes a number gets 0.
fn send_typed(sim: Option<(&Library, HANDLE)>, out: &mut Out, key: &str) {
    let Some(w) = out.watches.list.iter().find(|w| w.key == key && w.event) else {
        out.log
            .line(&format!("send {key}: not one of the user's commands"));
        return;
    };
    let Some((lib, handle)) = sim else {
        out.log
            .line(&format!("send {key}: the sim isn't connected"));
        return;
    };
    if w.unknown {
        // Said like every other case: the sim refused it at its map.
        out.log
            .line(&format!("send {key}: the sim doesn't know {}", w.name));
        return;
    }
    let Some(transmit) = lib.transmit else {
        out.log
            .line("send: this SimConnect.dll has no TransmitClientEvent");
        return;
    };
    // SAFETY: the SDK's signature; the user's aircraft, our group.
    unsafe { transmit(handle, OBJECT_ID_USER, w.id, 0, COMMAND_GROUP, 0) };
}

/// The values' client event IDs (apart from the commands'), one per place in [`crate::values::Values::all`], and their notification group;
/// the definition of their readings (its request too) and of each set directly (apart from the texts' and the probes').
const VALUE_FIRST: u32 = 400;
const VALUE_GROUP: u32 = 3;
const READINGS_DEF: u32 = 200;
const VALUE_DEF_FIRST: u32 = 210;

/// Each value SideStick may give ([`crate::list::VALUES`]) named to the sim at each connect (the packet kept: an unknown name is
/// refused there), at the highest priority, and what "Step" adds to read **every frame**, changed or not: a step's target counts
/// frames. Every axis and hold goes again (the sim may have started again).
fn map_values(lib: &Library, handle: HANDLE, out: &mut Out) {
    out.value_maps.clear();
    for i in 0..out.values.all().len() {
        map_value(lib, handle, out, i);
    }
    // SAFETY: the SDK's signature.
    unsafe { (lib.priority)(handle, VALUE_GROUP, GROUP_PRIORITY_HIGHEST) };
    for read in crate::list::VALUES.iter().filter_map(|v| v.read) {
        define_number(lib, handle, READINGS_DEF, read.simvar, read.unit);
    }
    // SAFETY: the SDK's signature.
    unsafe {
        (lib.request)(
            handle,
            READINGS_DEF,
            READINGS_DEF,
            OBJECT_ID_USER,
            PERIOD_SIM_FRAME,
            0,
            0,
            0,
            0,
        )
    };
    out.values.connected();
}

/// One number added to a definition of the sim's.
fn define_number(lib: &Library, handle: HANDLE, def: u32, simvar: &str, unit: &str) {
    let (Ok(simvar), Ok(unit)) = (CString::new(simvar), CString::new(unit)) else {
        return;
    };
    // SAFETY: the SDK's signature, our handle, NUL-terminated names.
    unsafe {
        (lib.define)(
            handle,
            def,
            simvar.as_ptr(),
            unit.as_ptr(),
            DATATYPE_FLOAT64,
            0.0,
            UNUSED,
        )
    };
}

/// The value at `i` named to the sim: its event mapped, or its variable's definition; the packet kept.
fn map_value(lib: &Library, handle: HANDLE, out: &mut Out, i: usize) {
    let v = *out.values.get(i);
    let mut packet = 0u32;
    let variable = match v.way {
        Way::Set(simvar, unit) => Some((simvar, unit)),
        Way::Own { direct: true } => Some((v.event, crate::list::OWN_UNIT)),
        Way::Event(..) | Way::Own { direct: false } => None,
    };
    if let Some((simvar, unit)) = variable {
        define_number(lib, handle, VALUE_DEF_FIRST + i as u32, simvar, unit);
        // SAFETY: the SDK's signature, our handle.
        unsafe { (lib.last_sent)(handle, &mut packet) };
    } else {
        let Ok(event) = CString::new(v.event) else {
            return;
        };
        let id = VALUE_FIRST + i as u32;
        // SAFETY: the SDK's signatures, our handle, a NUL-terminated name; not maskable.
        unsafe {
            (lib.map)(handle, id, event.as_ptr());
            (lib.last_sent)(handle, &mut packet);
            (lib.group)(handle, VALUE_GROUP, id, 0);
        }
    }
    out.value_maps.push((packet, i));
}

/// One value's number to the sim, now: its event, or its variable set directly.
fn transmit_value(lib: &Library, handle: HANDLE, (i, v): (usize, &ValueOut), number: f64) {
    if matches!(v.way, Way::Set(..) | Way::Own { direct: true }) {
        let Some(set_data) = lib.set_data else {
            return;
        };
        let mut number = number;
        // SAFETY: the SDK's signature; the user's aircraft, one f64, our definition of one.
        unsafe {
            set_data(
                handle,
                VALUE_DEF_FIRST + i as u32,
                OBJECT_ID_USER,
                0,
                0,
                8,
                (&mut number as *mut f64).cast(),
            )
        };
        return;
    }
    let Some(transmit) = lib.transmit else {
        return;
    };
    // SAFETY: the SDK's signature; the user's aircraft, our group; the value as the event's DWORD (a negative one as its
    // two's complement, as the SDK takes it).
    unsafe {
        transmit(
            handle,
            OBJECT_ID_USER,
            VALUE_FIRST + i as u32,
            number as i32 as u32,
            VALUE_GROUP,
            0,
        )
    };
}

/// The values due (paced, the last always sent: [`crate::values`]) to the sim; a button's logged, an axis's not (as many as the
/// stick gives).
fn send_values(lib: &Library, handle: HANDLE, out: &mut Out) {
    for s in out.values.due(Instant::now()) {
        let v = out.values.get(s.value);
        transmit_value(lib, handle, (s.value, v), s.number);
        if !s.by_axis {
            out.log.line(&format!("sent: {} {}", v.event, s.number));
        }
    }
}

/// SideStick closed our stdin (it stopped, or crashed): every axis we set and everything held to its rest (K11), then we end.
fn end(sim: Option<(&Library, HANDLE)>, out: &mut Out) -> ! {
    if let Some((lib, handle)) = sim {
        for s in out.values.rests() {
            let v = out.values.get(s.value);
            transmit_value(lib, handle, (s.value, v), s.number);
            (out.log).line(&format!("SideStick gone: {} to its rest", v.event));
        }
    }
    // Our session closed before we end, so the sends above aren't cut off with the process.
    if let Some((lib, handle)) = sim {
        // SAFETY: our handle, never used again (we end).
        unsafe { (lib.close)(handle) };
    }
    std::process::exit(0);
}

/// The measuring probe's client event IDs (one per pair, from here), its group, its definitions (one reading each, per
/// pair) and requests (the same IDs).
const MEASURE_EVENT_FIRST: u32 = 500;
const MEASURE_GROUP: u32 = 3;
/// Every throttle at idle.
const MEASURE_IDLE: u32 = 900;
const MEASURE_DEF: u32 = 3000;

/// The start check's readings (each its own definition), from here.
const MEASURE_START_DEF: u32 = 3900;

/// Set by Ctrl-C (or the console closing): the pair in progress is put back, then the probe ends.
static MEASURE_STOP: AtomicBool = AtomicBool::new(false);
/// The console is closing: Windows gives about 5 s, so the put-back's checks are short.
static MEASURE_CLOSING: AtomicBool = AtomicBool::new(false);
/// The probe is done, everything put back: the console's handler lets the process go.
static MEASURE_DONE: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn measure_ctrl(kind: u32) -> windows_sys::core::BOOL {
    use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT};
    MEASURE_STOP.store(true, Ordering::SeqCst);
    if kind != CTRL_C_EVENT && kind != CTRL_BREAK_EVENT {
        // The window closed, a logoff: the process ends as soon as this returns, so it waits for the put-back.
        MEASURE_CLOSING.store(true, Ordering::SeqCst);
        let start = Instant::now();
        while !MEASURE_DONE.load(Ordering::SeqCst) && start.elapsed() < Duration::from_millis(4500)
        {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    1
}

/// The probe's connection: what sends, sets and reads, with what the sim answered on the way.
struct Measure<'a> {
    lib: &'a Library,
    handle: HANDLE,
    transmit: Transmit,
    /// The sim closed: the run ends.
    quit: Cell<bool>,
    exceptions: RefCell<Vec<String>>,
    /// What each setup call was for, by its packet: an exception names it.
    asked: RefCell<Vec<(u32, String)>>,
    /// The calls SimConnect refused at once (their return codes).
    refused: RefCell<Vec<i32>>,
}

impl Measure<'_> {
    fn stopped(&self) -> bool {
        self.quit.get() || MEASURE_STOP.load(Ordering::SeqCst)
    }

    fn called(&self, hr: i32) {
        if hr < 0 {
            self.refused.borrow_mut().push(hr);
        }
    }

    /// The call just made was for `what`: an exception about it says so.
    fn asked(&self, what: &str) {
        let mut packet = 0u32;
        // SAFETY: the SDK's signature.
        self.called(unsafe { (self.lib.last_sent)(self.handle, &mut packet) });
        self.asked.borrow_mut().push((packet, what.to_string()));
    }

    fn define(&self, def: u32, read: &str, unit: &str) {
        let (r, u) = (
            CString::new(read).unwrap_or_default(),
            CString::new(unit).unwrap_or_default(),
        );
        // SAFETY: the SDK's signature, NUL-terminated strings.
        self.called(unsafe {
            (self.lib.define)(
                self.handle,
                def,
                r.as_ptr(),
                u.as_ptr(),
                DATATYPE_FLOAT64,
                0.0,
                UNUSED,
            )
        });
        self.asked(read);
    }

    /// The reading of a definition asked every sim frame (changed or not), or no more.
    fn ask(&self, def: u32, on: bool) {
        let period = if on { PERIOD_SIM_FRAME } else { PERIOD_NEVER };
        // SAFETY: the SDK's signature.
        self.called(unsafe {
            (self.lib.request)(self.handle, def, def, OBJECT_ID_USER, period, 0, 0, 0, 0)
        });
    }

    /// The readings of one definition waiting, stamped from `start`; exceptions and the sim's end noted.
    fn pump(&self, def: u32, start: Instant, reads: &mut Vec<(Duration, f64)>) {
        self.pump_each(|d, v| {
            if d == def {
                reads.push((start.elapsed(), v));
            }
        });
    }

    /// Every reading waiting, by its definition; exceptions and the sim's end noted.
    fn pump_each(&self, mut each: impl FnMut(u32, f64)) {
        loop {
            let mut data: *mut u8 = null_mut();
            let mut size = 0u32;
            // SAFETY: the SDK's signature; the pointer stays valid until the next call.
            let hr = unsafe { (self.lib.next)(self.handle, &mut data, &mut size) };
            if hr < 0 || data.is_null() || size < 12 {
                return;
            }
            // SAFETY: SimConnect's buffer of `size` bytes, read before the next call.
            let b = unsafe { std::slice::from_raw_parts(data, size as usize) };
            match u32_at(b, 8) {
                Some(RECV_SIMOBJECT_DATA) => {
                    let v = b.get(40..48).and_then(|s| s.try_into().ok());
                    if let Some((def, v)) = u32_at(b, 12).zip(v) {
                        each(def, f64::from_le_bytes(v));
                    }
                }
                Some(RECV_EXCEPTION) => {
                    if let Some(code) = u32_at(b, 12) {
                        let asked = self.asked.borrow();
                        let what = u32_at(b, 16)
                            .and_then(|id| asked.iter().find(|(packet, _)| *packet == id))
                            .map_or("a send or a set", |(_, what)| what);
                        self.exceptions
                            .borrow_mut()
                            .push(format!("{code} ({what})"));
                    }
                }
                Some(RECV_QUIT) => self.quit.set(true),
                _ => {}
            }
        }
    }

    /// What waits is from before the next send: read and dropped.
    fn drain(&self, def: u32) {
        self.pump(def, Instant::now(), &mut Vec::new());
    }

    /// A reading at rest (the last one after 2 s when it never rests). None: nothing read.
    fn at_rest(&self, def: u32) -> Option<f64> {
        let start = Instant::now();
        let mut reads = Vec::new();
        loop {
            self.pump(def, start, &mut reads);
            let out = start.elapsed() >= Duration::from_secs(2) || self.quit.get();
            match crate::measure::settled(&reads, Duration::from_millis(300), 0.0) {
                Some((v, held)) if held || out => return Some(v),
                None if out => return None,
                _ => std::thread::sleep(Duration::from_millis(2)),
            }
        }
    }

    /// What a send did to a reading that was at `was`: its value once it rests and true, or where it is after 6 s
    /// and false. One that hasn't moved is
    /// watched longer: a slow sim's late answer, or the frames already on their way, would pass for "ignored".
    fn answer(&self, def: u32, was: f64, grain: f64) -> (f64, bool) {
        let closing = MEASURE_CLOSING.load(Ordering::SeqCst);
        let (most, moved, still) = if closing {
            (400, 100, 250)
        } else {
            (6000, 300, 700)
        };
        let start = Instant::now();
        let mut reads = Vec::new();
        loop {
            self.pump(def, start, &mut reads);
            let out = start.elapsed() >= Duration::from_millis(most) || self.quit.get();
            let last = reads.last().map(|(_, v)| *v);
            let unmoved = last.is_some_and(|v| (v - was).abs() <= grain);
            let hold = if unmoved { still } else { moved };
            // Nothing at all read: no need to wait the longest.
            let out = out || (last.is_none() && start.elapsed() >= Duration::from_millis(1500));
            match crate::measure::settled(&reads, Duration::from_millis(hold), grain) {
                Some((v, held)) if held || out => return (v, held),
                None if out => return (f64::NAN, true),
                _ => std::thread::sleep(Duration::from_millis(2)),
            }
        }
    }

    /// Watches a reading come back to `before`: true as soon as it's there, false once it rests elsewhere (20 s at most:
    /// engines take their time).
    fn comes_back(
        &self,
        pair: &crate::measure::Pair,
        def: u32,
        was: f64,
        before: f64,
    ) -> (f64, bool) {
        let start = Instant::now();
        let closing = MEASURE_CLOSING.load(Ordering::SeqCst);
        let most = Duration::from_millis(if closing { 400 } else { 20_000 });
        let mut now = was;
        loop {
            let (v, rested) = self.answer(def, now, crate::measure::grain(pair));
            now = v;
            let back = crate::measure::is_back(pair, now, before);
            if back || rested || start.elapsed() >= most || self.quit.get() {
                return (now, back);
            }
        }
    }

    /// Every reading of the next `long`.
    fn every(&self, def: u32, long: Duration) -> Vec<f64> {
        let start = Instant::now();
        let mut reads = Vec::new();
        while start.elapsed() < long && !self.quit.get() {
            self.pump(def, start, &mut reads);
            std::thread::sleep(Duration::from_millis(2));
        }
        reads.into_iter().map(|(_, v)| v).collect()
    }

    fn send(&self, id: u32, def: u32, n: i64) {
        self.drain(def);
        // SAFETY: the SDK's signature; the user's aircraft, our group.
        self.called(unsafe {
            (self.transmit)(
                self.handle,
                OBJECT_ID_USER,
                id,
                crate::measure::as_data(n),
                MEASURE_GROUP,
                0,
            )
        });
    }

    fn set(&self, def: u32, v: f64) {
        let Some(set_data) = self.lib.set_data else {
            return;
        };
        self.drain(def);
        let mut v = v;
        // SAFETY: the SDK's signature; one f64, our definition.
        self.called(unsafe {
            set_data(
                self.handle,
                def,
                OBJECT_ID_USER,
                0,
                0,
                8,
                (&mut v as *mut f64).cast(),
            )
        });
    }

    /// One reading, once (the start check).
    fn once(&self, def: u32, read: &str, unit: &str) -> Option<f64> {
        self.define(def, read, unit);
        self.ask(def, true);
        let v = self.at_rest(def);
        self.ask(def, false);
        v
    }

    /// The plane as it stands, and what to say about its power (said, never refused).
    fn start(&self) -> (crate::measure::Start, Vec<&'static str>) {
        let on = |i: u32, read: &str| {
            self.once(MEASURE_START_DEF + i, read, "bool")
                .map(|v| v != 0.0)
        };
        let count = self
            .once(MEASURE_START_DEF, "NUMBER OF ENGINES", "number")
            .map_or(4, |n| n as usize);
        let mut start = crate::measure::Start {
            on_ground: on(1, "SIM ON GROUND"),
            parking_brake: on(2, "BRAKE PARKING POSITION"),
            engines: [Some(false); 4],
        };
        for (i, e) in start.engines.iter_mut().enumerate().take(count) {
            *e = on(3 + i as u32, &format!("ENG COMBUSTION:{}", i + 1));
        }
        let mut power = Vec::new();
        if on(7, "ELECTRICAL MASTER BATTERY") != Some(true) {
            power.push("the battery reads off: the radios and the autopilot may ignore everything");
        }
        if on(8, "AVIONICS MASTER SWITCH:1") != Some(true) {
            power.push("the avionics read off: the radios and the autopilot may ignore everything");
        }
        (start, power)
    }

    /// Puts a pair's reading back to `before`: each way known from `points` tried and checked; none worked, the rest of
    /// the range sent to learn one (a run stopped early). The reading at the end, and whether it's back.
    fn put_back(
        &self,
        pair: &crate::measure::Pair,
        (id, def): (u32, u32),
        before: f64,
        points: &mut Vec<(i64, f64)>,
        mut rested: bool,
    ) -> (f64, bool) {
        use crate::measure::{self as m, Way};
        let numbers = m::numbers(pair.sends);
        let mut tried = Vec::new();
        let grain = m::grain(pair);
        let mut now = self.answer(def, f64::NAN, grain).0;
        loop {
            for way in m::ways_back(pair, before, points, rested) {
                if tried.contains(&way) {
                    continue;
                }
                tried.push(way);
                match way {
                    Way::Send(n) => self.send(id, def, n),
                    Way::Set(v) => self.set(def, v),
                    Way::Idle => self.send(MEASURE_IDLE, def, 0),
                }
                let back;
                (now, back) = self.comes_back(pair, def, now, before);
                if back {
                    return (now, true);
                }
            }
            // A throttle isn't pushed up again to learn its way back.
            let next = (numbers.get(points.len())).filter(|_| !m::throttle(pair));
            match next {
                Some(&n) if !m::is_back(pair, now, before) && !self.quit.get() => {
                    self.send(id, def, n);
                    let held;
                    (now, held) = self.answer(def, now, grain);
                    rested &= held;
                    points.push((n, now));
                }
                _ => {
                    // A throttle not back: idle the last thing sent, even tried before.
                    if m::throttle(pair)
                        && !points.is_empty()
                        && !m::is_back(pair, now, before)
                        && tried.last() != Some(&Way::Idle)
                    {
                        self.send(MEASURE_IDLE, def, 0);
                        now = self.comes_back(pair, def, now, before).0;
                    }
                    return (now, m::is_back(pair, now, before));
                }
            }
        }
    }
}

/// `--measure <aircraft>` ([`crate::measure`]): the measuring probe played on the running sim, printed and logged. Run
/// by hand, a flight loaded, on the ground, parked, engine off (checked first: refused otherwise, unless `force`). `only`: these events' pairs, all when
/// empty.
/// Ctrl-C puts the pair in progress back, then ends; so do the console closing and a panic.
pub fn measure(needs: Option<PathBuf>, aircraft: String, force: bool, only: Vec<String>) {
    use crate::measure::{self as m, PAIRS};
    let mut log = Log::open();
    let mut say = |text: String| {
        println!("{text}");
        log.line(&format!("measure: {text}"));
    };
    let Some(sim) = find_sim() else {
        say("no sim running: load a flight first".into());
        return;
    };
    let dlls = crate::dlls(sim.exe.as_deref(), needs.as_deref());
    let Some(lib) = dlls.iter().find_map(|d| Library::load(d).ok()) else {
        say("SimConnect not loaded (--needs <SimConnect.dll>?)".into());
        return;
    };
    let Some(transmit) = lib.transmit else {
        say(format!(
            "{} has no SimConnect_TransmitClientEvent",
            lib.path.display()
        ));
        return;
    };
    // SAFETY: an auto-reset event SimConnect signals when a message waits.
    let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
    let mut handle: HANDLE = null_mut();
    // SAFETY: the SDK's signature; no window, no user message, our event.
    let hr = unsafe {
        (lib.open)(
            &mut handle,
            c"SideStick measure".as_ptr(),
            null_mut(),
            0,
            event,
            0,
        )
    };
    if hr < 0 || handle.is_null() {
        say(format!(
            "the sim refused the connection ({hr:#x}): still starting?"
        ));
        return;
    }
    let sim = Measure {
        lib: &lib,
        handle,
        transmit,
        quit: Cell::new(false),
        exceptions: RefCell::default(),
        asked: RefCell::default(),
        refused: RefCell::default(),
    };
    let close = || {
        // SAFETY: our handle and event, closed once.
        unsafe {
            (lib.close)(handle);
            CloseHandle(event);
        }
    };
    let (start, power) = sim.start();
    for line in power {
        say(format!("careful: {line}"));
    }
    let why = m::start_refused(&start);
    if !why.is_empty() {
        say(format!("not a parked plane: {}", why.join(", ")));
        if !force {
            say("nothing sent. Park it (engine off, parking brake set), or --force".into());
            close();
            return;
        }
        say("--force: going on anyway".into());
    }
    sim.exceptions.borrow_mut().clear();
    // SAFETY: a handler that sets flags and, on a close, waits for ours.
    unsafe { windows_sys::Win32::System::Console::SetConsoleCtrlHandler(Some(measure_ctrl), 1) };
    // An event in two pairs (FLAPS_SET) keeps one ID: the sim refuses it twice.
    let event_id = |i: usize| {
        let first = PAIRS.iter().position(|p| p.event == PAIRS[i].event);
        MEASURE_EVENT_FIRST + first.unwrap_or(i) as u32
    };
    let idle = CString::new(m::IDLE_EVENT).unwrap_or_default();
    // SAFETY: the SDK's signatures, a NUL-terminated string; not maskable.
    unsafe {
        sim.called((lib.map)(handle, MEASURE_IDLE, idle.as_ptr()));
        sim.asked(m::IDLE_EVENT);
        sim.called((lib.group)(handle, MEASURE_GROUP, MEASURE_IDLE, 0));
        sim.asked(m::IDLE_EVENT);
    }
    for (i, p) in PAIRS.iter().enumerate() {
        let id = event_id(i);
        if id == MEASURE_EVENT_FIRST + i as u32 {
            let e = CString::new(p.event).unwrap_or_default();
            // SAFETY: the SDK's signatures, a NUL-terminated string; not maskable.
            unsafe {
                sim.called((lib.map)(handle, id, e.as_ptr()));
                sim.asked(p.event);
                sim.called((lib.group)(handle, MEASURE_GROUP, id, 0));
                sim.asked(p.event);
            }
        }
        sim.define(MEASURE_DEF + i as u32, p.read, p.unit);
    }
    // SAFETY: the SDK's signature.
    sim.called(unsafe { (lib.priority)(handle, MEASURE_GROUP, GROUP_PRIORITY_HIGHEST) });
    say(format!(
        "{} pairs on {aircraft:?}: about {} minutes, hands off the axes. Ctrl-C puts the pair in progress back and stops.",
        PAIRS.len(),
        PAIRS.len() * 10 / 60 + 1
    ));
    if lib.set_data.is_none() {
        say("this SimConnect has no SetDataOnSimObject: the readings aren't set directly".into());
    }
    // The names the sim refused, said here, not under the first pair.
    std::thread::sleep(Duration::from_millis(500));
    sim.drain(MEASURE_DEF);
    let unknown = sim.exceptions.take();
    if !unknown.is_empty() {
        say(format!(
            "refused by the sim (7: a name it doesn't know): {}",
            unknown.join(", ")
        ));
    }
    let mut summary: Vec<String> = Vec::new();
    for (i, p) in PAIRS.iter().enumerate() {
        if sim.stopped() {
            break;
        }
        if !only.is_empty() && !only.iter().any(|e| e == p.event) {
            continue;
        }
        let ids @ (id, def) = (event_id(i), MEASURE_DEF + i as u32);
        sim.ask(def, true);
        say(format!(
            "--- [{}/{}] {} -> {} ({})",
            i + 1,
            PAIRS.len(),
            p.event,
            p.read,
            p.unit
        ));
        let Some(before) = sim.at_rest(def) else {
            say(format!(
                "  no reading in 2 s (the sim's exceptions: {:?})",
                sim.exceptions.take()
            ));
            summary.push(format!(
                "{:>2}. {} -> {}: no reading",
                i + 1,
                p.event,
                p.read
            ));
            sim.ask(def, false);
            continue;
        };
        say(format!("  before: {before}"));
        let mut points: Vec<(i64, f64)> = Vec::new();
        let rested = Cell::new(true);
        // A panic in here still puts the pair back, below.
        let played = std::panic::catch_unwind(AssertUnwindSafe(|| {
            let mut now = before;
            for n in m::numbers(p.sends) {
                if sim.stopped() {
                    break;
                }
                // Known before it's sent: a panic meanwhile finds it.
                points.push((n, f64::NAN));
                sim.send(id, def, n);
                let held;
                (now, held) = sim.answer(def, now, m::grain(p));
                rested.set(rested.get() && held);
                if let Some(last) = points.last_mut() {
                    last.1 = now;
                }
                say(format!(
                    "  sent {n:>11} ({:#x}) -> read {now}{}",
                    m::as_data(n),
                    if held { "" } else { " (still moving)" }
                ));
            }
            if sim.stopped() {
                return "stopped before its end".to_string();
            }
            let verdict = match rested.get() {
                true => m::verdict(p.sends, before, &points),
                false => m::Verdict::Moving,
            };
            say(format!("  event: {}", m::words(&verdict)));
            let mut directs = Vec::new();
            if p.settable && lib.set_data.is_some() && rested.get() {
                for t in m::targets(&verdict, &points, now) {
                    if sim.stopped() {
                        break;
                    }
                    sim.set(def, t);
                    let reads = sim.every(def, Duration::from_secs(1));
                    let d = m::direct(t, &reads);
                    say(format!(
                        "  set directly {t} -> {:?} a second later: {d:?}",
                        reads.last()
                    ));
                    directs.push(d);
                }
            }
            if directs.is_empty() {
                m::words(&verdict)
            } else {
                format!("{}; set directly: {directs:?}", m::words(&verdict))
            }
        }));
        let (after, back) = sim.put_back(p, ids, before, &mut points, rested.get());
        sim.ask(def, false);
        let what = match played {
            Ok(what) => what,
            Err(panic) => {
                close();
                MEASURE_DONE.store(true, Ordering::SeqCst);
                std::panic::resume_unwind(panic);
            }
        };
        say(format!(
            "  put back: {} (now {after}, before {before})",
            if back { "yes" } else { "NOT BACK" }
        ));
        let (exceptions, refused) = (sim.exceptions.take(), sim.refused.take());
        if !exceptions.is_empty() {
            say(format!("  the sim's exceptions: {exceptions:?}"));
        }
        if !refused.is_empty() {
            say(format!("  calls refused: {refused:x?}"));
        }
        summary.push(format!(
            "{:>2}. {} -> {}: {what}{}",
            i + 1,
            p.event,
            p.read,
            if back { "" } else { "; NOT BACK" }
        ));
    }
    if sim.quit.get() {
        say("the sim closed: stopped".into());
    } else if sim.stopped() {
        say("stopped (Ctrl-C)".into());
    }
    say(format!("=== the summary, {aircraft:?}"));
    for line in &summary {
        say(line.clone());
    }
    close();
    MEASURE_DONE.store(true, Ordering::SeqCst);
}

/// `--radios <aircraft>` ([`crate::radios`]): the radio check played on the running sim, printed and logged. Run by hand, on the
/// ground (refused in the air unless `force`), the avionics on. What it moved is put back at its end, Ctrl-C included.
pub fn radios(needs: Option<PathBuf>, aircraft: &str, force: bool) {
    use crate::radios::{self as r, Do, EYES, PARTS, Part, READS};
    let mut log = Log::open();
    let mut say = |text: String| {
        println!("{text}");
        log.line(&format!("radios: {text}"));
    };
    let Some(found) = find_sim() else {
        say("no sim running: load a flight first".into());
        return;
    };
    let dlls = crate::dlls(found.exe.as_deref(), needs.as_deref());
    let Some(lib) = dlls.iter().find_map(|d| Library::load(d).ok()) else {
        say("SimConnect not loaded (--needs <SimConnect.dll>?)".into());
        return;
    };
    let Some(transmit) = lib.transmit else {
        say("this SimConnect has no SimConnect_TransmitClientEvent".into());
        return;
    };
    let mut handle: HANDLE = null_mut();
    // SAFETY: the SDK's signature; no window, no user message, no event.
    let hr = unsafe {
        (lib.open)(
            &mut handle,
            c"SideStick radios".as_ptr(),
            null_mut(),
            0,
            null_mut(),
            0,
        )
    };
    if hr < 0 || handle.is_null() {
        say(format!(
            "the sim refused the connection ({hr:#x}): still starting?"
        ));
        return;
    }
    let sim = Measure {
        lib: &lib,
        handle,
        transmit,
        quit: Cell::new(false),
        exceptions: RefCell::default(),
        asked: RefCell::default(),
        refused: RefCell::default(),
    };
    let (start, power) = sim.start();
    for line in power {
        say(format!("careful: {line}"));
    }
    if start.on_ground != Some(true) && !force {
        say("the plane isn't on the ground: nothing sent (--force goes on anyway)".into());
        // SAFETY: our handle, closed once.
        unsafe { (lib.close)(handle) };
        return;
    }
    // SAFETY: a handler that sets flags and, on a close, waits for ours.
    unsafe { windows_sys::Win32::System::Console::SetConsoleCtrlHandler(Some(measure_ctrl), 1) };
    let events = r::events();
    for (i, event) in events.iter().enumerate() {
        let (id, name) = (
            MEASURE_EVENT_FIRST + i as u32,
            CString::new(*event).unwrap_or_default(),
        );
        // SAFETY: the SDK's signatures, a NUL-terminated string; not maskable.
        unsafe {
            sim.called((lib.map)(handle, id, name.as_ptr()));
            sim.asked(event);
            sim.called((lib.group)(handle, MEASURE_GROUP, id, 0));
            sim.asked(event);
        }
    }
    // SAFETY: the SDK's signature.
    sim.called(unsafe { (lib.priority)(handle, MEASURE_GROUP, GROUP_PRIORITY_HIGHEST) });
    let def = |place: usize| MEASURE_DEF + place as u32;
    for (i, read) in READS.iter().enumerate() {
        sim.define(def(i), read.name, read.unit);
        sim.ask(def(i), true);
    }
    // Every value of every reading for a while, by its place.
    let look = |long: Duration| {
        let mut reads: Vec<Vec<f64>> = vec![Vec::new(); READS.len()];
        let from = Instant::now();
        while from.elapsed() < long && !sim.quit.get() {
            sim.pump_each(|d, v| {
                if let Some(list) = reads.get_mut(d.wrapping_sub(MEASURE_DEF) as usize) {
                    list.push(v);
                }
            });
            std::thread::sleep(Duration::from_millis(2));
        }
        reads
    };
    // The put-back's steps while the window closes: Windows leaves 5 s in all.
    let wait = || match MEASURE_CLOSING.load(Ordering::SeqCst) {
        true => Duration::from_millis(150),
        false => Duration::from_millis(900),
    };
    let play = |step: Do| match step {
        Do::Send(event, n) => {
            if let Some(i) = events.iter().position(|e| *e == event) {
                // What waits is from before.
                sim.send(MEASURE_EVENT_FIRST + i as u32, u32::MAX, n);
            }
        }
        Do::Set(place, v) => sim.set(def(place), v),
    };
    let last = |reads: &[Vec<f64>]| -> Vec<f64> {
        (reads.iter())
            .map(|l| l.last().copied().unwrap_or(f64::NAN))
            .collect()
    };
    let before = last(&look(Duration::from_secs(1)));
    say(format!(
        "the radios on {aircraft:?}: about 2 minutes, then a look at the cockpit. Hands off the radios. Ctrl-C puts them back and stops."
    ));
    for (read, v) in READS.iter().zip(&before) {
        say(format!("  {}: {v}", read.name));
    }
    let unknown = sim.exceptions.take();
    if !unknown.is_empty() {
        say(format!(
            "refused by the sim (7: a name it doesn't know): {}",
            unknown.join(", ")
        ));
    }
    let now = RefCell::new(before.clone());
    let part = |part: &Part, say: &mut dyn FnMut(String)| {
        say(format!("--- {}", part.title));
        for &step in part.steps {
            if sim.stopped() {
                return;
            }
            play(step);
            let reads = look(wait());
            let was = now.replace_with(|now| {
                (last(&reads).iter().zip(now.iter()))
                    .map(|(n, w)| if n.is_nan() { *w } else { *n })
                    .collect()
            });
            say(format!("  {}", r::words(step)));
            for &i in part.says {
                let read = READS[i].name;
                say(format!("      {read}: {}", r::moved(was[i], &reads[i])));
            }
            for e in sim.exceptions.take() {
                say(format!("      the sim's exception {e}"));
            }
        }
    };
    for p in PARTS {
        part(p, &mut say);
    }
    part(&EYES, &mut say);
    if !sim.stopped() {
        say(
            "Look at the radios and the transponder in the cockpit, note what differs, then press Enter here."
                .into(),
        );
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = std::io::stdin().read_line(&mut String::new());
            let _ = tx.send(());
        });
        while rx.try_recv().is_err() && !sim.stopped() {
            look(Duration::from_millis(100));
        }
    }
    say("--- put back".into());
    for (i, read) in READS.iter().enumerate() {
        let mut at = last(&look(Duration::from_millis(150)))[i];
        for way in r::ways_back(i, before[i]) {
            if r::is_back(read, at, before[i]) || sim.quit.get() {
                break;
            }
            play(way);
            at = last(&look(wait()))[i];
        }
        // Never read at the start: nothing to go back to.
        if !before[i].is_nan() {
            say(format!(
                "  {}: {}",
                read.name,
                match r::is_back(read, at, before[i]) {
                    true => "yes".into(),
                    false => format!("NOT BACK (now {at}, before {})", before[i]),
                }
            ));
        }
    }
    if sim.quit.get() {
        say("the sim closed: stopped".into());
    }
    // SAFETY: our handle, closed once.
    unsafe { (lib.close)(handle) };
    MEASURE_DONE.store(true, Ordering::SeqCst);
}

/// `--watch-lever <file>`: listens for `seconds`, **sends nothing**, while the user moves one lever: every engine reading
/// of the catalogue ([`crate::measure::watched`]), those of `tries` and every throttle command going by, each change a line of `file`
/// (milliseconds, what, its value). For finding which reading says the lever itself (the A320neo).
pub fn watch_lever(needs: Option<PathBuf>, file: &Path, seconds: u64, tries: &[(String, String)]) {
    let Some(found) = find_sim() else {
        println!("no sim running: load a flight first");
        return;
    };
    let dlls = crate::dlls(found.exe.as_deref(), needs.as_deref());
    let Some(lib) = dlls.iter().find_map(|d| Library::load(d).ok()) else {
        println!("SimConnect not loaded (--needs <SimConnect.dll>?)");
        return;
    };
    let mut out = match std::fs::File::create(file) {
        Ok(f) => std::io::BufWriter::new(f),
        Err(e) => {
            println!("can't write {}: {e}", file.display());
            return;
        }
    };
    let mut handle: HANDLE = null_mut();
    // SAFETY: the SDK's signature; no window, no user message, no event.
    let hr = unsafe {
        (lib.open)(
            &mut handle,
            c"SideStick lever watch".as_ptr(),
            null_mut(),
            0,
            null_mut(),
            0,
        )
    };
    if hr < 0 || handle.is_null() {
        println!("the sim refused the connection ({hr:#x}): still starting?");
        return;
    }
    let (mut reads, events) = crate::measure::watched();
    // The aircraft's own (`L:` names), which no list has.
    reads.extend_from_slice(tries);
    let packet = || {
        let mut id = 0u32;
        // SAFETY: the SDK's signature.
        unsafe { (lib.last_sent)(handle, &mut id) };
        id
    };
    let mut asked: Vec<(u32, &str)> = Vec::new();
    for (i, (name, unit)) in reads.iter().enumerate() {
        let def = MEASURE_DEF + i as u32;
        let (n, u) = (
            CString::new(name.as_str()).unwrap_or_default(),
            CString::new(unit.as_str()).unwrap_or_default(),
        );
        // SAFETY: the SDK's signatures, NUL-terminated strings; each change, every frame at most.
        unsafe {
            (lib.define)(
                handle,
                def,
                n.as_ptr(),
                u.as_ptr(),
                DATATYPE_FLOAT64,
                0.0,
                UNUSED,
            );
            asked.push((packet(), name));
            (lib.request)(
                handle,
                def,
                def,
                OBJECT_ID_USER,
                PERIOD_SIM_FRAME,
                FLAG_CHANGED,
                0,
                0,
                0,
            );
            asked.push((packet(), name));
        }
    }
    for (i, name) in events.iter().enumerate() {
        let id = MEASURE_EVENT_FIRST + i as u32;
        let n = CString::new(name.as_str()).unwrap_or_default();
        // SAFETY: the SDK's signatures; not maskable: the sim still gets each one.
        unsafe {
            (lib.map)(handle, id, n.as_ptr());
            asked.push((packet(), name));
            (lib.group)(handle, MEASURE_GROUP, id, 0);
            asked.push((packet(), name));
        }
    }
    // SAFETY: the SDK's signature.
    unsafe { (lib.priority)(handle, MEASURE_GROUP, GROUP_PRIORITY_HIGHEST) };
    println!(
        "listening for {seconds} s to {} readings and {} commands, nothing sent: move ONE lever, slowly, up and back, twice",
        reads.len(),
        events.len()
    );
    let (start, mut lines, mut quit) = (Instant::now(), 0usize, false);
    while !quit && start.elapsed() < Duration::from_secs(seconds) {
        loop {
            let mut data: *mut u8 = null_mut();
            let mut size = 0u32;
            // SAFETY: the SDK's signature; the pointer stays valid until the next call.
            let hr = unsafe { (lib.next)(handle, &mut data, &mut size) };
            if hr < 0 || data.is_null() || size < 12 {
                break;
            }
            // SAFETY: SimConnect's buffer of `size` bytes, read before the next call.
            let b = unsafe { std::slice::from_raw_parts(data, size as usize) };
            let ms = start.elapsed().as_millis();
            let at = |first: u32, offset: usize| {
                u32_at(b, offset).and_then(|id| id.checked_sub(first).map(|i| i as usize))
            };
            let line = match u32_at(b, 8) {
                Some(RECV_SIMOBJECT_DATA) => (at(MEASURE_DEF, 12).and_then(|i| reads.get(i)))
                    .zip(b.get(40..48).and_then(|s| s.try_into().ok()))
                    .map(|((name, _), v)| format!("{ms}\t{name}\t{}", f64::from_le_bytes(v))),
                Some(RECV_EXCEPTION) => {
                    let what = u32_at(b, 16).and_then(|p| asked.iter().find(|(id, _)| *id == p));
                    println!("refused ({:?}): {what:?}", u32_at(b, 12));
                    None
                }
                Some(RECV_QUIT) => {
                    quit = true;
                    None
                }
                // A command going by, the plain message or the later one with more numbers: the same three first.
                _ if u32_at(b, 12) == Some(MEASURE_GROUP) => (at(MEASURE_EVENT_FIRST, 16)
                    .and_then(|i| events.get(i)))
                .zip(u32_at(b, 20))
                .map(|(name, n)| format!("{ms}\tCOMMAND {name}\t{}", n as i32)),
                _ => None,
            };
            if let Some(line) = line {
                lines += 1;
                let _ = writeln!(out, "{line}");
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = out.flush();
    println!("done: {lines} changes in {}", file.display());
    // SAFETY: our handle, closed once.
    unsafe { (lib.close)(handle) };
}

/// `--write <name>[|<unit>] <number>` (repeatable): each name set directly, once, on the running sim, watched for 3 s, then
/// put back unless it went back by itself (an aircraft's knob takes a 1 and clears it). For an aircraft's own `L:` names
/// (the A320neo's autopilot), which no list has. The names of `tries` are read before and after each write: what
/// it moved. Ctrl-C puts back the one in progress. On the ground only, unless `force`.
pub fn write_names(
    needs: Option<PathBuf>,
    writes: &[(String, String, f64)],
    tries: &[(String, String)],
    force: bool,
) {
    use crate::measure as m;
    let mut log = Log::open();
    let mut say = |text: String| {
        println!("{text}");
        log.line(&format!("write: {text}"));
    };
    let Some(found) = find_sim() else {
        say("no sim running: load a flight first".into());
        return;
    };
    let dlls = crate::dlls(found.exe.as_deref(), needs.as_deref());
    let Some(lib) = dlls.iter().find_map(|d| Library::load(d).ok()) else {
        say("SimConnect not loaded (--needs <SimConnect.dll>?)".into());
        return;
    };
    let (Some(transmit), true) = (lib.transmit, lib.set_data.is_some()) else {
        say(format!("{} can't set a name", lib.path.display()));
        return;
    };
    let mut handle: HANDLE = null_mut();
    // SAFETY: the SDK's signature; no window, no user message, no event.
    let hr = unsafe {
        (lib.open)(
            &mut handle,
            c"SideStick write".as_ptr(),
            null_mut(),
            0,
            null_mut(),
            0,
        )
    };
    if hr < 0 || handle.is_null() {
        say(format!(
            "the sim refused the connection ({hr:#x}): still starting?"
        ));
        return;
    }
    let sim = Measure {
        lib: &lib,
        handle,
        transmit,
        quit: Cell::new(false),
        exceptions: RefCell::default(),
        asked: RefCell::default(),
        refused: RefCell::default(),
    };
    let on_ground = sim.once(MEASURE_START_DEF, "SIM ON GROUND", "bool");
    if on_ground != Some(1.0) && !force {
        say("the plane isn't on the ground: nothing written (--force goes on anyway)".into());
        // SAFETY: our handle, closed once.
        unsafe { (lib.close)(handle) };
        return;
    }
    // SAFETY: a handler that sets flags and, on a close, waits for ours.
    unsafe { windows_sys::Win32::System::Console::SetConsoleCtrlHandler(Some(measure_ctrl), 1) };
    // The names beside, each asked once more at each look (a definition of its own every time: the sim refuses one twice).
    let mut next = MEASURE_DEF + writes.len() as u32;
    let mut look = |when: &str, say: &mut dyn FnMut(String)| {
        for (name, unit) in tries {
            let now = sim.once(next, name, unit);
            next += 1;
            say(format!("  {when}: {name} = {now:?}"));
        }
    };
    for (i, (name, unit, value)) in writes.iter().enumerate() {
        if sim.stopped() {
            break;
        }
        let def = MEASURE_DEF + i as u32;
        say(format!("--- {name} ({unit}): writing {value}"));
        sim.define(def, name, unit);
        sim.ask(def, true);
        let Some(before) = sim.at_rest(def) else {
            say(format!(
                "  not read, nothing written (the sim's exceptions: {:?})",
                sim.exceptions.take()
            ));
            sim.ask(def, false);
            continue;
        };
        say(format!("  before: {before}"));
        look("before", &mut say);
        // The looks above took the frames waiting: only this name's from here.
        sim.set(def, *value);
        let start = Instant::now();
        let mut reads = Vec::new();
        while start.elapsed() < Duration::from_secs(3) && !sim.stopped() {
            sim.pump(def, start, &mut reads);
            std::thread::sleep(Duration::from_millis(2));
        }
        for (at, v) in m::changes(&reads) {
            say(format!("  {:>5} ms: {v}", at.as_millis()));
        }
        let values: Vec<f64> = reads.iter().map(|(_, v)| *v).collect();
        let last = values.last().copied().unwrap_or(f64::NAN);
        say(format!("  {}", m::written(before, *value, &values)));
        look("after", &mut say);
        let same = |v: f64| (v - before).abs() <= 1e-6 * before.abs().max(1.0);
        if !same(last) {
            sim.set(def, before);
            let now = sim.every(def, Duration::from_millis(500));
            let now = now.last().copied().unwrap_or(f64::NAN);
            say(format!(
                "  put back: {} (now {now}, before {before})",
                if same(now) { "yes" } else { "NOT BACK" }
            ));
        }
        sim.ask(def, false);
        let (exceptions, refused) = (sim.exceptions.take(), sim.refused.take());
        if !exceptions.is_empty() || !refused.is_empty() {
            say(format!(
                "  the sim's exceptions: {exceptions:?}, calls refused: {refused:x?}"
            ));
        }
    }
    say(if sim.stopped() { "stopped" } else { "done" }.into());
    // SAFETY: our handle, closed once.
    unsafe { (lib.close)(handle) };
    MEASURE_DONE.store(true, Ordering::SeqCst);
}

/// Cuts every throttle when dropped, whatever ends the run (its end, a stop, a panic).
struct CutThrottles<'a, 'b>(&'a Measure<'b>);

impl Drop for CutThrottles<'_, '_> {
    fn drop(&mut self) {
        self.0.send(MEASURE_IDLE, MEASURE_DEF, 0);
    }
}

/// `--gentle`: the throttles, 30 % of their range at most, engines running: which engines and levers
/// each one moves, and whether its 0 % is idle or the reverse ([`crate::measure::GENTLE`]). Every number held 2 s, each
/// throttle cut after its turn (the sim's F1). Refused in the air or with the parking brake released, always; stopped, the
/// throttles cut, as soon as the plane moves or a lever reads past 40 %. `tries`: the aircraft's own names read beside.
pub fn gentle(needs: Option<PathBuf>, tries: &[(String, String)], only: &[String]) {
    use crate::measure as m;
    let events: Vec<_> = (m::GENTLE.into_iter())
        .filter(|(e, ..)| only.is_empty() || only.iter().any(|o| o == e))
        .collect();
    let mut log = Log::open();
    let mut say = |text: String| {
        println!("{text}");
        log.line(&format!("gentle: {text}"));
    };
    let Some(found) = find_sim() else {
        say("no sim running: load a flight first".into());
        return;
    };
    let dlls = crate::dlls(found.exe.as_deref(), needs.as_deref());
    let Some(lib) = dlls.iter().find_map(|d| Library::load(d).ok()) else {
        say("SimConnect not loaded (--needs <SimConnect.dll>?)".into());
        return;
    };
    let Some(transmit) = lib.transmit else {
        say(format!("{} can't send", lib.path.display()));
        return;
    };
    let mut handle: HANDLE = null_mut();
    // SAFETY: the SDK's signature; no window, no user message, no event.
    let hr = unsafe {
        (lib.open)(
            &mut handle,
            c"SideStick gentle".as_ptr(),
            null_mut(),
            0,
            null_mut(),
            0,
        )
    };
    if hr < 0 || handle.is_null() {
        say(format!(
            "the sim refused the connection ({hr:#x}): still starting?"
        ));
        return;
    }
    let sim = Measure {
        lib: &lib,
        handle,
        transmit,
        quit: Cell::new(false),
        exceptions: RefCell::default(),
        asked: RefCell::default(),
        refused: RefCell::default(),
    };
    let on_ground = sim.once(MEASURE_START_DEF, "SIM ON GROUND", "bool");
    let parked = sim.once(MEASURE_START_DEF + 1, "BRAKE PARKING POSITION", "bool");
    if on_ground != Some(1.0) || parked != Some(1.0) {
        say(format!(
            "nothing sent: it takes a plane on the ground ({on_ground:?}), its parking brake set ({parked:?})"
        ));
        // SAFETY: our handle, closed once.
        unsafe { (lib.close)(handle) };
        return;
    }
    // SAFETY: a handler that sets flags and, on a close, waits for ours.
    unsafe { windows_sys::Win32::System::Console::SetConsoleCtrlHandler(Some(measure_ctrl), 1) };
    // The levers first, then the speed: what stops the run.
    let own = [
        ("GENERAL ENG THROTTLE LEVER POSITION:1", "percent"),
        ("GENERAL ENG THROTTLE LEVER POSITION:2", "percent"),
        ("GROUND VELOCITY", "knots"),
        ("TURB ENG N1:1", "percent"),
        ("TURB ENG N1:2", "percent"),
    ];
    let mut names: Vec<(String, String)> = own.map(|(n, u)| (n.into(), u.into())).to_vec();
    names.extend_from_slice(tries);
    for (i, (name, unit)) in names.iter().enumerate() {
        sim.define(MEASURE_DEF + i as u32, name, unit);
        sim.ask(MEASURE_DEF + i as u32, true);
    }
    let map = |id: u32, event: &str| {
        let e = CString::new(event).unwrap_or_default();
        // SAFETY: the SDK's signatures, a NUL-terminated string; not maskable.
        unsafe {
            sim.called((lib.map)(handle, id, e.as_ptr()));
            sim.asked(event);
            sim.called((lib.group)(handle, MEASURE_GROUP, id, 0));
            sim.asked(event);
        }
    };
    map(MEASURE_IDLE, m::IDLE_EVENT);
    for (i, (e, ..)) in events.iter().enumerate() {
        map(MEASURE_EVENT_FIRST + i as u32, e);
    }
    // SAFETY: the SDK's signature.
    sim.called(unsafe { (lib.priority)(handle, MEASURE_GROUP, GROUP_PRIORITY_HIGHEST) });

    let now = RefCell::new(vec![f64::NAN; names.len()]);
    // Every reading waiting, into its place.
    let read = || {
        let mut n = now.borrow_mut();
        sim.pump_each(|def, v| {
            let i = def.checked_sub(MEASURE_DEF).map(|i| i as usize);
            if let Some(slot) = i.and_then(|i| n.get_mut(i)) {
                *slot = v;
            }
        });
    };
    // Watches for `long`; why to stop, if anything says so.
    let watch = |long: Duration| -> Option<String> {
        let start = Instant::now();
        while start.elapsed() < long {
            read();
            let n = now.borrow();
            if let Some(why) = m::gentle_stop(n[2], &n[..2]) {
                return Some(why);
            }
            if sim.stopped() {
                return Some("stopped".into());
            }
            drop(n);
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    };
    let shown = || -> String {
        (names.iter().zip(now.borrow().iter()))
            .map(|((n, _), v)| format!("{n} {v:.2}"))
            .collect::<Vec<_>>()
            .join(" | ")
    };
    // The first answers take a few frames: nothing is sent before the speed and both levers are read.
    let start = Instant::now();
    while now.borrow()[..3].iter().any(|v| v.is_nan()) && start.elapsed() < Duration::from_secs(3) {
        read();
        std::thread::sleep(Duration::from_millis(5));
    }
    {
        let _cut = CutThrottles(&sim);
        let mut why = watch(Duration::from_secs(1));
        say(format!("before: {}", shown()));
        'run: for (i, &one) in events.iter().enumerate() {
            if why.is_some() {
                break;
            }
            say(format!("--- {}", one.0));
            for percent in m::GENTLE_PERCENT {
                sim.send(
                    MEASURE_EVENT_FIRST + i as u32,
                    MEASURE_DEF,
                    m::throttle_percent(one, percent),
                );
                why = watch(Duration::from_secs(2));
                say(format!("  {percent:>2} % sent: {}", shown()));
                if why.is_some() {
                    break 'run;
                }
            }
            sim.send(MEASURE_IDLE, MEASURE_DEF, 0);
            why = watch(Duration::from_secs(3));
            say(format!("  cut: {}", shown()));
        }
        if let Some(why) = why {
            say(format!("stopped, the throttles cut: {why}"));
        }
    }
    watch(Duration::from_secs(1));
    say(format!("after: {}", shown()));
    let (exceptions, refused) = (sim.exceptions.take(), sim.refused.take());
    if !exceptions.is_empty() || !refused.is_empty() {
        say(format!(
            "the sim's exceptions: {exceptions:?}, calls refused: {refused:x?}"
        ));
    }
    // SAFETY: our handle, closed once.
    unsafe { (lib.close)(handle) };
    MEASURE_DONE.store(true, Ordering::SeqCst);
}
