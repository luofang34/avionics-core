// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Two decks as they are, and ways to spoil them.

use core::time::Duration;

use super::super::*;
use crate::modes::{Vertical, VerticalModes};
use crate::shown::SetBack;

/// A deck whose rules are all written.
pub(crate) const FIRST: Installation = Installation {
    fitted: Fitted {
        level_key: true,
        track_mode: true,
        yaw_damper: false,
        bank_knob: true,
        back_course_key: false,
        vor_approach: false,
        takeoff_mode: true,
        glide: true,
        steering_by_hand: false,
    },
    ranges: Ranges {
        pitch_deg: Range {
            least: -15.0,
            greatest: 20.0,
            step: 0.5,
        },
        vertical_speed_fpm: Range {
            least: -2_000.0,
            greatest: 2_000.0,
            step: 100.0,
        },
        airspeed_kt: Range {
            least: 60.0,
            greatest: 153.0,
            step: 1.0,
        },
        altitude_by_wheel: Some(WheelAltitude {
            step_ft: 10.0,
            most_ft: 200.0,
        }),
        airspeed_on_ground: AirspeedOnGround::Fixed(74.0),
    },
    steepest: SteepestAttitude {
        pitch_deg: 50.0,
        bank_deg: 75.0,
    },
    banks: BankLimits {
        greatest_deg: 30.0,
        roll_hold: RollHold {
            from_deg: 6.0,
            to_deg: 20.0,
        },
        to_heading: TurnBank::StandardRate,
        onto_course: TurnBank::StandardRate,
        along_course: TurnBank::StandardRate,
        by_navigator_deg: Some(25.0),
    },
    rules: Rules {
        course_capture: CourseCapture::Ahead,
        radial_ends_with_signal: false,
        approach_ends_with_vectors: false,
        arc: ArcRules {
            is_flown_out: false,
            ends_when_left: false,
        },
        descent: DescentRules {
            met_again: DescentMet {
                after: None,
                beyond_ft: 50.0,
                within_ft: 50.0,
            },
            jump_ft: None,
            lost_when_fast_ft: Some(200.0),
            ends_with_display: false,
            arms_next: false,
            ends_when_changed: false,
            is_armed_while_barred: false,
        },
        airspeed_never_leads_away: false,
        go_around: GoAround {
            pitch_deg: 7.0,
            stays_engaged: true,
            is_one_mode: false,
        },
        disconnects_with_flight_display: false,
    },
    alerts: AlertTimes {
        flash: Duration::from_secs(5),
        tone: None,
        test: TestTimes {
            runs: Duration::from_secs(8),
            fails_after: None,
            fails_by_button: false,
        },
        switch_stuck_after: None,
    },
    speeds: SpeedLimits {
        slow: Some(SlowLimit {
            rule: SlowRule {
                told_at_kt: 60.0,
                told_ahead: None,
                begins: SlowSign::Airspeed(60.0),
                ends: SlowEnd::Airspeed(65.0),
                sets_back: None,
            },
            critical: None,
        }),
        fast: FastLimit {
            from_kt: 153.0,
            until_kt: 148.0,
            modes: VerticalModes::ALL,
            by_hand: false,
        },
    },
    stability: Some(Stability {
        watches_above_ft: 500.0,
        ends_below_ft: 200.0,
        in_flight: None,
        keeps_greatest: true,
        bank_deg: PushLimit {
            from: 45.0,
            full: 60.0,
            until: 30.0,
        },
        nose_up_deg: PushLimit {
            from: 20.0,
            full: 25.0,
            until: 15.0,
        },
        nose_down_deg: PushLimit {
            from: -15.0,
            full: -20.0,
            until: -10.0,
        },
        slow: SlowPush::Airspeed {
            limit_kt: PushLimit {
                from: 50.0,
                full: 45.0,
                until: 55.0,
            },
            after: Duration::ZERO,
        },
        fast_kt: PushLimit {
            from: 164.0,
            full: 169.0,
            until: 159.0,
        },
        level: LevelRule {
            after: Duration::from_secs(10),
            within: Duration::from_secs(20),
            counts_slow: true,
            heights: Some(LevelHeights {
                above_ft: 2_000.0,
                below_ft: 1_500.0,
            }),
        },
        off_after: Some(Duration::from_secs(5)),
    }),
    effort: None,
    trim_rate: TrimRate::Full,
};

const CRITICAL: VerticalModes = VerticalModes::NONE
    .and(Vertical::Altitude)
    .and(Vertical::Glideslope)
    .and(Vertical::Glidepath)
    .and(Vertical::GoAround)
    .and(Vertical::Airspeed);

const FAST: VerticalModes = VerticalModes::NONE
    .and(Vertical::Pitch)
    .and(Vertical::VerticalSpeed)
    .and(Vertical::Airspeed)
    .and(Vertical::Descent)
    .and(Vertical::SelectedCapture)
    .and(Vertical::DescentCapture);

