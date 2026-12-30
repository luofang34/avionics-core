// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The receivers, at real stations that the simulator has.

use avionics_base::course::{Along, Rule, Way, along};
use avionics_base::readings::{
    Adf, Degrees, Dme, Heard, Kilohertz, Markers, NavSignal, Radio, Reading, Unit, UnitKind,
};
use avionics_base::tuning::Tune;

use super::transponder::Unread;
use super::*;

/// A range, which measures distances too: its place, and its north by the true one.
const RANGE: ([f64; 2], f64) = ([39.231_65, -75.515_97], -9.0);
const RANGE_KHZ: f64 = 111_400.0;
/// A localizer that shines backward too. The mast of its glideslope stands beside the runway, so far
/// before it, metres.
const LOCALIZER: [f64; 2] = [25.896_309_5, -97.413_302_3];
const MAST_M: f64 = 2_180.0;
const LOCALIZER_KHZ: f64 = 110_300.0;
/// Its course, magnetic and true, and the angle of its glideslope.
const COURSE: (f64, f64) = (132.4, 135.4);
const SLOPE: f64 = 2.75;
/// An outer marker, and the true course of its approach.
const MARKER: ([f64; 2], f64) = ([39.581_21, -75.613_89], 5.07);

const BOTH: Receivers = Receivers {
    coms: 0,
    navs: 2,
    dmes: 1,
    adfs: 0,
    markers: Some(MarkerSensitivity::Low),
};
const RULE: Rule = Rule {
    full: Degrees(10.0),
    across: Degrees(5.0),
};

/// So many metres from a place in a true direction, and so high over the sea.
fn off([lat, lon]: [f64; 2], ways: &[(f64, f64)], above_sea_m: f64) -> Geodetic {
    let (mut north, mut east) = (0.0, 0.0);
    for (metres, bearing) in ways {
        north += metres * bearing.to_radians().cos();
        east += metres * bearing.to_radians().sin();
    }
    // The Earth is flat enough for that, but not round enough for one radius both ways.
    let (sin, cos) = lat.to_radians().sin_cos();
    let flat = 1.0 - 0.006_694_38 * sin * sin;
    let to_north = 6_335_439.0 / flat.powf(1.5);
    let to_east = 6_378_137.0 / flat.sqrt() * cos;
    let lat_to = lat + (north / to_north).to_degrees();
    let lon_to = lon + (east / to_east).to_degrees();
    Geodetic::from_degrees(lat_to, lon_to, above_sea_m + 60.0)
}

fn world(place: Geodetic) -> World {
    World {
        place,
        ..World::new()
    }
}

const fn unit(kind: UnitKind, number: u8) -> Unit {
    Unit { kind, number }
}

fn tune(radio: Unit, active: Option<f64>, standby: Option<f64>) -> Tune {
    Tune {
        radio,
        active: active.map(Kilohertz),
        standby: standby.map(Kilohertz),
    }
}

/// The first radio and the unit for distances on `khz`.
fn tuned(world: &World, khz: f64) -> Sensors {
    let mut sensors = world.sensors().with_receivers(BOTH);
    for kind in [UnitKind::Nav, UnitKind::Dme] {
        let tune = tune(unit(kind, 1), Some(khz), None);
        sensors.tune(&tune).expect("it is fitted");
    }
    sensors
}

fn first<T: Told>(messages: &[Message<T>]) -> T {
    body(messages.first().expect("a message"))
}

fn heard(place: Geodetic, khz: f64) -> (NavSignal, Dme) {
    let world = world(place);
    let said = world.step(&mut tuned(&world, khz));
    let readings = said.readings();
    (first(readings.signals), first(readings.dmes))
}

fn by(along: Along) -> Option<f64> {
    along.deflection.by.valid().map(|by| by.0)
}

/// On final, `right` metres to the right of the course and `degrees` over the ground at the mast.
fn on_final(right: f64, degrees: f64) -> Geodetic {
    let out = 9_000.0;
    let ways = [(out + MAST_M, COURSE.1 + 180.0), (right, COURSE.1 + 90.0)];
    off(LOCALIZER, &ways, 4.6 + out * degrees.to_radians().tan())
}

#[test]
fn a_deck_without_receivers_hears_of_none_and_tunes_none() {
    let world = World::new();
    let mut sensors = world.sensors();
    let asked = tune(unit(UnitKind::Nav, 1), Some(RANGE_KHZ), None);
    assert_eq!(sensors.tune(&asked), Err(NotSet::NoReceiver));
    let high = MarkerSensitivity::High;
    assert_eq!(sensors.listen_for_markers(high), Err(NotSet::NoReceiver));
    let said = world.step(&mut sensors);
    let readings = said.readings();
    assert!(readings.radios.is_empty() && readings.signals.is_empty());
    assert!(readings.dmes.is_empty() && readings.markers.is_empty());
}

