// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the modes do by themselves, and when.

use core::time::Duration;

use serde::{Deserialize, Serialize};

use super::{Asked, Installation, MissingDescentRule, MissingRule, Named, Pair};

/// The steepest attitude in which the servos take or keep the controls, either way.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SteepestAttitude {
    /// The pitch.
    pub pitch_deg: f64,
    /// The bank.
    pub bank_deg: f64,
}

/// Where a mode that waits for a course becomes active.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CourseCapture {
    /// As far from the course as the turn onto it is wide, and within one dot of it at the latest.
    Ahead,
    /// Within one dot of it, and not before.
    Near,
}

/// When a descent is met again that another mode has interrupted. The key pressed twice does not
/// wait for this.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DescentMet {
    /// So long after the interruption. None: at any time.
    pub after: Option<Duration>,
    /// The aircraft has once been farther from the path than this since,
    pub beyond_ft: f64,
    /// and is now as near to it as this.
    pub within_ft: f64,
}

/// What becomes of a descent of the plan. One that is lost gives way to
/// [`Vertical::Pitch`](crate::modes::Vertical::Pitch) and is armed again, as long as nothing
/// [bars](crate::inputs::DescentBar) that. It is met again [within](DescentMet::within_ft) the
/// same distance as one that was interrupted, and counts as one that has been far enough away.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DescentRules {
    /// When it is met again.
    pub met_again: DescentMet,
    /// It is lost when its deviation changes at once by more than this, and is then more than this,
    /// to either side. Both have to hold: when 190 feet above the path become 20 below it, it is
    /// flown on. None: it is flown on, however the path moves.
    pub jump_ft: Option<f64>,
    /// It is lost when the aircraft is farther than this from its path, to either side, while the
    /// airspeed is at the [fast limit](super::FastLimit::from_kt) or over it. Where that limit acts
    /// this goes on until it has let go. It holds with the director alone too, for a pilot who
    /// flies by hand, even where the limit itself acts for the autopilot only. None: it is flown
    /// on, however fast.
    pub lost_when_fast_ft: Option<f64>,
    /// It is lost when a display goes dark and another one shows both, but not where it is
    /// [direct](crate::inputs::DescentPath::is_direct). It is met again like one that was
    /// interrupted. That is assumed: the aircraft is still on its path, and would take it up again
    /// at once.
    pub ends_with_display: bool,
    /// Where one has led to its altitude and the plan
    /// [goes on](crate::inputs::DescentPath::goes_on) to another, the next one is armed by itself
    /// as [`Vertical::Altitude`](crate::modes::Vertical::Altitude) begins there. Otherwise the crew
    /// presses the key again for each.
    pub arms_next: bool,
    /// When the crew changes its [altitude](crate::inputs::DescentPath::target_ft) while
    /// [`Vertical::DescentCapture`](crate::modes::Vertical::DescentCapture) leads there, that gives
    /// way to [`Vertical::Pitch`](crate::modes::Vertical::Pitch), and the descent is armed again.
    /// Otherwise the aircraft levels off at the altitude that was captured.
    pub ends_when_changed: bool,
    /// The key arms it while it is [barred](crate::inputs::DescentBar) by what can pass by itself,
    /// and it is met only once that has passed. Otherwise the key is refused.
    pub is_armed_while_barred: bool,
}

/// What becomes of an [arc](crate::inputs::Plan::arc) of the plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ArcRules {
    /// It is flown to its end first while [`Lateral::Localizer`](crate::modes::Lateral::Localizer)
    /// or [`Lateral::VorApproach`](crate::modes::Lateral::VorApproach) is armed, even where the
    /// course of that is within one dot already. Otherwise that course is captured from an arc as
    /// from any other leg.
    pub is_flown_out: bool,
    /// Once the crew has left it for a heading or a bank of their own, it is flown again only after
    /// its leg was activated anew. Until then the key for the course arms
    /// [`Lateral::Gps`](crate::modes::Lateral::Gps), which waits for that or for the next leg.
    /// Otherwise the key takes the arc up again as any other leg.
    pub ends_when_left: bool,
}

/// Going around.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GoAround {
    /// The pitch, for the takeoff too.
    pub pitch_deg: f64,
    /// The autopilot stays engaged and flies it. Otherwise the button disconnects it.
    pub stays_engaged: bool,
    /// It is one mode of both axes: what ends it for one ends it for the other, which goes on in
    /// [`Lateral::Roll`](crate::modes::Lateral::Roll) or
    /// [`Vertical::Pitch`](crate::modes::Vertical::Pitch). The wheel and the button to steer by
    /// hand end it for both, and both go on in these. Otherwise the other axis goes on with it, and
    /// the wheel is refused.
    pub is_one_mode: bool,
}

