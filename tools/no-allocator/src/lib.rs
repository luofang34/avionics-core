// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! Builds only when no core crate allocates.
//!
//! A library for a computer without an operating system has to bring an allocator as soon as
//! one crate in it uses `alloc`. This one brings none, so the compiler refuses to build it
//! then. It is built for that and never run.
#![cfg_attr(target_os = "none", no_std)]

use avionics_afcs as _;
use avionics_base as _;
use avionics_plan as _;
use avionics_scales as _;
use avionics_servos as _;
use avionics_systems as _;
use cockpit_link as _;

#[cfg(target_os = "none")]
mod stop;
