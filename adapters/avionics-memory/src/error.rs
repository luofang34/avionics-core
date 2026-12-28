// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! What goes wrong with a memory.

use std::io;
use std::path::{Path, PathBuf};

/// Why a memory was not read as a whole, or not kept.
#[derive(Debug, thiserror::Error)]
pub enum MemoryError {
    /// A file cannot be used.
    #[error("cannot use {}", path.display())]
    Disk {
        /// Which.
        path: PathBuf,
        /// Why.
        #[source]
        source: io::Error,
    },
    /// The file is not whole, or something in it is none of what is remembered.
    #[error("the memory at {} cannot be read as a whole", path.display())]
    Damaged {
        /// Where it is.
        path: PathBuf,
        /// What is wrong first.
        #[source]
        source: serde_json::Error,
    },
    /// The memory is of a form that cannot be written.
    #[error("the memory for {} cannot be written as a text", path.display())]
    Unfit {
        /// Where it was to be.
        path: PathBuf,
        /// Why.
        #[source]
        source: serde_json::Error,
    },
}

/// Names what a failure of the disk was about.
pub(crate) fn at(path: &Path) -> impl FnOnce(io::Error) -> MemoryError + use<> {
    let path = path.to_owned();
    move |source| MemoryError::Disk { path, source }
}
