// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! A stand-in for X-Plane: its UDP interface, as X-Plane 12.4.4 was seen to behave, with a
//! simple aircraft in it.

mod change;
mod servos;

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::CStr;
use std::io::{Error, ErrorKind};
use std::net::{SocketAddr, UdpSocket};
use std::time::Duration;

use self::change::Change;
use crate::datarefs::powerplant::Gauge;
use crate::datarefs::{self, Part, Radio};

/// Far longer than a datagram takes on this computer.
const PATIENCE: Duration = Duration::from_secs(10);
/// What it sends itself, behind what others have sent.
const LAST: &[u8] = b"LAST\0";

/// Knots of airspeed it keeps, indicated and true.
const IAS_KT: f64 = 100.0;
const TAS_KT: f64 = 105.0;
const VARIATION_DEG: f64 = -11.0;
/// It flies level with the nose this far up, degrees.
const LEVEL_DEG: f64 = 2.0;
const FEET_PER_S2: f64 = 32.174;
const FEET_PER_NM: f64 = 6_076.12;
const FEET_PER_M: f64 = 1.0 / 0.3048;

/// The frequencies of its radios: in use and waiting, in the units of X-Plane.
const RADIOS: [(Radio, usize, [f32; 2]); 4] = [
    (Radio::Com, 0, [118_005.0, 121_500.0]),
    (Radio::Com, 1, [124_350.0, 119_100.0]),
    (Radio::Nav, 0, [11_395.0, 11_230.0]),
    (Radio::Nav, 1, [10_995.0, 11_170.0]),
];

/// Its engine in cruise, its tanks and its batteries, in the units of X-Plane. The aircraft has
/// gauges in Fahrenheit.
const POWERPLANT: [(&str, f32); 14] = [
    ("engine/indicators/engine_speed_rpm[0]", 2_300.0),
    ("engine/indicators/MPR_in_hg[0]", 23.0),
    ("engine/indicators/fuel_flow_kg_sec[0]", 0.007),
    ("engine/indicators/fuel_pressure_psi[0]", 25.0),
    ("engine/indicators/oil_pressure_psi[0]", 72.0),
    ("engine/indicators/oil_temperature_deg_C[0]", 180.0),
    ("fuel/fuel_quantity[0]", 49.0),
    ("fuel/fuel_quantity[1]", 53.0),
    ("fuel/fuel_temp_at_fuel_tank[0]", 12.0),
    ("fuel/fuel_temp_at_fuel_tank[1]", 12.0),
    ("electrical/battery_voltage_indicated_volts[0]", 28.0),
    ("electrical/battery_voltage_indicated_volts[1]", 27.5),
    ("electrical/battery_amps[0]", 2.0),
    ("electrical/battery_amps[1]", 0.5),
];
/// The temperatures of its four cylinders: exhaust and head.
const CYLINDERS: [[f32; 2]; 4] = [
    [735.0, 180.0],
    [748.0, 188.0],
    [741.0, 192.0],
    [729.0, 183.0],
];

