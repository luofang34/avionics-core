// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! A terminal procedure in a plan.

use avionics_base::memory::{Full, Ident, Name};
use avionics_base::navdata::{ApproachGuidance, ProcedureHead, ProcedureKind};
use serde::{Deserialize, Serialize};

/// The name of a procedure or of a transition. Basis: assumed. A longer one is refused.
pub type ProcedureName = Name<32>;

/// A terminal procedure that is in a plan. Its legs are those of its part.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LoadedProcedure {
    /// The airport it belongs to.
    pub airport: Ident,
    /// The database's name for it.
    pub key: ProcedureName,
    /// What a pilot calls it.
    pub title: ProcedureName,
    /// What it is.
    pub kind: ProcedureKind,
    /// The guidance of an approach.
    pub guidance: ApproachGuidance,
    /// The transition; none is vectors to the final course.
    pub transition: Option<ProcedureName>,
    /// The runway it serves, if one.
    pub runway: Option<Ident>,
    /// The crew has put legs into it or taken some out.
    pub is_changed: bool,
}

impl LoadedProcedure {
    /// What the database says of it.
    ///
    /// # Errors
    ///
    /// One of its names is too long.
    pub fn of(
        airport: Ident,
        head: &ProcedureHead<'_>,
        transition: Option<&str>,
    ) -> Result<Self, Full> {
        Ok(Self {
            airport,
            key: Name::new(head.key)?,
            title: Name::new(head.title)?,
            kind: head.kind,
            guidance: head.guidance,
            transition: transition.map(Name::new).transpose()?,
            runway: head.runway.map(Name::new).transpose()?,
            is_changed: false,
        })
    }
}
