// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The navaids and fixes of a pack, and the questions they answer.

#[cfg(test)]
pub(crate) mod tests;
mod told;

use alloc::vec::Vec;
use core::ops::ControlFlow;

use avionics_base::earth::LatLon;
use avionics_base::navdata::{
    Count, Database, Edition, Found, NavDb, NavDbError, NavPoint, NavaidMark, PointKind,
};
use flightbag_core::waypoints::{
    HEADER_SIZE, NavPointRecord, SIMWPT01_MAGIC, SimWptIndex, V1_RECORD_STRIDE, V2_RECORD_STRIDE,
};
use sha2::{Digest as _, Sha256};

use crate::dates::{self, Dates};
use crate::search::{Wanted, between, give, has_in_it, nearest_first};

const COVERAGE: &str = "Navaids and fixes, US";

/// What the list of an edition says of one of its files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Listed<'a> {
    /// The SHA-256 of the file, in 64 hexadecimal digits. None if the list has none; then the file
    /// is read as it is. That a name or an entry was cut off is still noticed, and so is an entry
    /// that cannot be read, which counts among those left out. Any other damage is not.
    pub sha256_hex: Option<&'a str>,
    /// The first day of the edition: year, month, day. None if the list has none; then nobody can
    /// tell how long the file is good.
    pub effective_ymd: Option<[u16; 3]>,
}

/// The navaids, fixes and visual points of a pack of the United States.
///
/// - It never says that there is none: the pack does not tell where the area that it covers ends.
/// - A station that sends no radials, a DME or TACAN, is marked on a map and found by its name, as
///   [`PointKind::Vor`]. It is not among the nearest ranges.
/// - The frequency of a navaid stands in the pack as text beside its name. Where it cannot be
///   read, it is not known, and the text stays in the name.
/// - Its airports are not told of, since it has no runways for them: see
///   [`Airports`](crate::Airports).
#[derive(Debug, Clone)]
pub struct Waypoints {
    pack: SimWptIndex,
    /// How many entries the reader has passed over.
    lost: u32,
    dates: Option<Dates>,
}

impl Waypoints {
    /// Those of `pack`, a file that the host has read, if it is the one that is `listed`.
    ///
    /// # Errors
    ///
    /// [`NavDbError::Unreadable`] if it is not the listed file, of another kind, cut short, or has
    /// nothing that can be read.
    pub fn read(pack: &[u8], listed: &Listed<'_>) -> Result<Self, NavDbError> {
        if let Some(listed) = listed.sha256_hex {
            let sum = flightbag_core::lower_hex(&Sha256::digest(pack));
            if !sum.eq_ignore_ascii_case(listed) {
                return Err(NavDbError::Unreadable);
            }
        }
        // The frequencies after the texts are not asked for here. Their reader reserves as much
        // memory as a damaged count tells it to, so it does not get them.
        let end = end_of_texts(pack).and_then(|end| pack.get(..end));
        let read = end.and_then(SimWptIndex::from_bytes);
        let read = read.ok_or(NavDbError::Unreadable)?;
        if read.record_count() == 0 {
            return Err(NavDbError::Unreadable);
        }
        let entries = entries(pack).ok_or(NavDbError::Unreadable)?;
        let good = u32::try_from(read.record_count()).map_err(|_| NavDbError::Unreadable)?;
        Ok(Self {
            pack: read,
            lost: entries.saturating_sub(good),
            dates: listed.effective_ymd.and_then(Dates::beginning),
        })
    }

    /// Those that `wanted` takes, without the airports.
    fn all(
        &self,
        wanted: impl Fn(&NavPointRecord) -> bool,
    ) -> impl Iterator<Item = &NavPointRecord> {
        let all = self.pack.records().iter();
        all.filter(move |record| told::kind(record.kind).is_some() && wanted(record))
    }

    /// Counts those that the reader has passed over among those left out: they could have been
    /// any.
    pub(crate) fn found(&self, mut count: Count) -> Found {
        count.after(Found {
            left_out: self.lost,
            ..Count::of(0).found()
        });
        count.found()
    }

    /// Whether `record` is one of those `wanted`.
    fn is_wanted(record: &NavPointRecord, wanted: Wanted<'_>) -> bool {
        match wanted {
            Wanted::Named(ident) => record.ident == ident,
            Wanted::StartingWith(prefix) => record.ident.starts_with(prefix),
            Wanted::Called(text) => has_in_it(told::name(record).0, text),
            // The pack tells of no city.
            Wanted::InCity(_) => false,
            Wanted::Of(kind) => told::is_a(record.kind, kind),
        }
    }

