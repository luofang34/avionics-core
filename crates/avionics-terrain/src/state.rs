// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Stateful hysteresis, silence, and repeat timing for terrain warnings.

use avionics_base::earth::LatLon;
use avionics_base::memory::List;
use avionics_base::navdata::NavDb;

use crate::look::{is_wanted, look};
use crate::types::{
    AlertLevel, Call, HazardAlert, HazardKind, LookOutcome, Ownship, StepOutcome, TerrainSetup,
};

/// Seconds a behind-runway alert is held while descending on a runway glide path.
pub const KEPT_S: f64 = 15.0;
/// Seconds between repeated caution voice calls.
pub const REPEAT_S: f64 = 7.0;
/// Distinct `(urgency line 0..=3, pressing bool)` slots.
const MAX_TOLD: usize = 8;

/// Tracks active terrain alert, silence state, hysteresis, and voice repeat timer without
/// allocation.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TerrainState {
    alert: Option<HazardAlert>,
    silenced: bool,
    uncharted: bool,
    since_voice_s: f64,
    told: List<(HazardAlert, f64), MAX_TOLD>,
    kept: Option<(HazardAlert, f64)>,
}

impl TerrainState {
    /// Creates an idle terrain alert tracker.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            alert: None,
            silenced: false,
            uncharted: false,
            since_voice_s: 0.0,
            told: List::new(),
            kept: None,
        }
    }

    /// Standing alert, if any.
    #[must_use]
    pub const fn alert(&self) -> Option<HazardAlert> {
        self.alert
    }

    /// Whether the standing alert has been silenced by the crew.
    #[must_use]
    pub const fn is_silenced(&self) -> bool {
        self.silenced
    }

    /// Whether the last scan crossed uncharted terrain.
    #[must_use]
    pub const fn is_uncharted_ahead(&self) -> bool {
        self.uncharted
    }

    /// Continuous pull-up warning call while an unsilenced warning stands.
    #[must_use]
    pub fn pull_up(&self) -> Option<Call> {
        self.alert
            .filter(|alert| alert.level == AlertLevel::Warning && !self.silenced)
            .map(|alert| alert.call())
    }

    /// Silences the standing terrain alert until a worse or higher-urgency alert arrives.
    pub fn silence(&mut self) {
        self.silenced = self.alert.is_some();
        if let Some(seen) = self.alert {
            self.told.retain(|(told, _)| told.level <= seen.level);
        }
    }

    /// Runs a forward-looking scan and updates alert state for `since_s` elapsed seconds.
    pub fn step(
        &mut self,
        ownship: &Ownship,
        user_airports: &[LatLon],
        setup: &TerrainSetup,
        db: &dyn NavDb,
        since_s: f64,
    ) -> StepOutcome {
        let outcome = look(ownship, user_airports, setup, db);
        self.evaluate(&outcome, setup, since_s)
    }

    /// Updates alert state from an already-computed [`LookOutcome`].
    pub fn evaluate(
        &mut self,
        outcome: &LookOutcome,
        setup: &TerrainSetup,
        since_s: f64,
    ) -> StepOutcome {
        self.uncharted = outcome.uncharted;
        let found = self.steadied(outcome, setup, since_s);
        let call = self.apply(found, since_s);
        StepOutcome {
            alert: self.alert,
            call,
            pull_up: self.pull_up(),
            uncharted: self.uncharted,
            to_runway: outcome.to_runway,
        }
    }

    fn steadied(
        &mut self,
        outcome: &LookOutcome,
        setup: &TerrainSetup,
        since_s: f64,
    ) -> Option<HazardAlert> {
        if !outcome.to_runway {
            let ahead = |alert: &HazardAlert| alert.kind != HazardKind::DescentRate;
            self.kept = outcome.alert.filter(ahead).map(|alert| (alert, 0.0));
            return outcome.alert;
        }
        self.kept = self
            .kept
            .map(|(alert, age_s)| (alert, age_s + since_s))
            .filter(|(alert, age_s)| *age_s < KEPT_S && is_wanted(setup, alert));
        let outdoes = |kept: &HazardAlert| {
            outcome.alert.is_none_or(|found| {
                kept.urgency() > found.urgency() && kept.gravity() > found.gravity()
            })
        };
        self.kept
            .map(|(alert, _)| alert)
            .filter(outdoes)
            .or(outcome.alert)
    }

    fn apply(&mut self, found: Option<HazardAlert>, since_s: f64) -> Option<Call> {
        let prev = self.alert;
        self.alert = found;
        self.since_voice_s += since_s;
        for (_, age_s) in self.told.iter_mut() {
            *age_s += since_s;
        }
        self.told.retain(|(_, age_s)| *age_s < REPEAT_S);
        let is_news = found.is_some_and(|found| {
            if self.told.is_empty() {
                return prev.is_none_or(|prev| {
                    found.gravity() > prev.gravity() || found.urgency() > prev.urgency()
                });
            }
            let graver = self
                .told
                .items()
                .iter()
                .all(|(told, _)| found.gravity() > told.gravity());
            let higher = self
                .told
                .items()
                .iter()
                .all(|(told, _)| found.urgency() > told.urgency());
            graver || higher
        });
        if let Some(found) = found {
            self.told
                .retain(|(told, _)| told.urgency() != found.urgency());
            if self.told.push((found, 0.0)).is_err() {
                // Bounded to MAX_TOLD distinct urgency slots.
            }
        }
        self.silenced = self.silenced && found.is_some() && !is_news;
        let pull_up = self.pull_up();
        let is_due = pull_up.is_none() && self.since_voice_s >= REPEAT_S;
        let mut call = None;
        if let Some(alert) = found
            && (is_news || is_due)
            && !self.silenced
        {
            self.since_voice_s = 0.0;
            call = Some(alert.call());
        }
        if pull_up.is_some() {
            self.since_voice_s = 0.0;
        }
        call
    }
}
