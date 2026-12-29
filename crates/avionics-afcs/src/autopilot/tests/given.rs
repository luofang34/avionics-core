// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What an autopilot reads in the places of the tests.
//!
//! The aircraft flies level to the east, three thousand feet high, and so do the plan and every
//! station. What is beside a course is far beside it, so that no turn onto it begins yet.

use avionics_base::earth::wrap_360;
use avionics_base::navdata::ApproachGuidance;
use avionics_base::readings::{
    AirData, Airframe, Attitude, Axis, Heading, Message, Quantity, Range, Reading, Servo, Told,
    Track, TrimSwitch, Unit, UnitKind, Variation, Yoke,
};
use avionics_base::time::Time;

use crate::inputs::{
    AboveGround, Course, Descent, DescentPath, GlideSlope, Glidepath, Guide, Inputs, Plan,
    ReceiverBar, Selected, Servos, Steering, WorkedOut,
};

/// When everything is read.
pub(in crate::autopilot::tests) const NOW: Time = Time::from_micros(60_000_000);
const EAST_DEG: f64 = 90.0;
/// The needle of the compass points to the west of the pole.
const VARIATION_DEG: f64 = -10.0;
pub(in crate::autopilot::tests) const MAGNETIC_EAST_DEG: f64 = 100.0;
const LEVEL_FT: f64 = 3_000.0;
pub(in crate::autopilot::tests) const TRUE_AIRSPEED_KT: f64 = 105.0;

/// What a unit says that has measured `value`.
fn reads<Q: Quantity>(value: f64) -> Reading<Q> {
    Reading::measured(value, Range::new(-1.0e6, 1.0e6).unwrap())
}

const fn says<T>(kind: UnitKind, body: T) -> Option<Message<T>> {
    Some(Message::measured(NOW, kind, 1, body))
}

fn heads(magnetic_deg: f64) -> Option<Message<Heading>> {
    let body = Heading {
        magnetic: reads(magnetic_deg),
        ..Heading::default()
    };
    says(UnitKind::Magnetometer, body)
}

/// Sets which way the aircraft heads, by the compass.
pub(in crate::autopilot::tests) fn heads_to(inputs: &mut Inputs, magnetic_deg: f64) {
    inputs.heading = heads(wrap_360(magnetic_deg));
}

/// Sets how far the aircraft is banked, which way it flies in still air, and how fast.
pub(in crate::autopilot::tests) fn turns(
    inputs: &mut Inputs,
    [bank_deg, true_deg]: [f64; 2],
    speed_kt: f64,
) {
    let attitude = Attitude {
        pitch: reads(2.0),
        bank: reads(bank_deg),
        ..Attitude::default()
    };
    let track = Track {
        true_track: reads(true_deg),
        ground_speed: reads(speed_kt),
    };
    let worked_out = WorkedOut {
        altitude: reads(LEVEL_FT),
        true_airspeed: reads(speed_kt),
        acceleration: reads(0.0),
    };
    inputs.attitude = says(UnitKind::Attitude, attitude);
    inputs.heading = heads(magnetic_deg(true_deg));
    inputs.worked_out = says(UnitKind::AirData, worked_out);
    inputs.ground = says(UnitKind::SatelliteReceiver, track);
}

/// The true direction `true_deg` as the compass has it.
pub(in crate::autopilot::tests) fn magnetic_deg(true_deg: f64) -> f64 {
    wrap_360(true_deg - VARIATION_DEG)
}

/// How the aircraft moves.
#[derive(Clone, Copy)]
pub(in crate::autopilot::tests) struct Motion {
    pub(in crate::autopilot::tests) pitch_deg: f64,
    pub(in crate::autopilot::tests) bank_deg: f64,
    pub(in crate::autopilot::tests) airspeed_kt: f64,
    pub(in crate::autopilot::tests) climb_fpm: f64,
    pub(in crate::autopilot::tests) altitude_ft: f64,
}

/// Sets how the aircraft moves, on the way that it goes.
pub(in crate::autopilot::tests) fn moves(inputs: &mut Inputs, motion: Motion) {
    climbs(inputs, motion.altitude_ft, motion.climb_fpm);
    let attitude = Attitude {
        pitch: reads(motion.pitch_deg),
        bank: reads(motion.bank_deg),
        ..Attitude::default()
    };
    let air = AirData {
        airspeed: reads(motion.airspeed_kt),
        vertical_speed: reads(motion.climb_fpm),
        ..AirData::default()
    };
    inputs.attitude = says(UnitKind::Attitude, attitude);
    inputs.air = says(UnitKind::AirData, air);
}

