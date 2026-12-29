// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! A leg out of the columns of its record.

#[cfg(test)]
mod tests;

use alloc::borrow::ToOwned;
use alloc::string::String;

use avionics_base::earth::{LatLon, wrap_360};
use avionics_base::legs::{Code, Fix, Given, Leg, LegFault, LegSpeed, SpeedKind};
use avionics_base::memory::Ident;
use avionics_base::navdata::{AltitudeLimit, PointKind};

use super::columns::{self, Damaged};
use super::places::{Facts, Places, Station};
use super::{byte, shown, text};

/// Why a record gives no leg.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LegProblem {
    /// Its two letters are of no kind there is.
    #[error("there is no kind of leg {letters:?}")]
    Code {
        /// The letters.
        letters: String,
    },
    /// The file has no such place, or its line there cannot be read.
    #[error("its {what} {ident:?} has no place in the file")]
    Place {
        /// What the place is for.
        what: &'static str,
        /// Its identifier.
        ident: String,
    },
    /// Neither its station nor its airport has a magnetic variation.
    #[error("nothing tells the magnetic variation of its course")]
    Variation,
    /// Nobody can say whether its altitude is a minimum.
    #[error("its altitude has the mark {mark:?}, which says nothing")]
    Altitude {
        /// The mark.
        mark: char,
    },
    /// Something stands in its columns that they cannot have.
    #[error("its {what} is {columns:?}, which says nothing")]
    Column {
        /// What the columns are for.
        what: &'static str,
        /// What stands there.
        columns: String,
    },
    /// Something its kind cannot be without is blank.
    #[error("it does not have its {lacking:?}")]
    Lacks {
        /// What is blank.
        lacking: LegFault,
    },
}

/// A leg, and what the file says of its fix.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::procedures) struct PublishedLeg {
    pub(in crate::procedures) leg: Leg,
    /// What the fix is, by the section of the file it is in.
    pub(in crate::procedures) kind: PointKind,
    /// What else it says of the fix.
    pub(in crate::procedures) facts: Option<Facts>,
    pub(super) marks: Marks,
}

/// What the record says its fix is for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Marks {
    pub(super) initial: bool,
    pub(super) is_final: bool,
    pub(super) missed_point: bool,
    /// The missed approach begins with this leg.
    pub(super) missed: bool,
}

/// The leg of `record`, its courses made true: with the variation of its station, else with
/// `variation_deg`, else with that of the airport.
pub(super) fn published(
    record: &[u8],
    places: &Places,
    variation_deg: Option<f64>,
) -> Result<PublishedLeg, LegProblem> {
    let letters = text(record, 47, 49);
    let code = Code::of(letters).ok_or_else(|| LegProblem::Code {
        letters: letters.to_owned(),
    })?;
    let is_kind = |kind: &[u8]| kind.first()?.is_ascii_alphanumeric().then_some(());
    column(record, "kind of route", 19, 1, is_kind)?;
    if !columns::is_first_line(record) {
        return Err(LegProblem::Column {
            what: "number of its line",
            columns: shown(columns::between(record, 38, 39)),
        });
    }
    let [over, begins, role] = uses(record)?;
    let row = Row {
        record,
        places,
        variation_deg,
    };
    let given = row.given(code)?;
    let mut leg = Leg::coded(code, &given).map_err(|lacking| LegProblem::Lacks { lacking })?;
    leg.overfly = matches!(over, b'Y' | b'B');
    // The altitude that ends a leg is no limit at its fix.
    leg.altitude = match code {
        Code::Ca | Code::Fa | Code::Va | Code::Ha => None,
        _ => altitude(record)?,
    };
    leg.speed = speed(record)?;
    leg.angle_deg =
        column(record, "angle", 102, 4, columns::slope_deg)?.filter(|degrees| *degrees != 0.0);
    leg.rnp_nm = column(
        record,
        "navigation performance",
        44,
        3,
        columns::required_nm,
    )?;
    Ok(PublishedLeg {
        leg,
        kind: kind(record),
        facts: row.facts().cloned(),
        marks: Marks {
            initial: matches!(role, b'A' | b'C' | b'D'),
            is_final: role == b'F',
            missed_point: role == b'M',
            missed: begins == b'M',
        },
    })
}