/// Why the stand-in cannot go on.
#[derive(Debug, thiserror::Error)]
pub enum StandInError {
    /// Its sockets on this computer do not work.
    #[error("the stand-in for X-Plane cannot send or receive")]
    Socket(#[from] Error),
    /// It was sent something that X-Plane would not take for a request.
    #[error("a datagram of {length} bytes is no request for a dataref")]
    NoRequest {
        /// Its length.
        length: usize,
    },
    /// Somebody writes what no deck is to write, or runs such a command.
    #[error("{path} is not to be written")]
    NotWritten {
        /// The dataref, or the command.
        path: String,
    },
}

/// A stand-in for X-Plane, with an aircraft in it that keeps its pitch and its bank unless its servos
/// are held, over a windless country at sea level's pressure. Two radios of each kind, a transponder,
/// two buses, an engine with four cylinders, two tanks and two batteries work, and the autopilot has
/// power.
///
/// It does nothing by itself: a test lets it fly, take what it was asked for, and send. So a
/// test does not hang on the clock of the computer.
///
/// ```
/// use std::time::Instant;
/// use avionics_xplane::{Installation, Simulation, StandIn, XPlane};
///
/// # fn listen(fitted: Installation) -> Result<(), Box<dyn std::error::Error>> {
/// let mut stand_in = StandIn::start()?;
/// let mut xplane = XPlane::open(stand_in.address(), fitted)?;
/// let mut heard = Simulation::Silent;
/// for _ in 0..400 {
///     stand_in.fly(0.02);
///     stand_in.take()?;
///     stand_in.send()?;
///     heard = xplane.turn_blocking(Instant::now())?.simulation;
/// }
/// assert_eq!(heard, Simulation::Flies);
/// # Ok(())
/// # }
/// ```
#[derive(Debug)]
pub struct StandIn {
    /// Those that are not named X-Plane does not have; it sends them as zero.
    datarefs: BTreeMap<String, f32>,
    /// It listens here, and answers from another port.
    listens: UdpSocket,
    address: SocketAddr,
    answers: UdpSocket,
    /// The datarefs that were asked for by number, and by whom.
    asked: BTreeMap<u32, String>,
    from: Option<SocketAddr>,
    /// What was written to it, in the order in which it came.
    pub written: Vec<(String, f32)>,
    /// The commands it was to run, in the order in which they came. They change nothing in it.
    pub commands: Vec<String>,
    /// The datarefs that this X-Plane does not have. What is written to one is
    /// [told](Self::written) here and changes nothing.
    pub lacks: BTreeSet<String>,
    /// Requests it is still to lose.
    pub loses: usize,
    /// How long the flight has lasted, seconds.
    pub clock_s: f64,
    /// Altitude, feet.
    pub altitude_ft: f64,
    latitude_deg: f64,
    longitude_deg: f64,
    /// True heading, degrees.
    pub heading_deg: f64,
    /// Bank, degrees, to the right. It turns by it.
    pub roll_deg: f64,
    /// Pitch, degrees. With 2 degrees it flies level.
    pub pitch_deg: f64,
    /// What its two buses have.
    pub volts: [f64; 2],
    /// Its rate of turn, degrees per second.
    turn: f64,
    /// How fast its servos roll and pitch it, degrees per second.
    rates: [f64; 2],
    /// Its speed to the east, up and to the south, metres a second, and how fast that grows.
    speed: [f64; 3],
    gains: [f64; 3],
}

impl StandIn {
    /// It runs, and listens on this computer at a port that was free.
    ///
    /// # Errors
    ///
    /// When there is no socket to be had.
    pub fn start() -> Result<Self, StandInError> {
        let listens = UdpSocket::bind("127.0.0.1:0")?;
        listens.set_read_timeout(Some(PATIENCE))?;
        let mut stand_in = Self {
            datarefs: BTreeMap::new(),
            address: listens.local_addr()?,
            listens,
            answers: UdpSocket::bind("127.0.0.1:0")?,
            asked: BTreeMap::new(),
            from: None,
            written: Vec::new(),
            commands: Vec::new(),
            lacks: BTreeSet::new(),
            loses: 0,
            clock_s: 40.0,
            altitude_ft: 3_000.0,
            latitude_deg: 39.13,
            longitude_deg: -75.47,
            heading_deg: 45.0,
            roll_deg: 0.0,
            pitch_deg: LEVEL_DEG,
            volts: [28.0; 2],
            turn: 0.0,
            rates: [0.0; 2],
            speed: [0.0; 3],
            gains: [0.0; 3],
        };
        stand_in.speed = stand_in.speed_now();
        for (radio, index, [active, standby]) in RADIOS {
            stand_in.set(&radio.of(Part::Active, index), active);
            stand_in.set(&radio.of(Part::Standby, index), standby);
            stand_in.set(&radio.of(Part::Power, index), 1.0);
        }
        stand_in.set(datarefs::servos::POWER, 1.0);
        stand_in.set(datarefs::transponder::CODE, 1_200.0);
        stand_in.set(datarefs::transponder::MODE, 3.0);
        for (path, value) in POWERPLANT {
            stand_in.set(&format!("sim/cockpit2/{path}"), value);
        }
        for (cylinder, [exhaust, head]) in CYLINDERS.into_iter().enumerate() {
            stand_in.set(&Gauge::Exhaust.of_cylinder(0, cylinder), exhaust);
            stand_in.set(&Gauge::Head.of_cylinder(0, cylinder), head);
        }
        stand_in.show();
        Ok(stand_in)
    }

    /// X-Plane is started again: it knows of nobody who asked.
    pub fn start_again(&mut self) {
        self.asked.clear();
        self.from = None;
        self.clock_s = 0.0;
        self.show();
    }

