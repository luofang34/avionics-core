// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The sums by which a file is known to be the one that was published.

use sha2::{Digest as _, Sha256};

/// Whether `file` has the SHA-256 `listed`, in hexadecimal digits. Without one, nobody can say
/// that it has not.
pub(crate) fn is_listed(file: &[u8], listed: Option<&str>) -> bool {
    listed.is_none_or(|listed| {
        let sum = flightbag_core::lower_hex(&Sha256::digest(file));
        sum.eq_ignore_ascii_case(listed)
    })
}
