// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Plain inputs, outputs, and settings contract for terrain warning.

use avionics_base::earth::LatLon;
use serde::{Deserialize, Serialize};

/// Which alerts of a given hazard kind are emitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Sensitivity {
    /// Disabled.
    Off,
    /// Warnings only.
    Low,
    /// Warnings and pressing cautions.
    Medium,
    /// All cautions and warnings.
    #[default]
    High,
}

impl Sensitivity {
    /// Whether an alert with `level` and `pressing` passes this sensitivity filter.
    #[must_use]
    pub const fn gives(self, level: AlertLevel, pressing: bool) -> bool {
        let is_warning = matches!(level, AlertLevel::Warning);
        match self {
            Self::Off => false,
            Self::Low => is_warning,
            Self::Medium => is_warning || pressing,
            Self::High => true,
        }
    }
}

/// Vertical clearance below ownship within which terrain and obstacles raise cautions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CautionElevation {
    /// 500 feet below ownship.
    Below500,
    /// 750 feet below ownship.
    Below750,
    /// 1,000 feet below ownship.
    #[default]
    Below1000,
}

impl CautionElevation {
    /// Clearance threshold in feet.
    #[must_use]
    pub const fn ft(self) -> f64 {
        match self {
            Self::Below500 => 500.0,
            Self::Below750 => 750.0,
            Self::Below1000 => 1_000.0,
        }
    }
}

/// Look-ahead time horizon for forward-looking terrain and obstacle checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LookAhead {
    /// 60 seconds ahead.
    #[default]
    Seconds60,
    /// 90 seconds ahead.
    Seconds90,
    /// 120 seconds ahead.
    Seconds120,
}

impl LookAhead {
    /// Horizon in seconds.
    #[must_use]
    pub const fn seconds(self) -> f64 {
        match self {
            Self::Seconds60 => 60.0,
            Self::Seconds90 => 90.0,
            Self::Seconds120 => 120.0,
        }
    }
}

/// Settings controlling terrain, obstacle, and descent-rate alerting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerrainSetup {
    /// Whether terrain alerting is enabled overall.
    pub alerts: bool,
    /// Vertical clearance threshold for cautions.
    pub caution: CautionElevation,
    /// Forward look-ahead time horizon.
    pub look_ahead: LookAhead,
    /// Sensitivity for forward-looking terrain.
    pub ground: Sensitivity,
    /// Sensitivity for forward-looking obstacles.
    pub obstacles: Sensitivity,
    /// Sensitivity for excessive descent rate.
    pub descent_rate: Sensitivity,
    /// Whether a terrain profile view is enabled.
    pub profile: bool,
}

impl Default for TerrainSetup {
    fn default() -> Self {
        Self {
            alerts: true,
            caution: CautionElevation::default(),
            look_ahead: LookAhead::default(),
            ground: Sensitivity::High,
            obstacles: Sensitivity::High,
            descent_rate: Sensitivity::High,
            profile: true,
        }
    }
}

/// Alert severity level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum AlertLevel {
    /// Caution alert.
    Caution,
    /// Immediate warning alert.
    Warning,
}

/// What a terrain hazard alert is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HazardKind {
    /// Terrain ahead.
    Terrain,
    /// An obstacle ahead.
    Obstacle,
    /// Excessive descent rate for height above ground.
    DescentRate,
}

/// Aural phrase associated with a terrain hazard alert.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Call {
    /// Caution: terrain.
    CautionTerrain,
    /// Caution: terrain ahead.
    CautionTerrainAhead,
    /// Warning: terrain, pull up.
    TerrainPullUp,
    /// Pressing warning: terrain, pull up (urgent repeat).
    TerrainTwicePullUp,
    /// Caution: obstacle.
    CautionObstacle,
    /// Caution: obstacle ahead.
    CautionObstacleAhead,
    /// Warning: obstacle, pull up.
    ObstaclePullUp,
    /// Pressing warning: obstacle, pull up (urgent repeat).
    ObstacleTwicePullUp,
    /// Caution: sink rate.
    CautionSinkRate,
    /// Warning: sink rate, pull up.
    SinkRatePullUp,
    /// Pressing warning: pull up.
    PullUp,
}

/// An active terrain, obstacle, or excessive descent rate alert.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HazardAlert {
    /// Hazard category.
    pub kind: HazardKind,
    /// Alert severity.
    pub level: AlertLevel,
    /// More urgent variant within the level (impact vs. clearance caution, or imminent warning).
    pub pressing: bool,
    /// Position of the terrain or obstacle impact point, if known.
    pub at: Option<LatLon>,
}

