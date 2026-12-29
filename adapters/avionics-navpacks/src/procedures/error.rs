// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What can be wrong with the text file of procedures.

use alloc::string::String;

use super::legs::LegProblem;

/// Procedures that cannot be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProcedureError {
    /// The text file holds no procedure.
    #[error("none of the {lines} lines of the text file is of a procedure")]
    NoProcedures {
        /// Lines it has.
        lines: usize,
    },
    /// A record of a leg ends before what it has to say of the leg.
    #[error("line {line} of the text file is a leg record of only {columns} columns")]
    LegRecord {
        /// Which line, counted from one.
        line: usize,
        /// Its columns.
        columns: usize,
    },
    /// A published leg cannot be made out.
    #[error("leg {sequence} of {procedure} at {airport} is not readable")]
    Leg {
        /// The airport.
        airport: String,
        /// The procedure.
        procedure: String,
        /// The number of the leg in its branch.
        sequence: String,
        /// Why.
        #[source]
        source: LegProblem,
    },
}
