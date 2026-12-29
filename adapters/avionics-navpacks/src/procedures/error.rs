// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What can be wrong with the text file of procedures.

use alloc::string::String;

use super::legs::LegProblem;

/// Procedures that cannot be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProcedureError {
    /// It is not the file that is listed.
    #[error("the sum of the text file is not the one that is listed")]
    Sum,
    /// Its first line is not that of such a file.
    #[error("the text file does not begin as one of procedures")]
    Header,
    /// One of its lines has another length than all are to have: the file is damaged, or cut off
    /// within that line.
    #[error("line {line} of the text file has {columns} columns, and not {told}")]
    Columns {
        /// Which line, counted from one.
        line: usize,
        /// Its columns.
        columns: usize,
        /// Columns that its first line tells of.
        told: usize,
    },
    /// There is something in one of its lines that such a file never has: the file is damaged.
    #[error("line {line} of the text file has something that is no letter, figure or sign")]
    Letters {
        /// Which line, counted from one.
        line: usize,
    },
    /// Lines are missing, or there are too many.
    #[error("the text file has {found} records, and not {told}")]
    Records {
        /// Records it has.
        found: usize,
        /// Records that its first line tells of.
        told: usize,
    },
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
    /// There are more legs on one way through a procedure than the avionics take.
    #[error("{procedure} at {airport} has more than {most} legs on one way")]
    TooLong {
        /// The airport.
        airport: String,
        /// The procedure.
        procedure: String,
        /// The most there can be.
        most: usize,
    },
    /// The final segment of an approach does not say where it ends.
    #[error("{procedure} at {airport} has {found} missed approach points, and not one")]
    MissedPoint {
        /// The airport.
        airport: String,
        /// The procedure.
        procedure: String,
        /// How many it has.
        found: usize,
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
