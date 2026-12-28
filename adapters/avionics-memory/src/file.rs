// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The file of one memory.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::{MemoryError, at};
use crate::salvage;

/// How often a memory is written while it changes, where a caller says nothing else.
pub const WRITTEN_EVERY: Duration = Duration::from_secs(30);

/// What a file gave.
#[derive(Debug)]
pub struct Remembered<T> {
    /// The memory. What was lost of it is as in `T::default()`.
    pub memory: T,
    /// The names of what was lost, in alphabetical order: `entry`, or `entry.field` where the rest of
    /// an entry was read. Of a file that breaks off these are all entries that were not reached.
    pub lost: Vec<String>,
    /// Why the file could not be read as a whole; none when it was.
    pub damage: Option<MemoryError>,
}

/// A memory in a file of its own.
///
/// `T` is a struct with a field for each entry. What serde reads counts as sound, so a type that
/// takes only values that can be has to refuse the others itself.
#[derive(Debug)]
pub struct MemoryFile<T> {
    path: PathBuf,
    every: Duration,
    /// What stands in the file, once that is known.
    kept: Option<Box<T>>,
    /// A damaged file still stands in the place of the next memory.
    is_blocked: bool,
    has_failed: bool,
    looked: Option<Instant>,
}

impl<T: Serialize + DeserializeOwned + Default + Clone + PartialEq> MemoryFile<T> {
    /// The file `<name>.json` in `folder`, which the caller makes.
    #[must_use]
    pub fn in_folder(folder: &Path, name: &str) -> Self {
        Self {
            path: folder.join(format!("{name}.json")),
            every: WRITTEN_EVERY,
            kept: None,
            is_blocked: false,
            has_failed: false,
            looked: None,
        }
    }

    /// The same, written at most once in the time `every`.
    #[must_use]
    pub fn written_every(self, every: Duration) -> Self {
        Self { every, ..self }
    }

    /// What was kept; none if nothing was. A file that cannot be read as a whole is put aside, and
    /// gives those of its entries that can be read by themselves.
    pub fn read_blocking(&mut self) -> Option<Remembered<T>> {
        let (text, unread) = match std::fs::read(&self.path) {
            Ok(text) => (text, None),
            Err(error) if error.kind() == ErrorKind::NotFound => return None,
            Err(error) => (Vec::new(), Some(at(&self.path)(error))),
        };
        let damage = match (unread, serde_json::from_slice::<T>(&text)) {
            (None, Ok(memory)) => {
                self.kept = Some(Box::new(memory.clone()));
                return Some(Remembered {
                    memory,
                    lost: Vec::new(),
                    damage: None,
                });
            }
            (None, Err(source)) => MemoryError::Damaged {
                path: self.path.clone(),
                source,
            },
            (Some(unread), _) => unread,
        };
        // Tried again before anything is written, which then tells of it.
        self.put_aside_blocking().ok();
        let (memory, lost) = salvage::what_is_left(&text);
        Some(Remembered {
            memory,
            lost,
            damage: Some(damage),
        })
    }

    /// Leaves the file to whoever wants to look into it, in the place of one that was put aside
    /// before. The next memory gets a new file. A caller asks for this when a memory that was read as
    /// a whole makes no sense to it.
    ///
    /// # Errors
    ///
    /// When the file cannot be moved. It is tried again before the next memory is written.
    pub fn put_aside_blocking(&mut self) -> Result<(), MemoryError> {
        self.kept = None;
        let aside = self.path.with_extension("unusable.json");
        let moved = match std::fs::rename(&self.path, aside) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            moved => moved.map_err(at(&self.path)),
        };
        self.is_blocked = moved.is_err();
        moved
    }

    /// The unit has come on with what was read, and knows `memory` now. That alone is no reason to
    /// write.
    pub fn begins_with(&mut self, memory: T) {
        if self.kept.is_some() && !self.has_failed {
            self.kept = Some(Box::new(memory));
        }
    }

    /// Whether the memory could not be written the last time.
    #[must_use]
    pub const fn has_failed(&self) -> bool {
        self.has_failed
    }

    /// Writes down what `memory` gives, if at `now` it is time for that. Whoever has power calls this
    /// for every frame. The first call writes at once.
    ///
    /// # Errors
    ///
    /// Those of [`Self::keep_blocking`], and only when it was time to write.
    pub fn step_blocking(
        &mut self,
        now: Instant,
        memory: impl FnOnce() -> T,
    ) -> Result<(), MemoryError> {
        let since = self.looked.map(|then| now.saturating_duration_since(then));
        if since.is_some_and(|since| since < self.every) {
            return Ok(());
        }
        self.looked = Some(now);
        self.keep_blocking(memory())
    }

    /// Writes down `memory` now, unless it is what was written before.
    ///
    /// # Errors
    ///
    /// When it cannot be written, or a damaged file cannot be put aside. The file is then as it was.
    pub fn keep_blocking(&mut self, memory: T) -> Result<(), MemoryError> {
        if self.kept.as_deref() == Some(&memory) {
            return Ok(());
        }
        let written = self.write_blocking(&memory);
        self.has_failed = written.is_err();
        if written.is_ok() {
            self.kept = Some(Box::new(memory));
        }
        written
    }

    /// Puts a whole memory in the place of the one before.
    fn write_blocking(&mut self, memory: &T) -> Result<(), MemoryError> {
        if self.is_blocked {
            self.put_aside_blocking()?;
        }
        let path = &self.path;
        let text = serde_json::to_vec(memory).map_err(|source| MemoryError::Unfit {
            path: path.clone(),
            source,
        })?;
        let new = path.with_extension("new");
        std::fs::write(&new, text).map_err(at(&new))?;
        std::fs::rename(&new, path).map_err(at(path))
    }
}