impl HazardAlert {
    /// Annunciator text for the hazard. Excessive descent rate shares the `TERRAIN` plate.
    #[must_use]
    pub const fn word(&self) -> &'static str {
        match self.kind {
            HazardKind::Terrain | HazardKind::DescentRate => "TERRAIN",
            HazardKind::Obstacle => "OBSTACLE",
        }
    }

    /// Aural call corresponding to this alert.
    #[must_use]
    pub const fn call(&self) -> Call {
        let is_warning = matches!(self.level, AlertLevel::Warning);
        match (self.kind, is_warning, self.pressing) {
            (HazardKind::Terrain, false, false) => Call::CautionTerrain,
            (HazardKind::Terrain, false, true) => Call::CautionTerrainAhead,
            (HazardKind::Terrain, true, false) => Call::TerrainPullUp,
            (HazardKind::Terrain, true, true) => Call::TerrainTwicePullUp,
            (HazardKind::Obstacle, false, false) => Call::CautionObstacle,
            (HazardKind::Obstacle, false, true) => Call::CautionObstacleAhead,
            (HazardKind::Obstacle, true, false) => Call::ObstaclePullUp,
            (HazardKind::Obstacle, true, true) => Call::ObstacleTwicePullUp,
            (HazardKind::DescentRate, false, _) => Call::CautionSinkRate,
            (HazardKind::DescentRate, true, false) => Call::SinkRatePullUp,
            (HazardKind::DescentRate, true, true) => Call::PullUp,
        }
    }

    /// Priority ordering key: sink-rate warning above terrain/obstacle warnings, and
    /// terrain/obstacle cautions above sink-rate caution. Within a tier, pressing ranks higher.
    #[must_use]
    pub const fn urgency(&self) -> (u8, bool) {
        let is_warning = matches!(self.level, AlertLevel::Warning);
        let line = match (self.kind, is_warning) {
            (HazardKind::DescentRate, true) => 3,
            (HazardKind::Terrain | HazardKind::Obstacle, true) => 2,
            (HazardKind::Terrain | HazardKind::Obstacle, false) => 1,
            (HazardKind::DescentRate, false) => 0,
        };
        (line, self.pressing)
    }

    /// Severity regardless of hazard kind.
    #[must_use]
    pub const fn gravity(&self) -> (AlertLevel, bool) {
        (self.level, self.pressing)
    }
}

/// Ownship state needed to evaluate terrain, obstacle, and sink-rate hazards.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Ownship {
    /// Current horizontal position.
    pub at: LatLon,
    /// Ownship geometric or barometric altitude used for clearance, feet MSL.
    pub altitude_ft: Option<f64>,
    /// Height above local terrain, feet, when known.
    pub above_ground_ft: Option<f64>,
    /// True ground track, degrees.
    pub track_deg: f64,
    /// Ground speed, knots.
    pub ground_speed_kt: f64,
    /// Satellite vertical speed, feet per minute, when available.
    pub vertical_fpm: Option<f64>,
    /// Air-data vertical speed used for sink-rate alerting, feet per minute.
    pub air_vs_fpm: f64,
    /// Whether ownship is on the ground.
    pub on_ground: bool,
    /// Whether the terrain database or monitor has failed.
    pub terrain_failed: bool,
}

/// Raw result of one forward-looking terrain and obstacle scan.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LookOutcome {
    /// Whether the scan terminated at a runway being approached.
    pub to_runway: bool,
    /// Most urgent active hazard found by this scan.
    pub alert: Option<HazardAlert>,
    /// Whether the ground track crossed terrain with no known elevation.
    pub uncharted: bool,
}

/// Result of one stateful [`crate::TerrainState::step`] or [`crate::TerrainState::evaluate`] update.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StepOutcome {
    /// Standing hazard alert after hysteresis and inhibition.
    pub alert: Option<HazardAlert>,
    /// One-shot or repeated aural call due on this step.
    pub call: Option<Call>,
    /// Continuous pull-up warning call while an unsilenced warning stands.
    pub pull_up: Option<Call>,
    /// Whether the track crosses uncharted terrain.
    pub uncharted: bool,
    /// Whether the look ended at an approached runway.
    pub to_runway: bool,
}
