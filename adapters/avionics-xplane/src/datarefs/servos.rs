// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The servos of the autopilot, and the pitch trim that one of them moves.
//!
//! The names, kinds and ranges are those of X-Plane's public list,
//! <https://developer.x-plane.com/datarefs/>. No flight has been made with them yet.

/// Whether somebody else than X-Plane is the brain of its autopilot, and moves the servos. It has been
/// there since version 7.
pub(crate) const OVERRIDE: &str = "sim/operation/override/override_autopilot";
/// How far the servos of the ailerons and of the elevator move them, from minus one to one. X-Plane adds
/// it to what the pilot does. The list says that they can be written while the servos are
/// [held](OVERRIDE).
///
/// What it does not say is assumed. Right and nose up are above zero, as with the yoke. X-Plane goes on
/// with the last places while the servos are held, and with none while nobody holds them.
pub(crate) const PLACES: [&str; 2] = [
    "sim/joystick/servo_roll_ratio",
    "sim/joystick/servo_pitch_ratio",
];
/// Whether the computer of the autopilot has power. X-Plane counts its main switch, the buses and its
/// failures in it.
///
/// It came with X-Plane 12. An older one sends zero here, as for everything that it does not have. So
/// zero says nothing of a servo, and never that one is ready. It is asked for only where the servos hang
/// on that autopilot.
pub(crate) const POWER: &str = "sim/cockpit2/autopilot/autopilot_has_power";

/// The failure of that computer.
pub(crate) const COMPUTER_FAILS: &str = "sim/operation/failures/rel_otto";
/// The failure of all servos at once.
pub(crate) const ALL_FAIL: &str = "sim/operation/failures/rel_auto_servos";
pub(crate) const ROLL_FAILS: &str = "sim/operation/failures/rel_servo_ailn";
pub(crate) const PITCH_FAILS: &str = "sim/operation/failures/rel_servo_elev";
/// The failure of the pitch trim, whose motor is the third servo.
pub(crate) const TRIM_FAILS: &str = "sim/operation/failures/rel_trim_elv";

/// All that are read, beside the [pitch trim](super::PITCH_TRIM).
pub(super) const ALL: [&str; 7] = [
    OVERRIDE,
    PLACES[0],
    PLACES[1],
    ALL_FAIL,
    ROLL_FAILS,
    PITCH_FAILS,
    TRIM_FAILS,
];

/// What is read besides where X-Plane's own autopilot feeds them.
pub(super) const OF_THE_AUTOPILOT: [&str; 2] = [POWER, COMPUTER_FAILS];