/// Sets how fast the aircraft rolls along the runway.
pub(in crate::autopilot::tests) fn rolls(inputs: &mut Inputs, airspeed_kt: f64) {
    let air = AirData {
        airspeed: reads(airspeed_kt),
        vertical_speed: reads(0.0),
        ..AirData::default()
    };
    let track = Track {
        true_track: reads(EAST_DEG),
        ground_speed: reads(airspeed_kt),
    };
    inputs.air = says(UnitKind::AirData, air);
    inputs.ground = says(UnitKind::SatelliteReceiver, track);
    inputs.airframe = wheels(true);
}

/// Sets how high the aircraft is and how fast it climbs.
pub(in crate::autopilot::tests) fn climbs(inputs: &mut Inputs, altitude_ft: f64, vs_fpm: f64) {
    airs(inputs, [altitude_ft, vs_fpm], [100.0, 0.0]);
}

/// The same with the airspeed, and by how much that changes in a second.
pub(in crate::autopilot::tests) fn airs(
    inputs: &mut Inputs,
    [altitude_ft, vs_fpm]: [f64; 2],
    [airspeed_kt, change_kt_s]: [f64; 2],
) {
    let air = AirData {
        airspeed: reads(airspeed_kt),
        vertical_speed: reads(vs_fpm),
        ..AirData::default()
    };
    let worked_out = WorkedOut {
        altitude: reads(altitude_ft),
        true_airspeed: reads(TRUE_AIRSPEED_KT),
        acceleration: reads(change_kt_s),
    };
    inputs.air = says(UnitKind::AirData, air);
    inputs.worked_out = says(UnitKind::AirData, worked_out);
}

fn attitude(pitch_deg: f64, bank_deg: f64) -> Option<Message<Attitude>> {
    let body = Attitude {
        pitch: reads(pitch_deg),
        bank: reads(bank_deg),
        ..Attitude::default()
    };
    says(UnitKind::Attitude, body)
}

/// Sets how far the nose is up, with the wings level.
pub(in crate::autopilot::tests) fn noses(inputs: &mut Inputs, pitch_deg: f64) {
    inputs.attitude = attitude(pitch_deg, 0.0);
}

/// Sets how far the aircraft is banked, with the nose as it flies level.
pub(in crate::autopilot::tests) fn banks(inputs: &mut Inputs, bank_deg: f64) {
    inputs.attitude = attitude(2.0, bank_deg);
}

pub(in crate::autopilot::tests) fn servos(are_ready: bool) -> Servos {
    let servo = |axis| {
        let body = Servo {
            is_ready: Reading::told(are_ready),
            ..Servo::default()
        };
        says(UnitKind::Servo(axis), body)
    };
    Servos {
        roll: servo(Axis::Roll),
        pitch: servo(Axis::Pitch),
        yaw: servo(Axis::Yaw),
        pitch_trim: servo(Axis::PitchTrim),
    }
}

pub(in crate::autopilot::tests) fn wheels(on_ground: bool) -> Option<Message<Airframe>> {
    let body = Airframe {
        on_ground: Reading::told(on_ground),
        ..Airframe::default()
    };
    says(UnitKind::Airframe, body)
}

/// The buttons of the yoke: the one that disconnects, and the half of the trim switch that gives
/// it power.
pub(in crate::autopilot::tests) fn yoke(disconnect: bool, arm: bool) -> Option<Message<Yoke>> {
    let switch = TrimSwitch {
        arm,
        up: false,
        down: false,
    };
    let body = Yoke {
        disconnect: Reading::told(disconnect),
        trim: Reading::told(switch),
        ..Yoke::default()
    };
    says(UnitKind::Yoke, body)
}

/// The yoke with nothing held but the button to steer by hand, or not even that.
pub(in crate::autopilot::tests) fn steers(is_held: bool) -> Option<Message<Yoke>> {
    let body = Yoke {
        disconnect: Reading::told(false),
        steering: Reading::told(is_held),
        ..Yoke::default()
    };
    says(UnitKind::Yoke, body)
}

/// The yoke with nothing held but this of the trim switch.
pub(in crate::autopilot::tests) fn switch(switch: TrimSwitch) -> Option<Message<Yoke>> {
    let body = Yoke {
        disconnect: Reading::told(false),
        trim: Reading::told(switch),
        ..Yoke::default()
    };
    says(UnitKind::Yoke, body)
}