    /// Those `wanted`, the nearest to `near` first, and how far away each is. None for one that
    /// cannot be told.
    pub(crate) fn nearest_of(
        &self,
        near: LatLon,
        wanted: Wanted<'_>,
    ) -> Result<impl Iterator<Item = (f64, Option<NavPoint>)>, NavDbError> {
        let all = self.all(move |record| Self::is_wanted(record, wanted));
        let found = nearest_first(all, near, |record| told::place(record))?;
        Ok(found.map(|(nm, record)| (nm, told::point(record))))
    }

    fn give_nearest(
        &self,
        near: LatLon,
        wanted: Wanted<'_>,
        most: usize,
        each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let found = self.nearest_of(near, wanted)?;
        Ok(self.found(give(found, |(_, point)| point, most, each)))
    }

    /// Those between `corners` that are `wanted`, the more important first.
    fn on_map(
        &self,
        corners: [LatLon; 2],
        wanted: impl Fn(&NavPointRecord) -> bool,
    ) -> impl Iterator<Item = &NavPointRecord> {
        let there = |record: &NavPointRecord| between(told::place(record), corners);
        let mut found: Vec<_> = self.all(|record| wanted(record) && there(record)).collect();
        found.sort_by_key(|record| record.kind.prominence_rank());
        found.into_iter()
    }
}

/// How many entries the head of `pack` says there are.
fn entries(pack: &[u8]) -> Option<u32> {
    let count = pack.get(..HEADER_SIZE)?.last_chunk()?;
    Some(u32::from_le_bytes(*count))
}

/// Where in `pack` the last text of its entries ends. That can be beyond the end of a file that was
/// cut short: the texts come after all the entries, and Flightbag's reader gives an entry without
/// its text no other mark than its identifier in place of its name.
fn end_of_texts(pack: &[u8]) -> Option<usize> {
    let size = if pack.starts_with(&SIMWPT01_MAGIC) {
        V1_RECORD_STRIDE
    } else {
        V2_RECORD_STRIDE
    };
    let count = usize::try_from(entries(pack)?).ok()?;
    let texts = count.checked_mul(size)?.checked_add(HEADER_SIZE)?;
    let mut each = pack.get(HEADER_SIZE..texts)?.chunks_exact(size);
    each.try_fold(texts, |last, entry| {
        let long = usize::from(*entry.get(9)?);
        if long == 0 {
            return Some(last);
        }
        let from = u32::from_le_bytes(*entry.get(20..)?.first_chunk()?);
        let from = texts.checked_add(usize::try_from(from).ok()?)?;
        Some(last.max(from.checked_add(long)?))
    })
}

impl NavDb for Waypoints {
    fn has(&self, database: Database) -> bool {
        database == Database::Navigation
    }

    fn editions(
        &self,
        each: &mut dyn FnMut(&Edition<'_>) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let mut count = Count::of(usize::MAX);
        let edition = match &self.dates {
            Some(dates) => dates.edition(COVERAGE),
            None => dates::undated(COVERAGE),
        };
        // Whoever asked for more than one gets no more either way.
        let _enough = count.give(|| each(&edition));
        Ok(count.found())
    }

    fn named(
        &self,
        ident: &str,
        near: LatLon,
        most: usize,
        each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        self.give_nearest(near, Wanted::Named(ident), most, each)
    }

    fn starting_with(
        &self,
        prefix: &str,
        near: LatLon,
        most: usize,
        each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        self.give_nearest(near, Wanted::StartingWith(prefix), most, each)
    }

    fn searching(
        &self,
        text: &str,
        city: bool,
        near: LatLon,
        most: usize,
        each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        if city {
            return Err(NavDbError::Missing);
        }
        self.give_nearest(near, Wanted::Called(text), most, each)
    }

    fn nearest(
        &self,
        kind: PointKind,
        near: LatLon,
        most: usize,
        each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        if !told::KINDS.contains(&kind) {
            return Err(NavDbError::Missing);
        }
        self.give_nearest(near, Wanted::Of(kind), most, each)
    }

    fn within(
        &self,
        corners: [LatLon; 2],
        kinds: &[PointKind],
        most: usize,
        each: &mut dyn FnMut(&NavPoint) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        if !kinds.iter().any(|kind| told::KINDS.contains(kind)) {
            return Err(NavDbError::Missing);
        }
        let wanted =
            |record: &NavPointRecord| kinds.iter().any(|kind| told::is_a(record.kind, *kind));
        let found = self.on_map(corners, wanted);
        Ok(self.found(give(found, told::point, most, each)))
    }

    fn navaid_marks(
        &self,
        corners: [LatLon; 2],
        most: usize,
        each: &mut dyn FnMut(&NavaidMark) -> ControlFlow<()>,
    ) -> Result<Found, NavDbError> {
        let found = self.on_map(corners, |record| told::navaid(record.kind).is_some());
        Ok(self.found(give(found, told::mark, most, each)))
    }
}