    /// Where it listens.
    #[must_use]
    pub const fn address(&self) -> SocketAddr {
        self.address
    }

    /// The dataref at `path`, zero if it has none there.
    #[must_use]
    pub fn get(&self, path: &str) -> f32 {
        let value = self
            .datarefs
            .get(path)
            .filter(|_| !self.lacks.contains(path));
        value.copied().unwrap_or_default()
    }

    /// Gives the dataref at `path` a `value`. Those that follow from the flight, such as its
    /// attitude, are written anew with every [`fly`](Self::fly).
    pub fn set(&mut self, path: &str, value: f32) {
        self.datarefs.insert(path.to_owned(), value);
    }

    /// Whether anybody is sent datarefs.
    #[must_use]
    pub fn is_asked(&self) -> bool {
        !self.asked.is_empty()
    }

    /// Takes all that was sent until now. A datagram may still be on its way when it has been
    /// sent, but one of its own comes behind it.
    ///
    /// # Errors
    ///
    /// When nothing can be received, or something was no request. All the others are taken then.
    pub fn take(&mut self) -> Result<(), StandInError> {
        let mut buffer = [0; 1_024];
        let mut refused = None;
        self.answers.send_to(LAST, self.address)?;
        loop {
            let (length, from) = received(&self.listens, &mut buffer)?;
            let datagram = buffer.get(..length).unwrap_or_default();
            if datagram == LAST {
                return refused.map_or(Ok(()), Err);
            }
            if let Some(change) = Change::read(datagram) {
                if change.is_let() {
                    self.change(change);
                } else {
                    let path = change.path();
                    refused = Some(StandInError::NotWritten { path });
                }
                continue;
            }
            let Some(request) = Request::read(datagram) else {
                refused = Some(StandInError::NoRequest { length });
                continue;
            };
            if self.loses > 0 {
                self.loses -= 1;
                continue;
            }
            self.from = Some(from);
            if request.per_second == 0 {
                self.asked.remove(&request.index);
            } else {
                self.asked.insert(request.index, request.path);
            }
        }
    }

    fn change(&mut self, change: Change) {
        match change {
            Change::Value(path, value) => {
                self.set(&path, value);
                self.written.push((path, value));
            }
            Change::Command(command) => self.commands.push(command),
        }
    }

    /// Sends what was asked for, all in one datagram.
    ///
    /// # Errors
    ///
    /// When it cannot be sent.
    pub fn send(&self) -> Result<(), StandInError> {
        let Some(from) = self.from.filter(|_| self.is_asked()) else {
            return Ok(());
        };
        let mut datagram = b"RREF,".to_vec();
        for (index, path) in &self.asked {
            datagram.extend(index.to_le_bytes());
            datagram.extend(self.get(path).to_le_bytes());
        }
        self.answers.send_to(&datagram, from)?;
        Ok(())
    }

    /// Flies for `dt_s`.
    pub fn fly(&mut self, dt_s: f64) {
        self.follow_the_servos(dt_s);
        let speed = TAS_KT * FEET_PER_NM / 3_600.0;
        self.turn = (FEET_PER_S2 * self.roll_deg.to_radians().tan() / speed).to_degrees();
        self.heading_deg = (self.heading_deg + self.turn * dt_s).rem_euclid(360.0);
        self.altitude_ft += self.climb_ft_s() * dt_s;
        let (east, north) = self.heading_deg.to_radians().sin_cos();
        let miles = TAS_KT * dt_s / 3_600.0;
        self.latitude_deg += north * miles / 60.0;
        self.longitude_deg += east * miles / 60.0 / self.latitude_deg.to_radians().cos();
        self.clock_s += dt_s;
        let now = self.speed_now();
        let before = std::mem::replace(&mut self.speed, now);
        if dt_s > 0.0 {
            let [east, up, south] = self.speed;
            let [was_east, was_up, was_south] = before;
            self.gains = [east - was_east, up - was_up, south - was_south].map(|by| by / dt_s);
        }
        self.show();
    }

    fn climb_ft_s(&self) -> f64 {
        let along = TAS_KT * FEET_PER_NM / 3_600.0;
        along * (self.pitch_deg - LEVEL_DEG).to_radians().sin()
    }

