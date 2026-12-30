// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The values of a row, by which they become what they were read from.

use avionics_base::legs::Side;
use avionics_base::navdata::ApproachGuidance;
use avionics_base::readings::{
    AirData, Airframe, Attitude, Axis, Failure, Heading, Message, Quantity, Range, Reading, Servo,
    Track, TrimSwitch, UnitKind, Variation, Yoke,
};
use avionics_base::time::Time;

use super::Recording;
use crate::inputs::{
    AboveGround, Controller, Course, Descent, DescentBar, DescentPath, Displays, GlideSlope,
    Glidepath, Guide, Inputs, Plan, ReceiverBar, Selected, Servos, Steering, Units, WorkedOut,
};

/// A row of a recording that is read `now`.
pub(super) struct Row<'a> {
    pub(super) of: &'a Recording,
    pub(super) row: usize,
    pub(super) now: Time,
}

impl Row<'_> {
    fn value(&self, name: &str) -> Option<f64> {
        self.of.value(name, self.row)
    }

    fn number(&self, name: &str) -> f64 {
        self.value(name).expect(name)
    }

    fn holds(&self, name: &str) -> bool {
        self.value(name) == Some(1.0)
    }

    fn reads<Q: Quantity>(&self, name: &str) -> Reading<Q> {
        let range = Range::new(-1.0e6, 1.0e6).unwrap();
        let value = self.value(name);
        value.map_or_else(Reading::no_data, |value| Reading::measured(value, range))
    }

    fn told(&self, name: &str) -> Reading<bool> {
        Reading::told(self.holds(name))
    }

    fn says<T>(&self, kind: UnitKind, body: T) -> Option<Message<T>> {
        Some(Message::measured(self.now, kind, 1, body))
    }

    pub(super) fn inputs(&self) -> Inputs {
        let attitude = Attitude {
            pitch: self.reads("pitch_deg"),
            bank: self.reads("bank_deg"),
            ..Attitude::default()
        };
        let heading = Heading {
            magnetic: self.reads("heading_deg"),
            ..Heading::default()
        };
        let ground = Track {
            true_track: self.reads("track_deg"),
            ground_speed: self.reads("ground_speed_kt"),
        };
        let airframe = Airframe {
            on_ground: self.told("on_ground"),
            ..Airframe::default()
        };
        let above_ground = AboveGround {
            height: self.reads("above_ground_ft"),
        };
        let variation = Variation {
            east: self.reads("variation_deg"),
        };
        let inputs = Inputs {
            attitude: self.says(UnitKind::Attitude, attitude),
            heading: self.says(UnitKind::Magnetometer, heading),
            ground: self.says(UnitKind::SatelliteReceiver, ground),
            airframe: self.says(UnitKind::Airframe, airframe),
            servos: self.servos(),
            yoke: self.says(UnitKind::Yoke, self.yoke()),
            above_ground: self.says(UnitKind::SatelliteReceiver, above_ground),
            variation: self.says(UnitKind::SatelliteReceiver, variation),
            is_place_trusted: true,
            units: self.units(),
            course: Some(self.course()),
            plan: Some(self.plan()),
            descent: self.descent(),
            selected: Selected {
                altitude_ft: self.value("selected_ft"),
                heading_deg: self.number("bug_deg"),
                heading_turn_deg: self.number("bug_turn_deg"),
            },
            ..Inputs::default()
        };
        self.with_air(inputs)
    }

    fn with_air(&self, inputs: Inputs) -> Inputs {
        let air = AirData {
            airspeed: self.reads("airspeed_kt"),
            vertical_speed: self.reads("climb_fpm"),
            ..AirData::default()
        };
        let worked_out = WorkedOut {
            altitude: self.reads("altitude_ft"),
            true_airspeed: self.reads("true_airspeed_kt"),
            acceleration: self.reads("acceleration_kt_s"),
        };
        Inputs {
            air: self.says(UnitKind::AirData, air),
            worked_out: self.says(UnitKind::AirData, worked_out),
            ..inputs
        }
    }

    fn servos(&self) -> Servos {
        let servo = |axis, is_ready| {
            let body = Servo {
                is_ready,
                ..Servo::default()
            };
            self.says(UnitKind::Servo(axis), body)
        };
        let are_ready = self.told("servos_ready");
        let trims = if self.holds("trim_ready") {
            Reading::told(true)
        } else {
            Reading::failed(Failure::Told)
        };
        Servos {
            roll: servo(Axis::Roll, are_ready),
            pitch: servo(Axis::Pitch, are_ready),
            yaw: servo(Axis::Yaw, are_ready),
            pitch_trim: servo(Axis::PitchTrim, trims),
        }
    }

    fn yoke(&self) -> Yoke {
        let switch = TrimSwitch {
            arm: self.holds("trim_armed"),
            up: false,
            down: false,
        };
        Yoke {
            disconnect: self.told("disconnect_held"),
            trim: Reading::told(switch),
            ..Yoke::default()
        }
    }

    fn units(&self) -> Units {
        Units {
            autopilot: if self.holds("powered") {
                Controller::Works
            } else {
                Controller::Unpowered
            },
            displays: if self.holds("lit") {
                Displays::Own
            } else {
                Displays::Dark
            },
        }
    }

    fn course(&self) -> Course {
        let glide_slope = self.value("slope_up").map(|up| GlideSlope {
            up,
            runway_nm: self.value("runway_nm"),
            angle_deg: self.value("slope_deg"),
        });
        Course {
            guide: guide(self.number("guide")),
            course_deg: self.number("course_deg"),
            needle: self.value("needle"),
            beside_nm: self.value("beside_nm"),
            station_nm: self.value("station_nm"),
            is_heading: self.holds("is_heading"),
            barred: self.holds("no_position").then_some(ReceiverBar::NoPosition),
            glide_slope,
        }
    }

    fn steering(&self) -> Option<Steering> {
        if let Some(course_deg) = self.value("line_deg") {
            return Some(Steering::Line {
                course_deg,
                beside_nm: self.number("line_beside_nm"),
                bend_nm: self.value("bend_nm"),
            });
        }
        let left = |side: f64| if side == 0.0 { Side::Left } else { Side::Right };
        let heading_deg = self.value("led_heading_deg")?;
        let side = self.value("led_side").map(left);
        Some(Steering::Heading { heading_deg, side })
    }

    fn plan(&self) -> Plan {
        let glidepath = self.value("glidepath_up").map(|up| Glidepath {
            up,
            up_ft: self.number("glidepath_up_ft"),
            path_fpm: self.number("glidepath_fpm"),
        });
        Plan {
            steering: self.steering(),
            steers_by_bank: self.holds("by_bank"),
            arc: None,
            approach: self.value("approach").map(approach),
            glidepath,
            is_glidepath_lost: self.holds("glidepath_lost"),
            is_localizer_ahead: self.holds("localizer_ahead"),
            has_changed_to_localizer: self.holds("changed_to_localizer"),
            is_past_final_fix: self.holds("past_final_fix"),
            is_suspended: self.holds("suspended"),
            is_course_held: self.holds("course_held"),
        }
    }

    fn descent(&self) -> Option<Descent> {
        let barred = bar(self.value("descent_barred")?);
        let path = self.value("descent_ft").map(|target_ft| DescentPath {
            end: self.number("descent_end") as u32,
            target_ft,
            is_direct: false,
            goes_on: false,
            above_ft: self.value("descent_above_ft"),
            is_near_end: self.holds("descent_near_end"),
            path_fpm: self.number("descent_fpm"),
        });
        Some(Descent {
            path,
            barred,
            is_along_plan: self.holds("descent_along_plan"),
        })
    }
}

/// The source of the course by its number.
fn guide(number: f64) -> Guide {
    match number {
        0.0 => Guide::Gps,
        1.0 => Guide::Vor,
        2.0 => Guide::Localizer,
        other => panic!("no source {other}"),
    }
}

/// What the approach gives by its number.
fn approach(number: f64) -> ApproachGuidance {
    let all = [
        ApproachGuidance::Lnav,
        ApproachGuidance::LnavPlusV,
        ApproachGuidance::LnavVnav,
        ApproachGuidance::Lp,
        ApproachGuidance::LpPlusV,
        ApproachGuidance::Lpv,
        ApproachGuidance::Ils,
        ApproachGuidance::Localizer,
        ApproachGuidance::Vor,
        ApproachGuidance::Ndb,
        ApproachGuidance::Visual,
    ];
    all[number as usize]
}

/// Why the descent cannot be flown by its number, and nothing at zero.
fn bar(number: f64) -> Option<DescentBar> {
    let all = [
        DescentBar::NoGuidance,
        DescentBar::BesidePlan,
        DescentBar::AcrossPlan,
        DescentBar::LegWithoutPath,
        DescentBar::NoAltitude,
    ];
    (number as usize).checked_sub(1).map(|at| all[at])
}