/// What the modes do by themselves, and when.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rules {
    /// Where a course is captured.
    pub course_capture: CourseCapture,
    /// A mode that follows a radial ends like any other when it loses the signal. Otherwise it is
    /// armed again, for the station can come back. Where
    /// [another one is tuned](crate::keys::Event::StationTuned) it is armed again either way.
    pub radial_ends_with_signal: bool,
    /// What the approach key has chosen gives way to
    /// [`Lateral::Roll`](crate::modes::Lateral::Roll) with the wings level when the crew chooses
    /// [`Event::VectorsToFinal`](crate::keys::Event::VectorsToFinal). Otherwise nothing follows
    /// from that.
    pub approach_ends_with_vectors: bool,
    /// An arc of the plan.
    pub arc: ArcRules,
    /// A descent of the plan.
    pub descent: DescentRules,
    /// [`Vertical::Airspeed`](crate::modes::Vertical::Airspeed) does not lead away from the
    /// selected altitude. Where the airspeed asks for that, the aircraft flies level until the
    /// power or the airspeed that is kept has changed. Otherwise it follows the airspeed whichever
    /// way that leads.
    pub airspeed_never_leads_away: bool,
    /// Going around.
    pub go_around: GoAround,
    /// The autopilot disconnects by itself when the display with the flight instruments goes dark,
    /// though [another one shows them](crate::inputs::Displays::Shared).
    pub disconnects_with_flight_display: bool,
}

impl SteepestAttitude {
    pub(super) const fn values(&self) -> [Named; 2] {
        [
            ("steepest.pitch_deg", self.pitch_deg),
            ("steepest.bank_deg", self.bank_deg),
        ]
    }

    pub(super) fn contradictions(&self, of: &Installation) -> [Pair; 2] {
        let pitch = of.ranges.pitch_deg;
        let flown = pitch.greatest.max(-pitch.least);
        [
            (
                self.pitch_deg <= flown || self.pitch_deg >= 90.0,
                ["steepest.pitch_deg", "ranges.pitch_deg"],
            ),
            (
                self.bank_deg <= of.banks.greatest_deg || self.bank_deg >= 180.0,
                ["steepest.bank_deg", "banks.greatest_deg"],
            ),
        ]
    }
}

impl Rules {
    pub(super) fn values(&self) -> impl Iterator<Item = Named> + use<> {
        let met = self.descent.met_again;
        let left_out = [
            ("rules.descent.jump_ft", self.descent.jump_ft),
            (
                "rules.descent.lost_when_fast_ft",
                self.descent.lost_when_fast_ft,
            ),
        ];
        let values = [
            ("rules.descent.met_again.beyond_ft", met.beyond_ft),
            ("rules.descent.met_again.within_ft", met.within_ft),
            ("rules.go_around.pitch_deg", self.go_around.pitch_deg),
        ];
        let given = left_out.into_iter();
        let given = given.filter_map(|(name, value)| Some((name, value?)));
        values.into_iter().chain(given)
    }

    pub(super) fn contradictions(&self, of: &Installation) -> [Pair; 4] {
        let met = self.descent.met_again;
        let pitch = self.go_around.pitch_deg;
        let range = of.ranges.pitch_deg;
        [
            (
                met.within_ft <= 0.0 || met.within_ft > met.beyond_ft,
                [
                    "rules.descent.met_again.within_ft",
                    "rules.descent.met_again.beyond_ft",
                ],
            ),
            (
                self.descent.jump_ft.is_some_and(|ft| ft <= 0.0),
                ["rules.descent.jump_ft", "a jump"],
            ),
            (
                // It would be met where it is lost.
                self.descent
                    .lost_when_fast_ft
                    .is_some_and(|ft| ft < met.within_ft),
                [
                    "rules.descent.lost_when_fast_ft",
                    "rules.descent.met_again.within_ft",
                ],
            ),
            (
                pitch < range.least || pitch > range.greatest,
                ["rules.go_around.pitch_deg", "ranges.pitch_deg"],
            ),
        ]
    }

    pub(super) fn missing(&self) -> [Asked; 14] {
        let descent = self.descent;
        [
            (
                self.course_capture == CourseCapture::Near,
                MissingRule::CourseNearOnly,
            ),
            (
                self.radial_ends_with_signal,
                MissingRule::RadialEndsWithSignal,
            ),
            (
                self.approach_ends_with_vectors,
                MissingRule::ApproachEndsWithVectors,
            ),
            (self.arc.is_flown_out, MissingRule::ArcFlownOut),
            (self.arc.ends_when_left, MissingRule::ArcOnceLeft),
            (
                descent.met_again.after.is_some(),
                MissingRule::Descent(MissingDescentRule::AfterTime),
            ),
            (
                descent.jump_ft.is_some(),
                MissingRule::Descent(MissingDescentRule::LostByJump),
            ),
            (
                descent.ends_with_display,
                MissingRule::Descent(MissingDescentRule::LostWithDisplay),
            ),
            (
                descent.arms_next,
                MissingRule::Descent(MissingDescentRule::NextArmed),
            ),
            (
                descent.ends_when_changed,
                MissingRule::Descent(MissingDescentRule::Changed),
            ),
            (
                descent.is_armed_while_barred,
                MissingRule::Descent(MissingDescentRule::ArmedWhileBarred),
            ),
            (
                self.airspeed_never_leads_away,
                MissingRule::AirspeedNeverAway,
            ),
            (self.go_around.is_one_mode, MissingRule::GoAroundAsOne),
            (
                self.disconnects_with_flight_display,
                MissingRule::DisconnectedWithDisplay,
            ),
        ]
    }
}