/// A deck that asks for every rule that is missing. Where its guide gives no figure the figure is
/// assumed: the greatest pushes for the bank and the airspeed, the effort and the rates of the
/// trim.
pub(super) const SECOND: Installation = Installation {
    fitted: Fitted {
        level_key: false,
        track_mode: false,
        yaw_damper: false,
        bank_knob: false,
        back_course_key: true,
        vor_approach: true,
        takeoff_mode: false,
        glide: false,
        steering_by_hand: true,
    },
    ranges: Ranges {
        pitch_deg: FIRST.ranges.pitch_deg,
        vertical_speed_fpm: Range {
            least: -2_000.0,
            greatest: 1_500.0,
            step: 100.0,
        },
        airspeed_kt: Range {
            least: 70.0,
            greatest: 160.0,
            step: 1.0,
        },
        altitude_by_wheel: None,
        airspeed_on_ground: AirspeedOnGround::Present,
    },
    steepest: FIRST.steepest,
    banks: BankLimits {
        greatest_deg: 22.0,
        roll_hold: RollHold {
            from_deg: 6.0,
            to_deg: 22.0,
        },
        to_heading: TurnBank::Most(22.0),
        onto_course: TurnBank::Most(22.0),
        along_course: TurnBank::Most(10.0),
        by_navigator_deg: Some(22.0),
    },
    rules: Rules {
        course_capture: CourseCapture::Near,
        radial_ends_with_signal: true,
        approach_ends_with_vectors: true,
        arc: ArcRules {
            is_flown_out: true,
            ends_when_left: true,
        },
        descent: DescentRules {
            met_again: DescentMet {
                after: Some(Duration::from_secs(10)),
                beyond_ft: 250.0,
                within_ft: 200.0,
            },
            jump_ft: Some(200.0),
            lost_when_fast_ft: Some(200.0),
            ends_with_display: true,
            arms_next: true,
            ends_when_changed: true,
            is_armed_while_barred: true,
        },
        airspeed_never_leads_away: true,
        go_around: GoAround {
            pitch_deg: 7.0,
            stays_engaged: true,
            is_one_mode: true,
        },
        disconnects_with_flight_display: true,
    },
    alerts: AlertTimes {
        flash: Duration::from_secs(5),
        tone: Some(Duration::from_secs(3)),
        test: TestTimes {
            runs: Duration::from_secs(8),
            fails_after: Some(Duration::from_secs(60)),
            fails_by_button: true,
        },
        switch_stuck_after: Some(Duration::from_secs(3)),
    },
    speeds: SpeedLimits {
        slow: Some(SlowLimit {
            rule: SlowRule {
                told_at_kt: 61.0,
                told_ahead: Some(Duration::from_secs(6)),
                begins: SlowSign::Airspeed(61.0),
                ends: SlowEnd::Airspeed(61.0),
                sets_back: Some(SetBack::Vertical),
            },
            critical: Some(CriticalModes {
                modes: CRITICAL,
                rule: SlowRule {
                    told_at_kt: 61.0,
                    told_ahead: Some(Duration::from_secs(6)),
                    begins: SlowSign::StallWarning,
                    ends: SlowEnd::AboveWarning(2.0),
                    sets_back: Some(SetBack::Both),
                },
            }),
        }),
        fast: FastLimit {
            from_kt: 175.0,
            until_kt: 175.0,
            modes: FAST,
            by_hand: true,
        },
    },
    stability: Some(Stability {
        watches_above_ft: 200.0,
        ends_below_ft: 200.0,
        in_flight: Some(InFlight {
            ground_speed_kt: 30.0,
            true_airspeed_kt: 50.0,
        }),
        keeps_greatest: false,
        bank_deg: PushLimit {
            from: 45.0,
            full: 60.0,
            until: 30.0,
        },
        nose_up_deg: PushLimit {
            from: 19.0,
            full: 24.0,
            until: 14.0,
        },
        nose_down_deg: PushLimit {
            from: -17.0,
            full: -22.0,
            until: -12.0,
        },
        slow: SlowPush::StallWarning {
            strength: 1.0,
            after: Duration::from_millis(500),
        },
        fast_kt: PushLimit {
            from: 175.0,
            full: 180.0,
            until: 175.0,
        },
        level: LevelRule {
            after: Duration::from_secs(10),
            within: Duration::from_secs(20),
            counts_slow: false,
            heights: None,
        },
        off_after: None,
    }),
    effort: Some(Effort {
        share: 0.5,
        after: Duration::from_secs(5),
    }),
    trim_rate: TrimRate::ByAirspeed([
        TrimPoint {
            airspeed_kt: 70.0,
            rate: 1.0,
        },
        TrimPoint {
            airspeed_kt: 110.0,
            rate: 0.7,
        },
        TrimPoint {
            airspeed_kt: 160.0,
            rate: 0.4,
        },
    ]),
};