/// What the fix of a leg is.
fn kind(record: &[u8]) -> PointKind {
    match (byte(record, 36), byte(record, 37)) {
        (b'D', b' ') => PointKind::Vor,
        (b'D', b'B') | (b'P', b'N') => PointKind::Ndb,
        (b'P' | b'H', b'A') => PointKind::Airport,
        (b'P', b'G') => PointKind::Runway,
        _ => PointKind::Fix,
    }
}

struct Row<'a> {
    record: &'a [u8],
    places: &'a Places,
    /// What its course is meant by, where another than its station or its airport tells that.
    variation_deg: Option<f64>,
}

impl Row<'_> {
    fn given(&self, code: Code) -> Result<Given, LegProblem> {
        let station = self.station()?;
        let centre = match code {
            Code::Rf => self.place("centre", [106, 111, 112, 114])?,
            _ => None,
        };
        let is_heading = matches!(code, Code::Va | Code::Vd | Code::Vi | Code::Vm | Code::Vr);
        // A heading ends at no fix. The one it can be published with is where it begins, or only
        // the airport that it leads towards.
        let fix = if is_heading {
            None
        } else {
            self.place("fix", [29, 34, 34, 36])?
        };
        // It is held by the compass, also where a station tells when it ends.
        let course_deg = |tenths| {
            if is_heading {
                self.true_heading_deg(tenths)
            } else {
                self.true_deg(tenths)
            }
        };
        let is_bearing = matches!(code, Code::Cr | Code::Vr);
        let course = column(self.record, "course", 70, 4, columns::direction)?;
        let bearing = if is_bearing {
            column(self.record, "bearing", 62, 4, columns::direction)?
        } else {
            None
        };
        Ok(Given {
            fix,
            course_deg: course.map(course_deg).transpose()?,
            turn: column(self.record, "turn", 43, 1, columns::side)?.flatten(),
            length: column(self.record, "length", 74, 4, columns::length)?,
            station: match station {
                Some(station) if is_bearing => Some(station.at),
                Some(station) => Some(station.distance_at),
                None => self.beacon()?,
            },
            outbound: station.is_some_and(|station| station.of_localizer),
            bearing_deg: bearing.map(|tenths| self.true_deg(tenths)).transpose()?,
            centre: centre.map(|centre| centre.at),
            altitude_ft: altitude_ft(self.record, 84)?,
        })
    }

    /// The place named in the columns of its identifier, its region and its section. None
    /// where the columns are blank.
    fn place(
        &self,
        what: &'static str,
        [first, end, region, section]: [usize; 4],
    ) -> Result<Option<Fix>, LegProblem> {
        let ident = text(self.record, first, end);
        if ident.is_empty() {
            return Ok(None);
        }
        let pair = |first| [byte(self.record, first), byte(self.record, first + 1)];
        let columns = self.record.get(first..end).unwrap_or_default();
        let found = self.airport().and_then(|airport| {
            self.places
                .fix(pair(section), columns, pair(region), airport)
        });
        let problem = || LegProblem::Place {
            what,
            ident: ident.to_owned(),
        };
        let at = found.ok_or_else(problem)?;
        let ident = Ident::new(ident).map_err(|_| problem())?;
        Ok(Some(Fix { ident, at }))
    }

    fn facts(&self) -> Option<&Facts> {
        let ident = self.record.get(29..34)?;
        let region = self.record.get(34..36)?.try_into().ok()?;
        let section = self.record.get(36..38)?.try_into().ok()?;
        self.places.facts(section, ident, region, self.airport()?)
    }

    fn station(&self) -> Result<Option<Station>, LegProblem> {
        let named = || {
            let ident = self.record.get(50..54)?.try_into().ok()?;
            let region = self.record.get(54..56)?.try_into().ok()?;
            self.places.station(ident, region)
        };
        let problem = |Damaged| LegProblem::Place {
            what: "station",
            ident: shown(columns::between(self.record, 50, 54)),
        };
        named().transpose().map_err(problem)
    }

    /// Where the localizer or the beacon is that the leg is flown by. Its section can be
    /// blank: it is a beacon then.
    fn beacon(&self) -> Result<Option<LatLon>, LegProblem> {
        let ident = self.record.get(50..54).unwrap_or_default();
        let region = [byte(self.record, 54), byte(self.record, 55)];
        let section = [byte(self.record, 78), byte(self.record, 79)];
        if section == *b"  " && ident != b"    " {
            let at = |section| self.places.fix(section, ident, region, self.airport()?);
            if let Some(at) = at(*b"DB").or_else(|| at(*b"PN")) {
                return Ok(Some(at));
            }
        }
        let place = self.place("station", [50, 54, 54, 78])?;
        Ok(place.map(|station| station.at))
    }

    fn airport(&self) -> Option<[u8; 4]> {
        self.record.get(6..10)?.try_into().ok()
    }

    /// A magnetic direction in tenths of a degree made a true one in degrees, with the
    /// variation of the station it is flown by, or else of what its course is meant by.
    fn true_deg(&self, tenths: f64) -> Result<f64, LegProblem> {
        let of_station = self.station()?.and_then(|station| station.variation_deg);
        match of_station.or(self.variation_deg) {
            Some(variation_deg) => Ok(wrap_360(tenths / 10.0 + variation_deg)),
            None => self.true_heading_deg(tenths),
        }
    }

    /// The same with the variation of the airport, where the compass is.
    fn true_heading_deg(&self, tenths: f64) -> Result<f64, LegProblem> {
        let of_airport = self.airport();
        let of_airport = of_airport.and_then(|airport| self.places.variation_deg(airport));
        let variation_deg = of_airport.ok_or(LegProblem::Variation)?;
        Ok(wrap_360(tenths / 10.0 + variation_deg))
    }
}

