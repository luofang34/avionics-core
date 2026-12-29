// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The localizers of an airport, as its list of frequencies has them.

#[cfg(test)]
mod tests;

use alloc::borrow::ToOwned;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use avionics_base::navdata::{AirportFrequency, FrequencyUse};

use super::legs::{byte, figures, text, vhf_khz};

/// The localizers of a file by their airports, each in the order of the runways.
#[derive(Debug, Clone, Default)]
pub(super) struct Localizers {
    of_airports: BTreeMap<String, Vec<Localizer>>,
}

/// A localizer, or a facility that is flown like one.
#[derive(Debug, Clone, PartialEq)]
struct Localizer {
    /// The runway end that it leads to, `04R`.
    end: String,
    ident: String,
    khz: u32,
    /// What it is, by the letter or figure of its performance.
    category: u8,
    /// Magnetic, degrees.
    course_deg: Option<f64>,
}

/// A localizer in the words of a list.
struct Told {
    service: String,
    khz: u32,
    notes: Vec<String>,
}

impl Localizers {
    /// Those that `lines` tell of.
    pub(super) fn of<'a>(lines: impl Iterator<Item = &'a [u8]>) -> Self {
        let mut localizers = Self::default();
        for line in lines {
            localizers.take(line);
        }
        for known in localizers.of_airports.values_mut() {
            known.sort_by(|one, other| one.order().cmp(&other.order()));
        }
        localizers
    }

    /// Takes in a line, if it is one of a localizer.
    fn take(&mut self, line: &[u8]) {
        let is_localizer = byte(line, 0) == b'S'
            && byte(line, 4) == b'P'
            && byte(line, 5) == b' '
            && byte(line, 12) == b'I'
            && matches!(byte(line, 21), b'0' | b'1');
        let Some(localizer) = Localizer::of(line).filter(|_| is_localizer) else {
            return;
        };
        let airport = text(line, 6, 10).to_owned();
        self.of_airports.entry(airport).or_default().push(localizer);
    }

    /// Lends those of `airport` as frequencies.
    pub(super) fn lend<T>(
        &self,
        airport: &str,
        take: impl FnOnce(&[AirportFrequency<'_>]) -> T,
    ) -> T {
        let all = self.of_airports.get(airport).map_or(&[][..], Vec::as_slice);
        let of_ends = all.chunk_by(|one, other| one.end == other.end);
        let told = of_ends.flat_map(|same| same.iter().map(|one| one.told(same.len())));
        let told: Vec<_> = told.collect();
        let notes: Vec<Vec<&str>> = told
            .iter()
            .map(|told| told.notes.iter().map(String::as_str).collect())
            .collect();
        let list: Vec<_> = told
            .iter()
            .zip(&notes)
            .map(|(told, notes)| AirportFrequency {
                service: &told.service,
                khz: told.khz,
                usable: FrequencyUse::Navigate,
                part_time: false,
                notes,
            })
            .collect();
        take(&list)
    }
}

impl Localizer {
    /// That of a `line`. None where it names no runway or no frequency.
    fn of(line: &[u8]) -> Option<Self> {
        let end = text(line, 27, 32).strip_prefix("RW")?;
        Some(Self {
            end: end.to_owned(),
            ident: text(line, 13, 17).to_owned(),
            khz: vhf_khz(line.get(22..27)?)?,
            category: byte(line, 17),
            course_deg: figures(line.get(51..55)?).map(|tenths| tenths / 10.0),
        })
    }

    fn order(&self) -> (&str, &str) {
        (&self.end, &self.ident)
    }

    /// What a pilot calls it, and its category where a glideslope belongs to it.
    const fn kind(&self) -> (&'static str, Option<&'static str>) {
        match self.category {
            b'1' => ("ILS", Some("I")),
            b'2' => ("ILS", Some("II")),
            b'3' => ("ILS", Some("III")),
            b'L' | b'A' => ("LDA", None),
            b'S' | b'F' => ("SDF", None),
            _ => ("LOC", None),
        }
    }

    /// An approach finds its localizer by the runway that the service ends with. Where two lead to
    /// one runway, that would be the wrong one for some, so theirs end with their identifiers:
    /// `of_end` is how many do.
    fn told(&self, of_end: usize) -> Told {
        let (what, category) = self.kind();
        let end = &self.end;
        let course = self
            .course_deg
            .map(|deg| format!("Course: {deg:03.0}\u{b0}"));
        let category = category.map(|category| format!("Category: {category}"));
        let identifier = format!("Identifier: {}", self.ident);
        Told {
            service: if of_end > 1 {
                format!("{what} {end} {}", self.ident)
            } else {
                format!("{what} {end}")
            },
            khz: self.khz,
            notes: [Some(identifier), course, category]
                .into_iter()
                .flatten()
                .collect(),
        }
    }
}
