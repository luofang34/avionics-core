// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! A leg out of the columns of its record.

#[cfg(test)]
mod tests;

use alloc::borrow::ToOwned;
use alloc::string::String;

use avionics_base::earth::{LatLon, wrap_360};
use avionics_base::legs::{Code, Fix, Given, Leg, LegFault, LegSpeed, Length, Side, SpeedKind};
use avionics_base::memory::Ident;
use avionics_base::navdata::{AltitudeLimit, PointKind};

use super::places::{Facts, Places, Station};
use super::{byte, number, text};

/// Why a record gives no leg.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LegProblem {
    /// Its two letters are of no kind there is.
    #[error("there is no kind of leg {letters:?}")]
    Code {
        /// The letters.
        letters: String,
    },
    /// The file has no such place.
    #[error("its {what} {ident:?} is not in the file")]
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

/// The leg of `record`, its courses made true.
pub(super) fn published(record: &[u8], places: &Places) -> Result<PublishedLeg, LegProblem> {
    let letters = text(record, 47, 49);
    let code = Code::of(letters).ok_or_else(|| LegProblem::Code {
        letters: letters.to_owned(),
    })?;
    let row = Row { record, places };
    let given = row.given(code)?;
    let mut leg = Leg::coded(code, &given).map_err(|lacking| LegProblem::Lacks { lacking })?;
    leg.overfly = matches!(byte(record, 40), b'Y' | b'B');
    // The altitude that ends a leg is no limit at its fix.
    leg.altitude = match code {
        Code::Ca | Code::Fa | Code::Va | Code::Ha => None,
        _ => altitude(record)?,
    };
    leg.speed = speed(record);
    leg.angle_deg = number(record, 102, 106)
        .filter(|hundredths| *hundredths != 0.0)
        .map(|hundredths| hundredths / 100.0);
    leg.rnp_nm = required_nm(record);
    Ok(PublishedLeg {
        leg,
        kind: kind(record),
        facts: row.facts().cloned(),
        marks: Marks {
            initial: matches!(byte(record, 42), b'A' | b'C' | b'D'),
            is_final: byte(record, 42) == b'F',
            missed_point: byte(record, 42) == b'M',
            missed: byte(record, 41) == b'M',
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
}

impl Row<'_> {
    fn given(&self, code: Code) -> Result<Given, LegProblem> {
        let station = self.station();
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
        let course = number(self.record, 70, 74);
        let bearing = number(self.record, 62, 66).filter(|_| is_bearing);
        Ok(Given {
            fix,
            course_deg: course.map(course_deg).transpose()?,
            turn: match byte(self.record, 43) {
                b'L' => Some(Side::Left),
                b'R' => Some(Side::Right),
                _ => None,
            },
            length: length(self.record),
            station: match station {
                Some(station) if is_bearing => Some(station.at),
                Some(station) => Some(station.distance_at),
                None => self.beacon()?,
            },
            outbound: station.is_some_and(|station| station.of_localizer),
            bearing_deg: bearing.map(|tenths| self.true_deg(tenths)).transpose()?,
            centre: centre.map(|centre| centre.at),
            altitude_ft: feet(self.record, 84),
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

    fn station(&self) -> Option<Station> {
        let ident = self.record.get(50..54)?.try_into().ok()?;
        let region = self.record.get(54..56)?.try_into().ok()?;
        self.places.station(ident, region)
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
    /// variation of the station it is flown by, or else of the airport.
    fn true_deg(&self, tenths: f64) -> Result<f64, LegProblem> {
        let of_station = self.station().and_then(|station| station.variation_deg);
        match of_station {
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

/// `0065` is 6.5 nautical miles, `T010` one minute.
fn length(record: &[u8]) -> Option<Length> {
    if byte(record, 74) == b'T' {
        let tenths = number(record, 75, 78)?;
        return Some(Length::Time(tenths * 6.0));
    }
    let tenths = number(record, 74, 78)?;
    Some(Length::Distance(tenths / 10.0))
}

/// `02000`, `-0054` or `FL180`.
fn feet(record: &[u8], first: usize) -> Option<f64> {
    if text(record, first, first + 2) == "FL" {
        return number(record, first + 2, first + 5).map(|level| level * 100.0);
    }
    number(record, first, first + 5)
}

/// The letters say of the first altitude the same as one of the signs, and of a second one that it
/// is on the glide path or on the way down to a step.
fn altitude(record: &[u8]) -> Result<Option<AltitudeLimit>, LegProblem> {
    let Some(first) = feet(record, 84) else {
        return Ok(None);
    };
    let mark = byte(record, 82);
    Ok(Some(match (mark, feet(record, 89)) {
        (b'+' | b'H' | b'J' | b'V', _) => AltitudeLimit::AtOrAbove(first),
        (b'-' | b'Y', _) => AltitudeLimit::AtOrBelow(first),
        (b' ' | b'@' | b'G' | b'I' | b'X', _) => AltitudeLimit::At(first),
        (b'B', Some(second)) => AltitudeLimit::Between(first.min(second), first.max(second)),
        _ => {
            let mark = char::from(mark);
            return Err(LegProblem::Altitude { mark });
        }
    }))
}

fn speed(record: &[u8]) -> Option<LegSpeed> {
    let kt = number(record, 99, 102)?;
    let kind = match byte(record, 117) {
        b'+' => SpeedKind::AtOrAbove,
        b'-' => SpeedKind::AtOrBelow,
        _ => SpeedKind::At,
    };
    Some(LegSpeed { kt, kind })
}

/// `031` is 0.3 nautical miles: two digits, and how many times to divide them by ten.
fn required_nm(record: &[u8]) -> Option<f64> {
    let digits = number(record, 44, 46)?;
    let times: u32 = text(record, 46, 47).parse().ok()?;
    Some((0..times).fold(1.0, |parts, _| parts * 10.0)).map(|parts| digits / parts)
}
