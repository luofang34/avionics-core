# avionics-core

The shared core of simulated avionics, in Rust: what several flight decks have in common. Each deck
takes these crates at one revision and keeps its own pages, words and installation in its own repository:

- [Sim3X](https://github.com/luofang34/Sim3X): a touch display for a light single
- [Sim1000](https://github.com/SokolySystems/Sim1000): two displays with softkeys
- [Sim5000](https://github.com/luofang34/Sim5000): an integrated deck for a business jet

**In development, and for simulation only.** It is not approved for flight, navigation or training credit,
and must not be used for them. The flight plan, the autopilot, the radios, the alerts and the maps still
live in Sim3X and come over one by one.

| Path | What it is |
|---|---|
| `crates/avionics-base` | Places and courses, calendar, sun, Morse code, time, the readings of the units, lists and names of a fixed greatest size; navigation data and the legs of a flight plan |
| `crates/avionics-plan` | The flight plan: its two ends, its procedures and its legs in the order they are flown, with courses and distances |
| `crates/avionics-scales` | Marks on the scales of the flight instruments, the tables they come from, and the figures that roll in a counter |
| `crates/glass-instruments` | Parts of the flight instruments that decks share: ticks, rolling figures, tapes, the compass card and the turn, the cross over a lost value |
| `crates/avionics-systems` | What the avionics work out beside the flight plan and the autopilot: timers, the time in flight, and the keys below a display |
| `crates/cockpit-link` | The messages between a display unit and its screen in the cockpit of a simulator, as bytes |
| `crates/sim-glass` | Touch display units: lettering, widgets, gestures and map windows, drawn as Indicate scenes |
| `adapters/sim-glass-view` | A display unit's frame on the GPU |
| `adapters/sim-glass-maps` | Its maps, drawn by the map engine |
| `adapters/sim-glass-screen` | What a unit has on a screen that a host shows from memory: the picture of its frame as it is now, or nothing |
| `adapters/sim-glass-link` | A panel shown and worked on other devices of the same network |
| `adapters/avionics-simulate` | What the sensors of the simulator's aircraft measure, as the messages that a deck reads; the receivers and the transponder that a deck brings along |
| `adapters/avionics-record` | Writes down what a deck is given and what it answers, and flies it again to find the first difference |
| `adapters/cockpit-xplane` | What a plugin of X-Plane has to know to show a deck in the 3D cockpit: its keys, its screens and the deck's settings |
| `adapters/cockpit-xplane-plugin` | That plugin, for Windows and behind the feature `plugin`. One of the few places with unsafe code, on which nothing may depend |
| `adapters/glass-shared` | Textures that a frame is drawn into and another program on the same computer can open. For Windows and Vulkan, with unsafe code in named files, and nothing here may depend on it |
| `adapters/cockpit-screen` | Both ends of the way between a display unit and its screen in the cockpit: pictures one way, hands the other |
| `adapters/avionics-xplane` | Readings of an aircraft that X-Plane flies on the same computer; when a deck asks, it writes the frequencies of its radios and the code and mode of its transponder, runs the command to identify, and nothing else |
| `tools/source-rules` | Refuses files, names and code that do not belong in a repository of ours |
| `tools/frame-picture` | Draws frames that a deck has written into PNG files; it refuses a frame with a map |
| `tools/no-allocator` | Builds only when no core crate allocates |
| `tools/rows` | Joins the requirement tables of a deck with the tests that ran |

The core crates are to work without an operating system, a clock or a memory allocator; time, inputs and
random seeds come from the host, so that the same inputs always give the same flight.
`avionics-base`, `avionics-plan`, `avionics-scales`, `avionics-systems` and `cockpit-link` need neither an
operating system nor an allocator, and `tools/no-allocator` holds that.

## Working on it

`scripts/ci.sh` runs every check; it needs `cargo-nextest`. On GitHub it runs with `--without-slow-maps`: most
tests of `sim-glass-maps` that draw are left out there, since they take over an hour on a processor in place of a
graphics card. Run them all on your own computer.

`scripts/check-boundaries.sh` says which crate may build on which; a new one gets its line there. No crate here
names a deck, and `scripts/check-names.sh` refuses it.

`scripts/check-source.sh` refuses pictures, documents, names of other makers and files without their licence
line. It also requires that the workspace forbids unsafe code and that every crate keeps its lints: code that
needs `unsafe` belongs in an adapter outside this repository. It cannot see sentences copied from a manual.
`scripts/rows.sh` checks the requirements of a deck that lies beside this repository.
`frame-picture` draws a deck's frames from outside the deck, so that the deck does not build what draws:
`cargo run --locked -p frame-picture -- --size 1920x1200 --out page.png page.frame`, where the frame is
`postcard::to_stdvec(&UnitFrame)` of the same revision.

The simulator, the map engine and their siblings are pinned in `Cargo.toml` at the revisions the simulator
itself pins, so a deck uses those too.

To work on the core and a deck together, name the checkout in the deck's `.cargo/config.toml`, in a copy
that git ignores:

```toml
[patch."https://github.com/luofang34/avionics-core"]
sim-glass = { path = "../avionics-core/crates/sim-glass" }
```

The path counts from the folder of the deck. List every crate that the deck takes from here: one that comes
by path brings those it builds on by path as well, and a crate that is not listed would be there twice.

## Licence

Copyright (C) 2026 Fang Luo. AGPL-3.0-or-later, see [LICENSE](LICENSE). It comes without any warranty.
The B612 letters in `crates/sim-glass/assets/faces` are under the SIL Open Font License beside them.