#[test]
fn a_receiver_that_is_not_tuned_has_no_data() {
    let world = world(off(RANGE.0, &[(20_000.0, 90.0)], 1_000.0));
    let said = world.step(&mut world.sensors().with_receivers(BOTH));
    let readings = said.readings();
    let numbers = readings.signals.iter().map(|signal| signal.from().unit());
    assert!(numbers.eq([1, 2].map(|number| unit(UnitKind::Nav, number))));
    let (signal, dme) = (first(readings.signals), first(readings.dmes));
    assert_eq!(
        (signal.is_on.known(), dme.is_on.known()),
        (Some(true), Some(true))
    );
    assert_eq!((signal.khz.valid(), signal.heard.known()), (None, None));
    assert_eq!((dme.khz.valid(), dme.is_heard.known()), (None, None));
}

#[test]
fn what_cannot_be_tuned_is_refused_whole() {
    let world = World::new();
    let mut sensors = tuned(&world, RANGE_KHZ);
    let before = sensors.clone();
    let (nav, dme) = (unit(UnitKind::Nav, 1), unit(UnitKind::Dme, 1));
    let good = Some(110_300.0);
    for (radio, active, standby, why) in [
        (unit(UnitKind::Nav, 0), good, None, NotSet::NoReceiver),
        (unit(UnitKind::Nav, 3), good, None, NotSet::NoReceiver),
        (unit(UnitKind::Dme, 2), good, None, NotSet::NoReceiver),
        (unit(UnitKind::Com, 1), good, None, NotSet::NoReceiver),
        (dme, good, good, NotSet::NoStandby),
        (nav, good, Some(107_950.0), NotSet::NoChannel),
        (nav, good, Some(118_000.0), NotSet::NoChannel),
        (nav, good, Some(110_325.0), NotSet::NoChannel),
        (nav, Some(f64::NAN), good, NotSet::NoChannel),
    ] {
        let asked = tune(radio, active, standby);
        assert_eq!(sensors.tune(&asked), Err(why), "{asked:?}");
        assert_eq!(sensors, before, "{asked:?}");
    }
}

#[test]
fn each_receiver_keeps_its_own_frequency() {
    let world = world(off(RANGE.0, &[(20_000.0, 90.0)], 1_000.0));
    let mut sensors = tuned(&world, RANGE_KHZ);
    let nav = unit(UnitKind::Nav, 1);
    let swap = tune(nav, Some(LOCALIZER_KHZ), Some(RANGE_KHZ));
    sensors.tune(&swap).expect("two channels");
    let only_standby = tune(nav, None, Some(117_950.0));
    sensors.tune(&only_standby).expect("the last channel");
    let second = unit(UnitKind::Nav, 2);
    for (active, standby) in [(None, Some(LOCALIZER_KHZ)), (Some(108_000.0), None)] {
        let one = tune(second, active, standby);
        sensors.tune(&one).expect("one after the other");
    }
    let said = world.step(&mut sensors);
    let readings = said.readings();
    let radio: Radio = first(readings.radios);
    let khz = |khz: Reading<Kilohertz>| khz.valid().map(|khz| khz.0);
    assert_eq!(khz(radio.active), Some(LOCALIZER_KHZ));
    assert_eq!(khz(radio.standby), Some(117_950.0));
    let second = body(readings.radios.last().expect("two radios"));
    assert_eq!(khz(second.active), Some(108_000.0));
    assert_eq!(khz(second.standby), Some(LOCALIZER_KHZ));
    let (signal, dme) = (first(readings.signals), first(readings.dmes));
    assert!(signal.is_of(radio.active) && !dme.is_of(radio.active));
    assert_ne!(signal.letters.known().as_deref(), Some("ENO"));
    let holds = dme.letters.known();
    assert_eq!(holds.as_deref(), Some("ENO"));
}

const TALKS: Receivers = Receivers { coms: 2, ..BOTH };

/// The frequencies that the radio says it has.
fn frequencies(radios: &[Message<Radio>], of: Unit) -> [Option<f64>; 2] {
    let mut its = radios.iter().filter(|radio| radio.from().unit() == of);
    let radio = body(its.next().expect("it is fitted"));
    assert!(its.next().is_none(), "one message of each");
    [radio.active, radio.standby].map(|khz| khz.valid().map(|khz| khz.0))
}

