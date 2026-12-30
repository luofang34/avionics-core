// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What a pilot calls an approach, from the way its identifier is coded.
//!
//! An identifier is a letter for the guidance, then the runway and a letter that tells
//! approaches to one runway apart (`I22L`, `R22LZ`, `R01-Z`). One that serves no runway
//! has a word and a letter (`VOR-A`), or a course flown by helicopters (`R027`).

#[cfg(test)]
mod tests;

use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;

use avionics_base::navdata::ApproachGuidance;

/// The name of an approach.
///
/// [`Procedures`](crate::Procedures) calls its approaches so already. This is for those who have
/// the identifiers from another file and want to call them alike.
#[derive(Debug, Clone, PartialEq)]
pub struct ApproachName {
    /// What a pilot calls it, `RNAV Z 22L`.
    pub title: String,
    /// The runway it leads to, `22L`. None: it is for no one runway.
    pub runway: Option<String>,
    /// What guides along it, as far as its kind tells.
    pub guidance: ApproachGuidance,
}

impl ApproachName {
    /// The name of the approach `ident`, whose final segment is of the kind `route_type`: the
    /// letter that ARINC 424 has for it, `R` for `R22LZ`.
    #[must_use]
    pub fn of(ident: &str, route_type: u8) -> Self {
        let (word, guidance) = word(route_type);
        let mut letters = ident.chars();
        letters.next();
        let rest = letters.as_str();
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        let (number, tail) = rest.split_at_checked(digits).unwrap_or((rest, ""));
        let (title, runway) = match digits {
            1 | 2 => {
                let after = tail.strip_prefix(['L', 'R', 'C']).unwrap_or(tail);
                let side = tail.strip_suffix(after).unwrap_or_default();
                let runway = format!("{number}{side}");
                let title = match after.trim_start_matches('-') {
                    "" => format!("{word} {runway}"),
                    variant => format!("{word} {variant} {runway}"),
                };
                (title, Some(runway))
            }
            3 => (format!("COPTER {word} {number}\u{b0}"), None),
            _ => {
                // Behind the three letters of the word, `VOR-A` or `RNVA`.
                let variant = rest.get(2..).unwrap_or_default().trim_start_matches('-');
                let title = match variant {
                    "" => word.to_owned(),
                    variant => format!("{word}-{variant}"),
                };
                (title, None)
            }
        };
        Self {
            title,
            runway,
            guidance,
        }
    }
}

/// What a pilot calls a kind of approach, and its guidance. The kind does not say which
/// satellite approaches have a glidepath, nor how steep one is, so none is claimed.
pub(super) const fn word(kind: u8) -> (&'static str, ApproachGuidance) {
    match kind {
        b'I' => ("ILS", ApproachGuidance::Ils),
        b'L' => ("LOC", ApproachGuidance::Localizer),
        b'B' => ("LOC BC", ApproachGuidance::Localizer),
        b'X' => ("LDA", ApproachGuidance::Localizer),
        b'U' => ("SDF", ApproachGuidance::Localizer),
        b'R' => ("RNAV", ApproachGuidance::Lnav),
        b'H' => ("RNAV (RNP)", ApproachGuidance::Lnav),
        b'P' => ("GPS", ApproachGuidance::Lnav),
        b'J' => ("GLS", ApproachGuidance::Lpv),
        b'V' | b'S' => ("VOR", ApproachGuidance::Vor),
        b'D' => ("VOR/DME", ApproachGuidance::Vor),
        b'N' => ("NDB", ApproachGuidance::Ndb),
        b'Q' => ("NDB/DME", ApproachGuidance::Ndb),
        b'T' => ("TACAN", ApproachGuidance::Visual),
        _ => ("APPROACH", ApproachGuidance::Visual),
    }
}
