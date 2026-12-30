// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Which procedures an airport has.
//!
//! A departure or an arrival has two ends to choose, and the avionics choose one, the transition.
//! So each runway that has legs of its own is a procedure of its own, all of one title.

#[cfg(test)]
mod tests;

use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use avionics_base::navdata::{ApproachGuidance, ProcedureHead, ProcedureKind};

use super::legs::{Branch, ProcedureName, PublishedLegs};
use super::{ApproachName, COMMON_PHASE, ENROUTE_PHASE, RUNWAY_PHASE};

/// What stands between the identifier of a procedure and its runway in a key.
const RUNWAY_MARK: &str = ".RW";
/// The sides that parallel runways are told apart by.
const SIDES: [&str; 3] = ["L", "C", "R"];

/// A procedure as the avionics choose it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Head<'a> {
    key: String,
    title: String,
    kind: ProcedureKind,
    runway: Option<String>,
    guidance: ApproachGuidance,
    transitions: Vec<&'a str>,
}

/// The runway end that legs of a procedure are for, and the branch they are in. No end: they are
/// for every runway.
type End<'a> = (Option<String>, Option<&'a str>);

impl Head<'_> {
    pub(super) fn lend<T>(&self, take: impl FnOnce(&ProcedureHead<'_>) -> T) -> T {
        take(&ProcedureHead {
            key: &self.key,
            title: &self.title,
            kind: self.kind,
            runway: self.runway.as_deref(),
            guidance: self.guidance,
            transitions: &self.transitions,
        })
    }
}

/// The procedures of `airport`: departures, arrivals, then approaches, each by title and runway.
/// Behind them how many there are that nobody can choose: approaches without a final segment, and
/// departures and arrivals for each runway that the file does not have. One with too many branches is
/// left out as a whole.
pub(super) fn of_airport<'a>(
    published: &'a PublishedLegs,
    airport: &str,
) -> (Vec<Head<'a>>, usize) {
    let mut heads = Vec::new();
    let mut lost: usize = 0;
    for name in published.of_airport(airport) {
        let Some(branches) = published.branches(name) else {
            lost = lost.wrapping_add(1);
            continue;
        };
        let left_out = match name.kind() {
            ProcedureKind::Approach => {
                let head = approach(published, name, &branches);
                let is_lost = head.is_none();
                heads.extend(head);
                usize::from(is_lost)
            }
            _ => {
                let ends = ends(published, name, &branches);
                let ways = transitions(&branches);
                heads.extend(ends.iter().flatten().map(|end| route(name, end, &ways)));
                ends.iter().filter(|end| end.is_none()).count()
            }
        };
        lost = lost.wrapping_add(left_out);
    }
    let order = |head: &Head<'_>| (head.kind as u8, head.title.clone(), head.key.clone());
    heads.sort_by_cached_key(order);
    (heads, lost)
}

/// A procedure of `airport` found by its key.
#[derive(Debug, Clone)]
pub(super) struct Chosen<'a> {
    pub(super) name: ProcedureName,
    /// The branch for its runway.
    pub(super) runway: Option<&'a str>,
    branches: Vec<Branch<'a>>,
}

impl Chosen<'_> {
    pub(super) fn has_transition(&self, ident: &str) -> bool {
        transitions(&self.branches).contains(&ident)
    }
}

/// The procedure `key` of `airport`, if it is one that can be chosen.
pub(super) fn chosen<'a>(
    published: &'a PublishedLegs,
    airport: &str,
    key: &str,
) -> Option<Chosen<'a>> {
    let (ident, end) = match key.split_once(RUNWAY_MARK) {
        Some((ident, end)) => (ident, Some(end)),
        None => (key, None),
    };
    let mut named = published.of_airport(airport);
    let name = named.find(|name| name.ident() == ident)?;
    let branches = published.branches(name)?;
    let runway = match name.kind() {
        ProcedureKind::Approach if end.is_some() || !has_final(&branches) => return None,
        ProcedureKind::Approach => None,
        _ => {
            let mut ends = ends(published, name, &branches).into_iter().flatten();
            ends.find(|(own, _)| own.as_deref() == end)?.1
        }
    };
    Some(Chosen {
        name,
        runway,
        branches,
    })
}

fn approach<'a>(
    published: &PublishedLegs,
    name: ProcedureName,
    branches: &[Branch<'a>],
) -> Option<Head<'a>> {
    let last = branches
        .iter()
        .find(|branch| branch.phase == COMMON_PHASE)?;
    let called = ApproachName::of(name.ident(), last.route_type);
    Some(Head {
        key: name.ident().to_owned(),
        title: called.title,
        kind: ProcedureKind::Approach,
        runway: called.runway,
        guidance: published.level(name).unwrap_or(called.guidance),
        transitions: transitions(branches),
    })
}

/// An approach without a final segment leads to no runway.
fn has_final(branches: &[Branch<'_>]) -> bool {
    branches.iter().any(|branch| branch.phase == COMMON_PHASE)
}

/// A departure or an arrival for one runway or for all.
fn route<'a>(name: ProcedureName, (runway, _): &End<'a>, transitions: &[&'a str]) -> Head<'a> {
    Head {
        key: match runway {
            Some(end) => format!("{}{RUNWAY_MARK}{end}", name.ident()),
            None => name.ident().to_owned(),
        },
        title: name.ident().to_owned(),
        kind: name.kind(),
        runway: runway.clone(),
        guidance: ApproachGuidance::Lnav,
        transitions: transitions.to_vec(),
    }
}

/// The runway ends a departure or an arrival is flown from or to. None in the place of one that the
/// file does not have: a procedure can outlive the name of its runway.
fn ends<'a>(
    published: &PublishedLegs,
    name: ProcedureName,
    branches: &[Branch<'a>],
) -> Vec<Option<End<'a>>> {
    let own = branches
        .iter()
        .filter(|branch| branch.phase == RUNWAY_PHASE);
    let mut own = own.map(|branch| branch.ident).peekable();
    if own.peek().is_none() {
        return Vec::from([Some((None, None))]);
    }
    own.flat_map(|branch| {
        let has = |end: &str| published.has_runway(name, end);
        let served = served(branch, has).into_iter();
        let mut ends: Vec<_> = served.map(|end| Some((end, Some(branch)))).collect();
        if ends.is_empty() {
            ends.push(None);
        }
        ends
    })
    .collect()
}

/// The runway ends that a `branch` is for, of those that the airport `has`: `RW04L` for one, `RW04B`
/// for all that lie side by side, and `ALL` for every runway.
fn served(branch: &str, has: impl Fn(&str) -> bool) -> Vec<Option<String>> {
    let Some(end) = branch.strip_prefix("RW") else {
        return Vec::from([None]);
    };
    let ends = match end.strip_suffix('B') {
        Some(number) => SIDES.map(|side| format!("{number}{side}")).to_vec(),
        None => {
            // `RW7` is there for runway 07.
            let is_short = end.chars().take_while(char::is_ascii_digit).count() == 1;
            let nought = if is_short { "0" } else { "" };
            Vec::from([format!("{nought}{end}")])
        }
    };
    let ends = ends.into_iter().filter(|end| has(end));
    ends.map(Some).collect()
}

fn transitions<'a>(branches: &[Branch<'a>]) -> Vec<&'a str> {
    let ways = branches
        .iter()
        .filter(|branch| branch.phase == ENROUTE_PHASE);
    let mut idents = Vec::new();
    for way in ways {
        if !idents.contains(&way.ident) {
            idents.push(way.ident);
        }
    }
    idents
}