#[test]
fn a_radio_to_talk_with_keeps_what_it_is_tuned_to() {
    let world = World::new();
    let mut sensors = world.sensors().with_receivers(TALKS);
    let (first, second) = (unit(UnitKind::Com, 1), unit(UnitKind::Com, 2));
    let radios = |sensors: &mut Sensors| world.step(sensors).readings().radios.to_vec();
    assert_eq!(frequencies(&radios(&mut sensors), first), [None; 2]);
    for (radio, active, standby) in [
        (first, Some(118_000.0), Some(136_990.0)),
        (second, None, Some(118_005.0)),
        (second, Some(136_975.0), None),
    ] {
        let tune = tune(radio, active, standby);
        sensors.tune(&tune).expect("channels to talk on");
    }
    let said = radios(&mut sensors);
    let expected = [Some(118_000.0), Some(136_990.0)];
    assert_eq!(frequencies(&said, first), expected);
    let expected = [Some(136_975.0), Some(118_005.0)];
    assert_eq!(frequencies(&said, second), expected);
    // Those to navigate by are others.
    let nav = unit(UnitKind::Nav, 1);
    assert_eq!(frequencies(&said, nav), [None; 2]);
    assert_eq!(said.len(), 4);
}

/// The receivers to navigate by say the same with and without radios to talk with.
#[test]
fn radios_to_talk_with_change_nothing_else() {
    let world = world(off(RANGE.0, &[(20_000.0, 90.0)], 1_000.0));
    let mut without = tuned(&world, RANGE_KHZ);
    let mut with = world.sensors().with_receivers(TALKS);
    for kind in [UnitKind::Nav, UnitKind::Dme] {
        let tune = tune(unit(kind, 1), Some(RANGE_KHZ), None);
        with.tune(&tune).expect("it is fitted");
    }
    let (without, with) = (world.step(&mut without), world.step(&mut with));
    let (without, with) = (without.readings(), with.readings());
    let is_nav = |radio: &&Message<Radio>| radio.from().unit().kind == UnitKind::Nav;
    let navs: Vec<_> = with.radios.iter().filter(is_nav).copied().collect();
    assert_eq!(without.radios, navs);
    assert_eq!(without.signals, with.signals);
    let same = avionics_base::readings::Readings {
        radios: without.radios,
        ..with
    };
    assert_eq!(same, without);
}

#[test]
fn a_radio_to_talk_with_takes_no_other_frequency() {
    let world = World::new();
    let mut sensors = world.sensors().with_receivers(TALKS);
    let before = sensors.clone();
    let com = unit(UnitKind::Com, 1);
    let good = Some(121_500.0);
    for (radio, active, standby, why) in [
        (unit(UnitKind::Com, 3), good, None, NotSet::NoReceiver),
        (com, good, Some(117_975.0), NotSet::NoChannel),
        (com, good, Some(137_000.0), NotSet::NoChannel),
        (com, good, Some(118_020.0), NotSet::NoChannel),
        (com, Some(121_500.5), good, NotSet::NoChannel),
        (com, Some(f64::NAN), good, NotSet::NoChannel),
        (com, Some(-121_500.0), good, NotSet::NoChannel),
    ] {
        let asked = tune(radio, active, standby);
        assert_eq!(sensors.tune(&asked), Err(why), "{asked:?}");
        assert_eq!(sensors, before, "{asked:?}");
    }
}

/// Twenty kilometres true east of the range, whose north lies nine degrees to the west.
#[test]
fn a_range_gives_the_radial_from_its_own_north() {
    let (signal, dme) = heard(off(RANGE.0, &[(20_000.0, 90.0)], 1_000.0), RANGE_KHZ);
    assert_eq!(signal.heard.known(), Some(Heard::Vor));
    assert_eq!(signal.letters.known().as_deref(), Some("ENO"));
    close(
        signal.radial.valid().map(|radial| radial.0),
        90.0 - RANGE.1,
        0.2,
    );
    assert_eq!(signal.hears_slope.known(), Some(false));
    assert_eq!(signal.beam.by.state(), State::NoData);
    let out = along(&signal, Degrees(104.0), RULE);
    assert_eq!(out.way, Some(Way::From));
    close(by(out), 0.5, 0.02);
    assert_eq!(dme.is_heard.known(), Some(true));
    assert_eq!(dme.letters.known().as_deref(), Some("ENO"));
    close(dme.distance.valid().map(|far| far.0), 10.81, 0.03);
}

