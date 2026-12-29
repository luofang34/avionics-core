// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What the text file says of itself in its first line, and whether that is so.

#[cfg(test)]
mod tests;

use super::error::ProcedureError;
use super::legs::text;

/// What the first line begins with: that it is the first one, and the name of the file.
const BEGIN: &[u8] = b"HDR01FAACIFP18 ";
/// What each of the lines begins with that are about the file.
const ABOUT_THE_FILE: &[u8] = b"HDR";

/// The lines of `text`, however they end.
pub(super) fn lines(text: &[u8]) -> impl Iterator<Item = &[u8]> {
    let lines = text.split(|byte| *byte == b'\n');
    lines.map(|line| line.strip_suffix(b"\r").unwrap_or(line))
}

/// The cycle that a file is of which begins with `head`, if it is such a file.
pub(super) fn cycle_of(head: &[u8]) -> Option<[u16; 2]> {
    told(head).map(|told| told.cycle)
}

/// The cycle of `text`, the two figures of its year and its number in that year, if `text` is
/// such a file and all of it is there.
pub(super) fn cycle_of_whole(text: &[u8]) -> Result<[u16; 2], ProcedureError> {
    let told = told(text).ok_or(ProcedureError::Header)?;
    let mut found: usize = 0;
    // Nothing comes behind the end of the last line.
    let lines = lines(text).enumerate().filter(|(_, line)| !line.is_empty());
    for (index, line) in lines {
        if line.len() != told.columns {
            return Err(ProcedureError::Columns {
                line: index.wrapping_add(1),
                columns: line.len(),
                told: told.columns,
            });
        }
        // Names are read as text and columns as figures, so nothing else may get that far.
        if !line.iter().all(|byte| matches!(byte, b' '..=b'~')) {
            return Err(ProcedureError::Letters {
                line: index.wrapping_add(1),
            });
        }
        if !line.starts_with(ABOUT_THE_FILE) {
            found = found.wrapping_add(1);
        }
    }
    if found == told.records {
        Ok(told.cycle)
    } else {
        Err(ProcedureError::Records {
            found,
            told: told.records,
        })
    }
}

/// What the first line says.
struct Told {
    /// Columns of each line.
    columns: usize,
    /// Lines that are not about the file.
    records: usize,
    cycle: [u16; 2],
}

fn told(file: &[u8]) -> Option<Told> {
    let line = lines(file).next().filter(|line| line.starts_with(BEGIN))?;
    let number = |first, end| text(line, first, end).parse::<usize>().ok();
    let part = |first, end| text(line, first, end).parse::<u16>().ok();
    Some(Told {
        columns: number(24, 28)?,
        records: number(28, 35)?,
        cycle: [part(35, 37)?, part(37, 39)?],
    })
}
