// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What is left of a memory that cannot be read as a whole: every entry that can be read by itself.

use std::fmt;

use serde::de::{DeserializeOwned, MapAccess, Visitor};
use serde::{Deserializer as _, Serialize};
use serde_json::{Map, Value};

/// Entries of a memory, or fields of an entry, by their names.
type Parts = Map<String, Value>;

/// The memory that `text` still has, and the names of what is lost.
pub(crate) fn what_is_left<T>(text: &[u8]) -> (T, Vec<String>)
where
    T: Serialize + DeserializeOwned + Default,
{
    let new = match serde_json::to_value(T::default()) {
        Ok(Value::Object(parts)) => parts,
        _ => Parts::new(),
    };
    let mut found = Found::default();
    // Why the text ends or breaks off is known: it could not be read as a whole. What stands
    // before that place is as good as ever.
    let is_cut = serde_json::Deserializer::from_slice(text)
        .deserialize_map(&mut found)
        .is_err();
    let Found { mut names, parts } = found;
    // An entry that a whole text does not have was never written, and is not lost.
    if is_cut {
        names.extend(new.keys().cloned());
    }
    let missing = names.iter().filter(|name| !parts.contains_key(*name));
    let mut lost: Vec<String> = missing.cloned().collect();
    let mut sound = new.clone();
    for (name, part) in parts {
        let (part, without) = legible::<T>(&new, &name, part);
        lost.extend(without);
        if let Some(part) = part {
            sound.insert(name, part);
        }
    }
    let memory = serde_json::from_value(Value::Object(sound)).unwrap_or_else(|_| {
        // Each was sound, and all together are not.
        lost = std::mem::take(&mut names);
        T::default()
    });
    lost.sort_unstable();
    lost.dedup();
    (memory, lost)
}

/// `part`, or as much of it as can be read, and the names of what cannot.
fn legible<T: DeserializeOwned>(
    new: &Parts,
    name: &str,
    part: Value,
) -> (Option<Value>, Vec<String>) {
    if can_be_read::<T>(new, name, &part) {
        return (Some(part), Vec::new());
    }
    if let Value::Object(fields) = part {
        let (sound, damaged): (Parts, Parts) = fields.into_iter().partition(|(field, value)| {
            let alone = Parts::from_iter([(field.clone(), value.clone())]);
            can_be_read::<T>(new, name, &Value::Object(alone))
        });
        let rest = Value::Object(sound);
        if can_be_read::<T>(new, name, &rest) {
            let lost = damaged.keys().map(|field| format!("{name}.{field}"));
            return (Some(rest), lost.collect());
        }
    }
    (None, vec![name.to_owned()])
}

/// Whether a `new` memory with `part` as its entry of this `name` can be read.
fn can_be_read<T: DeserializeOwned>(new: &Parts, name: &str, part: &Value) -> bool {
    let mut parts = new.clone();
    parts.insert(name.to_owned(), part.clone());
    serde_json::from_value::<T>(Value::Object(parts)).is_ok()
}

/// What is whole of a text that may end anywhere.
#[derive(Default)]
struct Found {
    /// Every name, also that of an entry in the middle of which the text ends.
    names: Vec<String>,
    parts: Parts,
}

impl<'de> Visitor<'de> for &mut Found {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the entries of a memory")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(name) = map.next_key::<String>()? {
            self.names.push(name.clone());
            let part = map.next_value()?;
            self.parts.insert(name, part);
        }
        Ok(())
    }
}