    /// To the east, up and to the south, metres a second.
    fn speed_now(&self) -> [f64; 3] {
        let along = TAS_KT * 1_852.0 / 3_600.0;
        let (east, north) = self.heading_deg.to_radians().sin_cos();
        [along * east, self.climb_ft_s() / FEET_PER_M, -along * north]
    }

    /// Writes down how it lies and gains speed in X-Plane's world.
    fn show_motion(&mut self) {
        let paths = datarefs::ACCELERATION.into_iter().zip(self.gains);
        let lie = [
            (datarefs::TRUE_PITCH, self.pitch_deg),
            (datarefs::TRUE_ROLL, self.roll_deg),
        ];
        for (path, value) in paths.chain(lie) {
            self.set(path, value as f32);
        }
    }

    /// Writes down what X-Plane would have of it.
    fn show(&mut self) {
        self.show_motion();
        let (pitch, roll) = (self.pitch_deg.to_radians(), self.roll_deg.to_radians());
        let gauges = "sim/cockpit2/gauges/indicators";
        let position = "sim/flightmodel/position";
        let turn = self.turn * pitch.cos();
        for (path, value) in [
            ("sim/time/total_flight_time_sec".to_owned(), self.clock_s),
            ("sim/time/zulu_date_days".to_owned(), 123.0),
            ("sim/time/zulu_time_sec".to_owned(), 43_200.0 + self.clock_s),
            (format!("{gauges}/pitch_AHARS_deg_pilot"), self.pitch_deg),
            (format!("{gauges}/roll_AHARS_deg_pilot"), self.roll_deg),
            (
                format!("{gauges}/heading_AHARS_deg_mag_pilot"),
                (self.heading_deg - VARIATION_DEG).rem_euclid(360.0),
            ),
            (format!("{position}/true_psi"), self.heading_deg),
            (
                format!("{position}/mag_psi"),
                (self.heading_deg - VARIATION_DEG).rem_euclid(360.0),
            ),
            (format!("{position}/Q"), turn * roll.sin()),
            (format!("{position}/R"), turn * roll.cos()),
            ("sim/flightmodel/forces/g_nrml".to_owned(), 1.0 / roll.cos()),
            (format!("{gauges}/airspeed_kts_pilot"), IAS_KT),
            (format!("{gauges}/altitude_ft_stby"), self.altitude_ft),
            (
                "sim/cockpit2/gauges/actuators/barometer_setting_in_hg_stby".to_owned(),
                29.921_26,
            ),
            (format!("{position}/latitude"), self.latitude_deg),
            (format!("{position}/longitude"), self.longitude_deg),
            (
                format!("{position}/elevation"),
                self.altitude_ft / FEET_PER_M,
            ),
            (
                format!("{position}/groundspeed"),
                TAS_KT * 1_852.0 / 3_600.0,
            ),
            (format!("{position}/hpath"), self.heading_deg),
            (
                format!("{position}/local_vy"),
                self.climb_ft_s() / FEET_PER_M,
            ),
            (
                "sim/cockpit2/electrical/bus_volts[0]".to_owned(),
                self.volts[0],
            ),
            (
                "sim/cockpit2/electrical/bus_volts[1]".to_owned(),
                self.volts[1],
            ),
        ] {
            self.datarefs.insert(path, value as f32);
        }
    }
}

/// A request for a dataref.
struct Request {
    /// None any more when it is zero.
    per_second: u32,
    index: u32,
    path: String,
}

impl Request {
    /// None when X-Plane would not take it for one.
    fn read(datagram: &[u8]) -> Option<Self> {
        let rest = datagram.strip_prefix(b"RREF\0")?;
        let (per_second, rest) = rest.split_first_chunk()?;
        let (index, path) = rest.split_first_chunk()?;
        let path = CStr::from_bytes_until_nul(path).ok()?.to_str().ok()?;
        (datagram.len() == 413).then(|| Self {
            per_second: u32::from_le_bytes(*per_second),
            index: u32::from_le_bytes(*index),
            path: path.to_owned(),
        })
    }
}

fn received(socket: &UdpSocket, buffer: &mut [u8]) -> Result<(usize, SocketAddr), Error> {
    loop {
        match socket.recv_from(buffer) {
            // Windows tells here that a host is gone.
            Err(error) if error.kind() == ErrorKind::ConnectionReset => {}
            other => return other,
        }
    }
}
