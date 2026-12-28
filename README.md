# SideStick's MSFS add-on

It connects [SideStick](https://github.com/sidestick-gremlin/sidestick), a joystick remapper for Windows, to Microsoft Flight Simulator. SideStick
learns what your aircraft does (the gear, the flaps, the autopilot…) and sends it your controls.

**You don't need anything from here to use it.** In SideStick: **Settings** › **Add-ons** › **Add**.

- How to use it: [SideStick's guide](https://sidestick.ktall.org/guide/msfs.html).
- A problem, an idea: [SideStick's issues](https://github.com/sidestick-gremlin/sidestick/issues), for the add-ons too.
- What changed: [CHANGELOG.md](CHANGELOG.md).

Checked on MSFS 2020. MSFS 2024 should work the same, not checked yet.

## Building it

On Windows, with Rust stable:

```
cargo build --release
cargo test
```

The add-on is `target\release\msfs-telemetry.exe`, `addon.toml` and `catalogue.toml`, together in a folder of
`%APPDATA%\SideStick\addons`. SideStick starts it, talks to it on its standard input and output and stops it. The tools to check the sim
by hand are in [docs/COMMANDS.md](docs/COMMANDS.md). The design notes are in
[SideStick's docs](https://github.com/sidestick-gremlin/sidestick/tree/main/docs): that's where a name like IDEAS.md or K11 in the code leads.

## License

GPL-3.0 ([LICENSE](LICENSE)), with an additional permission to use it with Microsoft's SimConnect library:
[SIMCONNECT-PERMISSION.txt](SIMCONNECT-PERMISSION.txt). SimConnect itself isn't in here nor in the zip: the add-on loads the one that came with
your sim. SideStick isn't affiliated with Microsoft.