#[test]
fn a_distance_that_becomes_less_closes() {
    let mut world = world(off(RANGE.0, &[(20_000.0, 90.0)], 1_000.0));
    let lon = RANGE.0[1].to_radians();
    let east = DVec3::new(-lon.sin(), lon.cos(), 0.0);
    for (velocity, knots) in [(east * -100.0, 194.4), (east * 100.0, -194.4)] {
        world.velocity = velocity;
        let said = world.step(&mut tuned(&world, RANGE_KHZ));
        let dme = first(said.readings().dmes);
        close(dme.closing.valid().map(|closing| closing.0), knots, 1.0);
    }
}

#[test]
fn over_the_station_and_far_away_nothing_is_heard() {
    for place in [off(RANGE.0, &[], 3_000.0), World::new().place] {
        let (signal, _) = heard(place, RANGE_KHZ);
        assert_eq!(signal.heard.known(), Some(Heard::Nothing));
        assert_eq!(signal.letters.known(), None);
        assert_eq!(along(&signal, Degrees(90.0), RULE), Along::default());
    }
    let (_, far) = heard(World::new().place, RANGE_KHZ);
    assert_eq!(far.is_heard.known(), Some(false));
    assert_eq!(far.distance.state(), State::NoData);
}

/// Where the simulator cannot say whether a station is heard, nobody says that there is none.
#[test]
fn ground_that_cannot_be_read_gives_no_data() {
    let mut world = world(off(RANGE.0, &[(20_000.0, 90.0)], 1_000.0));
    world.ground = &Unread;
    let said = world.step(&mut tuned(&world, RANGE_KHZ));
    let readings = said.readings();
    let (signal, dme) = (first(readings.signals), first(readings.dmes));
    assert_eq!(signal.is_on.known(), Some(true));
    assert_eq!(signal.heard.state(), State::NoData);
    assert_eq!(dme.is_heard.state(), State::NoData);
}

/// To the left of the course the beam lies to the right, above zero; to the right of it below.
#[test]
fn the_beam_to_the_right_is_above_zero() {
    for (right, wanted) in [(-100.0, 0.215), (100.0, -0.215)] {
        let (signal, _) = heard(on_final(right, SLOPE), LOCALIZER_KHZ);
        assert_eq!(signal.heard.known(), Some(Heard::Localizer));
        assert_eq!(signal.letters.known().as_deref(), Some("IBRO"));
        close(
            signal.inbound.valid().map(|course| course.0),
            COURSE.0,
            0.01,
        );
        close(signal.beam.by.valid().map(|by| by.0), wanted, 0.02);
        assert!(!signal.beam.is_least);
        let along = along(&signal, Degrees(COURSE.0), RULE);
        assert_eq!(
            (along.way, along.deflection),
            (Some(Way::Inbound), signal.beam)
        );
    }
}

/// Under the glideslope it lies above, above zero; over it below.
#[test]
fn a_glideslope_above_is_above_zero() {
    for (degrees, wanted) in [(SLOPE - 0.2, 0.30), (SLOPE + 0.2, -0.30)] {
        let (signal, _) = heard(on_final(0.0, degrees), LOCALIZER_KHZ);
        assert_eq!(signal.hears_slope.known(), Some(true));
        close(signal.slope.by.valid().map(|by| by.0), wanted, 0.03);
        assert!(!signal.slope.is_least);
    }
}

/// Far beside its course the simulator's localizer grows no further.
#[test]
fn a_beam_that_grows_no_further_is_at_least_so_far() {
    for (right, sign) in [(-3_000.0, 1.0), (3_000.0, -1.0)] {
        let (signal, _) = heard(on_final(right, SLOPE), LOCALIZER_KHZ);
        assert!(signal.beam.is_least);
        close(signal.beam.by.valid().map(|by| by.0), sign * 1.16, 0.01);
    }
}

/// Behind the station the beam keeps its side, so for one that flies in there, against the course,
/// it is on the other one.
#[test]
fn behind_the_station_the_back_course_is_flown() {
    let ways = [(9_000.0, COURSE.1), (100.0, COURSE.1 + 90.0)];
    let (signal, _) = heard(off(LOCALIZER, &ways, 500.0), LOCALIZER_KHZ);
    assert_eq!(signal.heard.known(), Some(Heard::Localizer));
    assert_eq!(signal.hears_slope.known(), Some(false));
    assert_eq!(signal.slope.by.state(), State::NoData);
    close(signal.beam.by.valid().map(|by| by.0), -0.268, 0.02);
    let back = along(&signal, Degrees(COURSE.0 + 180.0), RULE);
    assert_eq!(back.way, Some(Way::Against));
    close(by(back), 0.268, 0.02);
}