/// `inputs` with all that is read in them, read again at `now` and found the same.
pub(in crate::autopilot::tests) fn read_anew(inputs: &Inputs, now: Time) -> Inputs {
    fn anew<T: Told>(message: Option<Message<T>>, now: Time) -> Option<Message<T>> {
        let message = message?;
        let Unit { kind, number } = message.from().unit();
        let body = message.read_at(message.at());
        Some(Message::measured(now, kind, number, body))
    }
    let servos = inputs.servos;
    Inputs {
        attitude: anew(inputs.attitude, now),
        heading: anew(inputs.heading, now),
        air: anew(inputs.air, now),
        worked_out: anew(inputs.worked_out, now),
        ground: anew(inputs.ground, now),
        airframe: anew(inputs.airframe, now),
        servos: Servos {
            roll: anew(servos.roll, now),
            pitch: anew(servos.pitch, now),
            yaw: anew(servos.yaw, now),
            pitch_trim: anew(servos.pitch_trim, now),
        },
        yoke: anew(inputs.yoke, now),
        above_ground: anew(inputs.above_ground, now),
        variation: anew(inputs.variation, now),
        stall: anew(inputs.stall, now),
        ..*inputs
    }
}

/// Everything works, and the satellites are the source. There is no plan to lead anywhere.
pub(in crate::autopilot::tests) fn cruise() -> Inputs {
    let attitude = Attitude {
        pitch: reads(2.0),
        bank: reads(0.0),
        ..Attitude::default()
    };
    let ground = Track {
        true_track: reads(EAST_DEG),
        ground_speed: reads(105.0),
    };
    let above_ground = AboveGround {
        height: reads(2_500.0),
    };
    let variation = Variation {
        east: reads(VARIATION_DEG),
    };
    let mut inputs = Inputs {
        attitude: says(UnitKind::Attitude, attitude),
        heading: heads(MAGNETIC_EAST_DEG),
        ground: says(UnitKind::SatelliteReceiver, ground),
        airframe: wheels(false),
        servos: servos(true),
        yoke: yoke(false, false),
        above_ground: says(UnitKind::SatelliteReceiver, above_ground),
        variation: says(UnitKind::SatelliteReceiver, variation),
        is_place_trusted: true,
        course: Some(course(Guide::Gps, None)),
        plan: Some(Plan::default()),
        selected: Selected {
            altitude_ft: Some(5_000.0),
            heading_deg: MAGNETIC_EAST_DEG,
            heading_turn_deg: 0.0,
        },
        ..Inputs::default()
    };
    climbs(&mut inputs, LEVEL_FT, 0.0);
    inputs
}

/// The course to the east, with the aircraft `right_nm` to the right of it where it is received.
fn course(guide: Guide, right_nm: Option<f64>) -> Course {
    Course {
        guide,
        course_deg: MAGNETIC_EAST_DEG,
        needle: right_nm.map(|nm| -nm / 2.0),
        beside_nm: right_nm,
        station_nm: None,
        is_heading: false,
        barred: None,
        glide_slope: None,
    }
}

fn line(beside_nm: f64) -> Plan {
    Plan {
        steering: Some(Steering::Line {
            course_deg: EAST_DEG,
            beside_nm,
            bend_nm: None,
        }),
        ..Plan::default()
    }
}

/// `right_nm` to the right of the line of the plan.
pub(in crate::autopilot::tests) fn along_plan(right_nm: f64) -> Inputs {
    Inputs {
        course: Some(course(Guide::Gps, Some(right_nm))),
        plan: Some(line(right_nm)),
        ..cruise()
    }
}

/// On the way to an approach of the plan.
pub(in crate::autopilot::tests) fn to_approach(
    guidance: ApproachGuidance,
    is_localizer_ahead: bool,
) -> Inputs {
    let plan = Plan {
        approach: Some(guidance),
        is_localizer_ahead,
        ..line(0.0)
    };
    Inputs {
        plan: Some(plan),
        ..along_plan(0.0)
    }
}

/// The same with its glidepath `up` above the aircraft, in parts of full scale.
pub(in crate::autopilot::tests) fn by_glidepath(up: f64) -> Inputs {
    let mut inputs = to_approach(ApproachGuidance::Lpv, false);
    if let Some(plan) = &mut inputs.plan {
        plan.glidepath = Some(Glidepath {
            up,
            up_ft: up * 500.0,
            path_fpm: -550.0,
        });
    }
    inputs
}

/// On the radial of a station.
pub(in crate::autopilot::tests) fn on_radial() -> Inputs {
    let mut radial = course(Guide::Vor, Some(0.0));
    radial.station_nm = Some(20.0);
    Inputs {
        course: Some(radial),
        ..cruise()
    }
}

