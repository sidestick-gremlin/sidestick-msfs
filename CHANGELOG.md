# What's new in the MSFS add-on

Each version in a few lines. SideStick's own changes are in its change log.

## MSFS add-on 0.9.1 (not released yet)

**The first public version**, for SideStick 0.9 and later. With SideStick 0.9.2, there's nothing to download by hand: switch off, then
Settings › Add-ons › **Add**. Before that, download the zip, don't unzip it: switch off, then Settings › Add-ons › **Add from a zip…** and
pick it. What the add-on does and how to use it is in SideStick's guide, "Microsoft Flight Simulator".

### Known bugs and limits

- **Unbind an axis in the sim before SideStick drives it**: when it's also bound there, the sim's binding wins.
- **The A320neo's autopilot ignores the sim's own heading, altitude and speed**, so setting them does nothing there.
- **Brakes at 60 % is 60 % of the pedal**, not of the braking: the sim makes a curve of it.
- **MSFS 2024**: the add-on looks for it and should work the same, but nobody has checked it yet: everything was checked on 2020. If you have it, tell us
  how it goes.

### Its log

The add-on writes what the sim tells it and what it sends: `msfs.log` and `msfs-before.log`, the last two runs, in
`%APPDATA%\SideStick\logs`. The name of your Windows folder is left out. They stay on your PC unless you send them to us.