/// What the marker receiver says at `millis`.
fn markers(world: &mut World, sensors: &mut Sensors, millis: u64) -> [Option<bool>; 3] {
    world.now = millis;
    let said = world.step(sensors);
    let markers: Markers = first(said.readings().markers);
    assert_eq!(markers.is_on.known(), Some(true));
    [markers.outer, markers.middle, markers.inner].map(Reading::known)
}

#[test]
fn a_marker_is_heard_without_a_blink_and_goes_out_behind_it() {
    let mut world = world(off(MARKER.0, &[], 407.0));
    let mut sensors = world.sensors().with_receivers(BOTH);
    let outer = [Some(true), Some(false), Some(false)];
    for step in 0..40 {
        let millis = 1_000 + step * 50;
        assert_eq!(markers(&mut world, &mut sensors, millis), outer, "{millis}");
    }
    world.place = off(MARKER.0, &[(5_000.0, MARKER.1)], 407.0);
    // The last tone was at 2,950 ms or before.
    assert_eq!(markers(&mut world, &mut sensors, 3_201), [Some(false); 3]);
}

#[test]
fn the_switch_of_the_marker_receiver_lets_it_hear_from_farther() {
    let mut world = world(off(MARKER.0, &[(330.0, MARKER.1)], 407.0));
    let mut sensors = world.sensors().with_receivers(BOTH);
    assert_eq!(markers(&mut world, &mut sensors, 1_000)[0], Some(false));
    let high = sensors.listen_for_markers(MarkerSensitivity::High);
    assert_eq!(high, Ok(()));
    assert_eq!(markers(&mut world, &mut sensors, 1_050)[0], Some(true));
}

/// The frequencies stay after a rewind; what was heard is of another flight.
#[test]
fn a_rewind_leaves_the_receivers_tuned() {
    let mut world = world(off(MARKER.0, &[], 407.0));
    let start = tuned(&world, RANGE_KHZ);
    let mut sensors = start.clone();
    markers(&mut world, &mut sensors, 9_000);
    assert_ne!(sensors, start);
    let rewind = Events::new().happen(ours(1_000), Of::Deck, Happening::Rewind);
    sensors.hear(&rewind);
    assert_eq!(sensors, start);
}

#[test]
fn an_adf_hears_a_beacon_and_refuses_bad_channels() {
    let fitted = Receivers {
        adfs: 1,
        ..Receivers::default()
    };
    let world = world(off(RANGE.0, &[], 600.0));
    let mut sensors = world.sensors().with_receivers(fitted);
    for bad in [
        tune(unit(UnitKind::Adf, 2), Some(350.0), None),
        tune(unit(UnitKind::Adf, 1), Some(189.0), None),
        tune(unit(UnitKind::Adf, 1), Some(1_751.0), None),
        tune(unit(UnitKind::Adf, 1), Some(350.5), None),
    ] {
        assert!(sensors.tune(&bad).is_err(), "{bad:?}");
    }
    // Over the mid-Atlantic no NDB answers.
    let ocean = world_at(Geodetic::from_degrees(30.0, -40.0, 3_000.0));
    sensors
        .tune(&tune(unit(UnitKind::Adf, 1), Some(350.0), Some(400.0)))
        .expect("valid ADF channel");
    let silent = ocean.step(&mut sensors);
    let adf: Adf = first(silent.readings().adfs);
    assert_eq!(adf.is_on.known(), Some(true));
    assert_eq!(adf.is_heard.known(), Some(false));
    assert_eq!(adf.khz.valid(), Some(Kilohertz(350.0)));
    // Look up a real beacon near the Delaware coast and confirm it is received cleanly.
    let antenna = Listener {
        at: sim(1_000),
        position: world.place,
        velocity_ecef_m_s: DVec3::ZERO,
        geoid_m: 0.0,
        heading_rad: 0.0,
        pitch_rad: 0.0,
        roll_rad: 0.0,
        runway: None,
    };
    let beacon_khz = sim_navaids::seek_ndb(&antenna).expect("a beacon near Delaware");
    sensors
        .tune(&tune(
            unit(UnitKind::Adf, 1),
            Some(f64::from(beacon_khz)),
            None,
        ))
        .expect("real beacon channel");
    let heard = world.step(&mut sensors);
    let adf: Adf = first(heard.readings().adfs);
    assert_eq!(adf.is_heard.known(), Some(true));
    assert!(adf.letters.known().is_some());
    let bearing = adf.relative_bearing.valid().expect("bearing").0;
    assert!((0.0..360.0).contains(&bearing), "{bearing}");
}

fn world_at(place: Geodetic) -> World {
    world(place)
}