/// `right_nm` to the right of a localizer, with its glide slope `up` above the aircraft in parts of
/// full scale.
pub(in crate::autopilot::tests) fn by_localizer(right_nm: f64, up: f64) -> Inputs {
    let mut localizer = course(Guide::Localizer, Some(right_nm));
    localizer.glide_slope = Some(GlideSlope {
        up,
        runway_nm: Some(6.0),
        angle_deg: Some(3.0),
    });
    Inputs {
        course: Some(localizer),
        ..cruise()
    }
}

/// The same the other way along it.
pub(in crate::autopilot::tests) fn back_along_localizer(right_nm: f64) -> Inputs {
    let mut inputs = by_localizer(right_nm, 0.6);
    let track = Track {
        true_track: reads(EAST_DEG + 180.0),
        ground_speed: reads(105.0),
    };
    inputs.heading = heads(MAGNETIC_EAST_DEG + 180.0);
    inputs.ground = says(UnitKind::SatelliteReceiver, track);
    inputs
}

/// The source of the plan has changed itself to that localizer, a little too far beside it to
/// follow it at once.
pub(in crate::autopilot::tests) fn switched(is_past_final_fix: bool, up: f64) -> Inputs {
    let plan = Plan {
        approach: Some(ApproachGuidance::Ils),
        has_changed_to_localizer: true,
        is_past_final_fix,
        ..line(0.0)
    };
    Inputs {
        plan: Some(plan),
        ..by_localizer(1.6, up)
    }
}

pub(in crate::autopilot::tests) fn without_database(mut inputs: Inputs) -> Inputs {
    if let Some(course) = &mut inputs.course {
        course.barred = Some(ReceiverBar::NoDatabase);
    }
    inputs
}

/// Climbing to the selected altitude, which is `below_ft` higher.
pub(in crate::autopilot::tests) fn climbing(below_ft: f64, vs_fpm: f64) -> Inputs {
    let mut inputs = along_plan(0.0);
    climbs(&mut inputs, LEVEL_FT, vs_fpm);
    inputs.selected.altitude_ft = Some(LEVEL_FT + below_ft);
    inputs
}

/// `inputs` with a descent to two thousand feet, and `selected_ft` as the altitude selected.
pub(in crate::autopilot::tests) fn with_descent(
    mut inputs: Inputs,
    above_ft: Option<f64>,
    selected_ft: f64,
) -> Inputs {
    let path = DescentPath {
        end: 3,
        target_ft: 2_000.0,
        is_direct: false,
        goes_on: false,
        above_ft,
        is_near_end: false,
        path_fpm: -550.0,
    };
    inputs.descent = Some(Descent {
        path: Some(path),
        barred: None,
        is_along_plan: true,
    });
    inputs.selected.altitude_ft = Some(selected_ft);
    inputs
}

/// The same where the descent belongs to the deck's own plan, and goes with any mode.
pub(in crate::autopilot::tests) fn with_free_descent(inputs: Inputs) -> Inputs {
    let mut inputs = with_descent(inputs, Some(0.0), 1_500.0);
    if let Some(descent) = &mut inputs.descent {
        descent.is_along_plan = false;
    }
    inputs
}

/// The same on a radial, with a plan that leads all the same.
pub(in crate::autopilot::tests) fn descent_by_receiver() -> Inputs {
    let inputs = Inputs {
        plan: Some(line(0.0)),
        ..on_radial()
    };
    with_free_descent(inputs)
}

/// The same with a course that the crew holds.
pub(in crate::autopilot::tests) fn descent_on_held_course() -> Inputs {
    let mut inputs = with_free_descent(along_plan(0.0));
    if let Some(plan) = &mut inputs.plan {
        plan.is_course_held = true;
    }
    inputs
}

/// Where a descent is so near to its end that this is the next to be captured.
pub(in crate::autopilot::tests) fn end_of_descent() -> Inputs {
    let mut inputs = with_descent(along_plan(0.0), Some(0.0), 1_500.0);
    climbs(&mut inputs, 2_090.0, -600.0);
    if let Some(path) = inputs.descent.as_mut().and_then(|of| of.path.as_mut()) {
        path.is_near_end = true;
    }
    inputs
}

/// On a descent, with the final fix of the approach behind and its glidepath not met.
pub(in crate::autopilot::tests) fn descent_past_final_fix() -> Inputs {
    let mut inputs = with_descent(by_glidepath(0.5), Some(0.0), 1_500.0);
    if let Some(plan) = &mut inputs.plan {
        plan.is_past_final_fix = true;
    }
    inputs
}
