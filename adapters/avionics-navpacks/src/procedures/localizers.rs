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
///
/// One that nobody can read stays here too: the others are not to be taken for it.
#[derive(Debug, Clone, PartialEq)]
struct Localizer {
    /// The runway end that it leads to, `04R`. None: its columns are blank or damaged, so it can be
    /// any.
    end: Option<String>,
    ident: String,
    /// None: the file has none, or its columns are damaged.
    khz: Option<u32>,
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
            && byte(line, 21) != b'2';
        if !is_localizer {
            return;
        }
        let airport = text(line, 6, 10).to_owned();
        self.of_airports
            .entry(airport)
            .or_default()
            .push(Localizer::of(line));
    }

    /// Lends those of `airport` as frequencies, but for those that nobody can read.
    pub(super) fn lend<T>(
        &self,
        airport: &str,
        take: impl FnOnce(&[AirportFrequency<'_>]) -> T,
    ) -> T {
        let all = self.of_airports.get(airport).map_or(&[][..], Vec::as_slice);
        let is_sure = all.iter().all(|one| one.end.is_some());
        let of_ends = all.chunk_by(|one, other| one.end == other.end);
        let told = of_ends.flat_map(|same| {
            let is_alone = is_sure && same.len() == 1;
            same.iter().filter_map(move |one| one.told(is_alone))
        });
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
    /// That of a `line`.
    fn of(line: &[u8]) -> Self {
        // One that does not say which of its lines this is can have its frequency elsewhere.
        let is_first = matches!(byte(line, 21), b'0' | b'1');
        Self {
            end: runway_end(text(line, 27, 32)).map(ToOwned::to_owned),
            ident: text(line, 13, 17).to_owned(),
            khz: line.get(22..27).filter(|_| is_first).and_then(vhf_khz),
            category: byte(line, 17),
            course_deg: line
                .get(51..55)
                .and_then(figures)
                .map(|tenths| tenths / 10.0),
        }
    }

    fn order(&self) -> (Option<&str>, &str) {
        (self.end.as_deref(), &self.ident)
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

    /// What is told of it. None where nobody can read its runway or its frequency.
    ///
    /// An approach finds its localizer by the runway that the service ends with. Where another can
    /// lead to the same runway, that would be the wrong one for some, so it ends with its identifier
    /// unless it `is_alone`.
    fn told(&self, is_alone: bool) -> Option<Told> {
        let (what, category) = self.kind();
        let end = self.end.as_deref()?;
        let course = self
            .course_deg
            .map(|deg| format!("Course: {deg:03.0}\u{b0}"));
        let category = category.map(|category| format!("Category: {category}"));
        let identifier = format!("Identifier: {}", self.ident);
        Some(Told {
            service: if is_alone {
                format!("{what} {end}")
            } else {
                format!("{what} {end} {}", self.ident)
            },
            khz: self.khz?,
            notes: [Some(identifier), course, category]
                .into_iter()
                .flatten()
                .collect(),
        })
    }
}

/// The end `04R` of the runway `RW04R`.
fn runway_end(runway: &str) -> Option<&str> {
    let end = runway.strip_prefix("RW")?;
    let (number, side) = end.split_at_checked(2)?;
    let is_number = number.bytes().all(|figure| figure.is_ascii_digit())
        && number
            .parse()
            .is_ok_and(|number: u8| (1..=36).contains(&number));
    let is_end = is_number && matches!(side, "" | "L" | "C" | "R");
    is_end.then_some(end)
}