/// The letters say of the first altitude the same as one of the signs, and of a second one that it
/// is on the glide path or on the way down to a step. A flight level is told in feet, which are by
/// the standard pressure.
fn altitude(record: &[u8]) -> Result<Option<AltitudeLimit>, LegProblem> {
    let mark = byte(record, 82);
    let [first, second] = [84, 89].map(|first| altitude_ft(record, first));
    let limit = match (mark, first?, second?) {
        // A mark can be left over where there is no altitude.
        (
            b'+' | b'H' | b'J' | b'V' | b'-' | b'Y' | b' ' | b'@' | b'G' | b'I' | b'X' | b'B',
            None,
            None,
        ) => return Ok(None),
        (b'+' | b'H' | b'J' | b'V', Some(first), _) => AltitudeLimit::AtOrAbove(first),
        (b'-' | b'Y', Some(first), _) => AltitudeLimit::AtOrBelow(first),
        (b' ' | b'@' | b'G' | b'I' | b'X', Some(first), _) => AltitudeLimit::At(first),
        (b'B', Some(first), Some(second)) => {
            AltitudeLimit::Between(first.min(second), first.max(second))
        }
        _ => {
            let mark = char::from(mark);
            return Err(LegProblem::Altitude { mark });
        }
    };
    Ok(Some(limit))
}

fn altitude_ft(record: &[u8], first: usize) -> Result<Option<f64>, LegProblem> {
    column(record, "altitude", first, 5, columns::altitude_ft)
}

fn speed(record: &[u8]) -> Result<Option<LegSpeed>, LegProblem> {
    let kt = column(record, "speed", 99, 3, columns::figures)?;
    let kind = column(record, "mark of its speed", 117, 1, |mark| match mark {
        b"+" => Some(SpeedKind::AtOrAbove),
        b"-" => Some(SpeedKind::AtOrBelow),
        b"@" => Some(SpeedKind::At),
        _ => None,
    })?;
    let kind = kind.unwrap_or(SpeedKind::At);
    Ok(kt.map(|kt| LegSpeed { kt, kind }))
}

/// What the record says its fix is for, and whether it is flown over. More is said there than is
/// told here, but always by letters.
fn uses(record: &[u8]) -> Result<[u8; 3], LegProblem> {
    let letter = |at| {
        let is_letter = |mark: &[u8]| mark.first().copied().filter(u8::is_ascii_uppercase);
        let mark = column(record, "use of its fix", at, 1, is_letter)?;
        Ok(mark.unwrap_or(b' '))
    };
    Ok([letter(40)?, letter(41)?, letter(42)?])
}

/// What `read` makes of the columns from `first`, `count` of them, which tell `what` of a leg.
/// None where they are blank.
fn column<T>(
    record: &[u8],
    what: &'static str,
    first: usize,
    count: usize,
    read: impl FnOnce(&[u8]) -> Option<T>,
) -> Result<Option<T>, LegProblem> {
    let columns = columns::between(record, first, first.saturating_add(count));
    columns::filled(columns, read).map_err(|Damaged| LegProblem::Column {
        what,
        columns: shown(columns),
    })
}
