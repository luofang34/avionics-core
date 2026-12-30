# avionics-core

The shared core of simulated avionics, in Rust: what several flight decks have in common. Each deck
takes these crates at one revision and keeps its own pages, words and installation in its own repository:

- [Sim3X](https://github.com/luofang34/Sim3X): a touch display for a light single
- [Sim1000](https://github.com/SokolySystems/Sim1000): two displays with softkeys
- [Sim5000](https://github.com/luofang34/Sim5000): an integrated deck for a business jet

**In development, and for simulation only.** It is not approved for flight, navigation or training credit,
and must not be used for them. The flight plan, the radios, the alerts and the maps still live in Sim3X
and come over one by one.

| Path | What it is |
|---|---|
| `crates/avionics-afcs` | The autopilot with its flight director, the envelope protection and the yaw damper: what it reads, its keys, what it asks of the servos and what is shown of it, and how one aircraft differs from another |
| `crates/avionics-base` | Places and courses, calendar, sun, Morse code, time, the readings of the units, lists and names of a fixed greatest size; navigation data and the legs of a flight plan |
| `crates/avionics-plan` | The flight plan: its two ends, its procedures and its legs in the order they are flown, with courses and distances |
| `crates/avionics-scales` | Marks on the scales of the flight instruments, the tables they come from, and the figures that roll in a counter |
| `crates/glass-instruments` | Parts of the flight instruments that decks share: ticks, rolling figures, tapes, the compass card and the turn, the cross over a lost value |
| `crates/avionics-servos` | The servos of an autopilot for a simulator that does not fly an attitude by itself: what the autopilot asks of them, flown with the ailerons, the elevator and its trim by the gains of the aircraft, and the push of the envelope protection |
| `crates/avionics-systems` | What the avionics work out beside the flight plan and the autopilot: timers, the time in flight, the keys below a display, the lamps on a unit and how light it is, and what the crew selects to fly by |
| `crates/cockpit-link` | The messages between a display unit and its screen in the cockpit of a simulator, as bytes; the names of the keys and knobs of a cockpit |
| `crates/sim-glass` | Touch display units: lettering, widgets, gestures and map windows, drawn as Indicate scenes |
| `adapters/sim-glass-view` | A display unit's frame on the GPU |
| `adapters/sim-glass-maps` | Its maps, drawn by the map engine; those of open data also as pictures in memory, for a cockpit |
| `adapters/sim-glass-screen` | What a unit has on a screen that a host shows from memory: the picture of its frame as it is now, or nothing |
| `adapters/glass-pairing` | The code that a deck shows, and the devices that have given it and may work the deck |
| `adapters/sim-glass-link` | A panel shown and worked on other devices of the same network |
| `adapters/avionics-screens` | The displays of a deck on the screens of the cockpit that the simulator draws, on the graphics card from beginning to end |
| `adapters/avionics-simulate` | What the sensors of the simulator's aircraft measure, as the messages that a deck reads; the receivers and the transponder that a deck brings along; its keys, knobs and lamps in the cockpit, and the hands on them; what its autopilot asks of the servos |
| `adapters/avionics-variation` | How far magnetic north lies from true north at any place, by the published model of the field; one date for everything in a cockpit |
| `adapters/avionics-navpacks` | Airports, runways, radio frequencies, navaids and fixes from the packs of a flight bag, and terminal procedures from the text file they are published in, as the avionics ask for them |
| `adapters/avionics-navfiles` | Finds those packs in the folders of a computer, by the cycle that is in force, and opens them as one database |
| `adapters/avionics-memory` | What a unit remembers without power, in a file: never half written, a damaged one put aside, each entry that cannot be read lost alone and named |
| `adapters/avionics-record` | Writes down what a deck is given and what it answers, and flies it again to find the first difference |
| `adapters/cockpit-xplane` | What a plugin of X-Plane has to know to show a deck in the 3D cockpit: its keys, its screens and the deck's settings |
| `adapters/cockpit-xplane-plugin` | That plugin, for Windows and behind the feature `plugin`. One of the few places with unsafe code, on which nothing may depend |
| `adapters/glass-shared` | Textures that a frame is drawn into and another program on the same computer can open. For Windows and Vulkan, with unsafe code in named files, and nothing here may depend on it |
| `adapters/cockpit-screen` | Both ends of the way between a display unit and its screen in the cockpit: pictures one way, hands the other |
| `adapters/cockpit-page` | The displays of a deck on a page in a browser that has given the code of the deck, and the hands on it |
| `adapters/avionics-xplane` | Readings of an aircraft that X-Plane flies on the same computer; when a deck asks, it writes the frequencies of its radios and how loud they are heard, and the code and mode of its transponder, runs the command to identify, moves the servos of its autopilot for as long as one asks for it, and nothing else |
| `adapters/avionics-msfs` | Readings of an aircraft that Microsoft Flight Simulator flies on the same computer, and the connection with it: its own protocol in bytes, without its library |
| `tools/source-rules` | Refuses files, names and code that do not belong in a repository of ours |
| `tools/frame-picture` | Draws frames that a deck has written into PNG files; it refuses a frame with a map |
| `tools/no-allocator` | Builds only when no core crate allocates |
| `tools/rows` | Joins the requirement tables of a deck with the tests that ran |

The core crates are to work without an operating system, a clock or a memory allocator; time, inputs and
random seeds come from the host, so that the same inputs always give the same flight.
`avionics-afcs`, `avionics-base`, `avionics-plan`, `avionics-scales`, `avionics-servos`, `avionics-systems` and
`cockpit-link` need neither an operating system nor an allocator, and `tools/no-allocator` holds that.

## Maps of open data

`OpenGround` and `OpenMapCamera` in `sim-glass-maps` give a deck pictures with a map from above below its symbols.
A deck that uses them has to know, and to tell whoever flies it:

- **Tiles come from two public servers while flying:** heights from `s3.amazonaws.com/elevation-tiles-prod`, all else
  from `tiles.openfreemap.org`. No other server is asked. No position is sent, but the address of a tile tells the
  server which region is looked at. The requests name the map engine and nothing of the user.
- **A deck needs an option that turns it off.** `OpenGround::none` asks nobody, and leaves the ground black.
- **Tests must never ask those servers.** In a build of `sim-glass-maps` for its own tests, `OpenTiles` has no
  loader for the network, only one that panics when it is asked. Four older tests that do ask public servers are off.
  None of that reaches the tests of a deck, where `OpenTiles::from_public_servers` asks as in a flight. A deck has to
  hold to it by itself: its tests use `OpenTiles::from_memory` with tiles of their own, or `OpenGround::none`.
- `TileCache` keeps the tiles in a folder, up to the limit that the deck sets.
- **Without a network** the ground is in the one colour that the style has for it where no tile is in memory or in the
  folder, and the map says `Lacking`. The engine asks again after a pause that grows from 1 to 30 seconds, and to 5
  minutes for a tile that a server refuses for good.
- **`Whole` means that nothing is open and nothing failed.** A tile that a server says it does not have counts as empty.
- **Ground that the graphics card cannot draw is left out,** and the symbols stay. But if memory runs out on the card,
  the graphics library can give up the whole device. Then no picture comes at all, and the deck has to begin anew with
  another device.
- **Not for a flight with the public servers yet.** The map engine leaves a server alone that answers 429 or 503. After
  any other failure (500, no answer, no connection) each tile asks again by itself, together several times a second for
  one large map. That has to be held back for the whole server first.
- **What is kept in the folder is not renewed.** A map can be as old as the folder. That is harmless for weeks, but not
  for years: a limit of age is still to come, and until then a deck empties the folder now and then.
- **The credit is part of the licence.** The camera draws `© OpenMapTiles © OpenStreetMap contributors` in the corner of
  the map that the deck names, and shows no ground where there is no room for it. The page a deck begins with shows
  all of `OpenGround::credits` for at least five seconds, and its README has the list below.
- Terms of use: [OpenFreeMap](https://openfreemap.org/tos/),
  [OpenStreetMap](https://www.openstreetmap.org/copyright), [OpenMapTiles](https://openmaptiles.org/),
  [terrain tiles](https://registry.opendata.aws/terrain-tiles/).

Water, roads, borders, towns and airports: © OpenStreetMap contributors, under the
[Open Database License](https://opendatacommons.org/licenses/odbl/). Tiles: © OpenMapTiles, served by OpenFreeMap.
Letters of the names: Noto Sans, © The Noto Project Authors, under the
[SIL Open Font License 1.1](https://openfontlicense.org/). The tile server sends them, and
[says so](https://github.com/hyperknot/openfreemap/blob/main/LICENSE.md). Whoever hands on copies of them, such as a
folder of tiles, adds that notice and the licence.
Terrain tiles: Mapzen, from these sources:

- ArcticDEM terrain data DEM(s) were created from DigitalGlobe, Inc., imagery and funded under National Science
  Foundation awards 1043681, 1559691, and 1542736;
- Australia terrain data © Commonwealth of Australia (Geoscience Australia) 2017;
- Austria terrain data © offene Daten Österreichs – Digitales Geländemodell (DGM) Österreich;
- Canada terrain data contains information licensed under the Open Government Licence – Canada;
- Europe terrain data produced using Copernicus data and information funded by the European Union - EU-DEM layers;
- Global ETOPO1 terrain data U.S. National Oceanic and Atmospheric Administration
- Mexico terrain data source: INEGI, Continental relief, 2016;
- New Zealand terrain data Copyright 2011 Crown copyright (c) Land Information New Zealand and the New Zealand
  Government (All rights reserved);
- Norway terrain data © Kartverket;
- United Kingdom terrain data © Environment Agency copyright and/or database right 2015. All rights reserved;
- United States 3DEP (formerly NED) and global GMTED2010 and SRTM terrain data courtesy of the U.S. Geological Survey.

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

To show that a change draws nothing else, compare the frame files and not the pictures. Without a graphics card
Mesa draws on the processor, and processors of different makes give pictures of the same frame that differ here
and there by one step of 255. Two runs on GitHub can meet either make.

The simulator and its siblings are pinned in `Cargo.toml` at the revisions the simulator itself pins, so a
deck uses those too. The map engine comes from `sim_maplibre::maplibre`: nobody here or in a deck names a
revision of it.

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
`sim-glass-maps` builds `sim-maplibre` of the simulator, which contains two shader files under the MPL-2.0:
`tools.wgsl` and `earth.wgsl`. They keep that licence.
