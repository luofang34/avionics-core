// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Airspaces.

use serde::{Deserialize, Serialize};

/// The class of an airspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AirspaceClass {
    /// Class B or a terminal manoeuvring area.
    B,
    /// Class C or a terminal control area.
    C,
    /// Class D.
    D,
    /// A restricted area.
    Restricted,
    /// A prohibited area.
    Prohibited,
    /// A warning area, over international waters.
    Warning,
    /// An alert area.
    Alert,
    /// A military operations area.
    Military,
    /// Class A.
    A,
    /// Class E that a chart outlines.
    E,
    /// A terminal radar service area.
    RadarService,
    /// The ring round a class B in which a transponder must tell its altitude.
    ModeCVeil,
    /// A radar area.
    Radar,
    /// A traffic zone of an airport.
    TrafficZone,
    /// A traffic zone of a military airport.
    MilitaryZone,
    /// An air defence identification zone.
    Identification,
    /// Any other.
    Other,
    /// An airway that is controlled airspace, as in Europe.
    EuroAirway,
}

impl AirspaceClass {
    /// What it is called in lists and beside the pointer.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::B => "Class B",
            Self::C => "Class C",
            Self::D => "Class D",
            Self::Restricted => "Restricted",
            Self::Prohibited => "Prohibited",
            Self::Warning => "Warning",
            Self::Alert => "Alert",
            Self::Military => "MOA",
            Self::A => "Class A",
            Self::E => "Class E",
            Self::RadarService => "TRSA",
            Self::ModeCVeil => "Mode C Veil",
            Self::Radar => "Radar Area",
            Self::TrafficZone => "ATZ/TIZ",
            Self::MilitaryZone => "MATZ",
            Self::Identification => "ADIZ",
            Self::Other => "Other",
            Self::EuroAirway => "Airway",
        }
    }
}

/// Which airspace it is, for questions about it later. It is good for one edition: another one
/// answers [`NavDbError::OtherEdition`](super::NavDbError::OtherEdition).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AirspaceId {
    /// The number the database gave its edition when it was opened, never given twice in a run.
    pub edition: u32,
    /// Its number in that edition.
    pub number: u32,
}

/// A vertical limit of an airspace in the words in which it is published.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum PublishedLimit {
    /// So many feet above mean sea level.
    AboveSea(f64),
    /// So many feet above the ground beneath the aircraft.
    AboveGround(f64),
    /// A flight level, hundreds of feet with the altimeter at standard pressure.
    FlightLevel(u16),
    /// The ground itself.
    Surface,
    /// There is none: the airspace goes on.
    Unlimited,
    /// The database does not say.
    Untold,
}

/// A vertical limit of an airspace.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Limit {
    /// As it is published.
    pub published: PublishedLimit,
    /// Its height above mean sea level, feet. None: there is no limit, or nobody can tell how high
    /// the ground is there.
    pub above_sea_ft: Option<f64>,
}

impl Limit {
    /// One that is published above mean sea level.
    #[must_use]
    pub const fn above_sea(feet: f64) -> Self {
        Self {
            published: PublishedLimit::AboveSea(feet),
            above_sea_ft: Some(feet),
        }
    }

    /// Whether [`above_sea_ft`](Self::above_sea_ft) was worked out, from the height of the ground
    /// somewhere in the airspace or from standard air, and may be wrong by as much as these differ
    /// from what is beneath and around the aircraft.
    #[must_use]
    pub const fn is_worked_out(self) -> bool {
        self.above_sea_ft.is_some() && !matches!(self.published, PublishedLimit::AboveSea(_))
    }
}

/// Where a place lies about an area.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Beside {
    /// The place is inside, and not in a hole.
    pub is_inside: bool,
    /// How far it is to the nearest edge, that of a hole too, nautical miles.
    pub edge_nm: f64,
}

/// An airspace near the aircraft. Its outline is a question of its own,
/// [`NavDb::airspace_outline`](super::NavDb::airspace_outline).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Airspace<'a> {
    /// Which one it is.
    pub id: AirspaceId,
    /// Its name.
    pub name: &'a str,
    /// The identifier under which it is published, where the database says: its own, as `R-2508`, or
    /// that of the airport for which it is there.
    pub ident: Option<&'a str>,
    /// Its class.
    pub class: AirspaceClass,
    /// Where it begins.
    pub floor: Limit,
    /// Where it ends.
    pub ceiling: Limit,
    /// Where the place that was asked about lies, from the whole outline.
    pub beside: Beside,
    /// Who controls it, where the database says.
    pub agency: Option<&'a str>,
    /// When it is active, in the words of the database, where that says.
    pub hours: Option<&'a str>,
}
