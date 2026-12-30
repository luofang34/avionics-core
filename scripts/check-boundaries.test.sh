#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# Copyright (C) 2026 Fang Luo
# The boundary check passes a clean tree, and fails on a forbidden crate of ours or from outside,
# on a tree it cannot read and on a crate without a line. A stand-in for cargo prints what each
# case needs.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(mktemp -d)"
trap 'rm -rf "$root"' EXIT
mkdir "$root/bin"

# Runs the check with a cargo of the given body, on a workspace of the given crates; $crate in
# the body is the crate that is asked for.
run() {
    local body="$1" member
    shift
    # Who uses a crate, `-i`, is asked for apart: nobody but itself, or also $user.
    printf '#!/usr/bin/env bash\nwhile [ "$#" -gt 0 ] && [ "$1" != -p ] && [ "$1" != -i ]; do shift; done\ncrate="${2:-}"\nif [ "${1:-}" = -i ]; then echo "$crate v0.1.0"; echo "%s v0.1.0"; exit; fi\n%s\n' "${user:-\$crate}" "$body" >"$root/bin/cargo"
    chmod +x "$root/bin/cargo"
    {
        echo 'members = ['
        for member in "$@"; do printf '    "%s",\n' "$member"; done
        echo ']'
    } >"$root/Cargo.toml"
    for member in "$@"; do
        mkdir -p "$root/$member"
        printf '[package]\nname = "%s"\n' "${member##*/}" >"$root/$member/Cargo.toml"
    done
    PATH="$root/bin:$PATH" bash "$here/check-boundaries.sh" "$root" >/dev/null 2>&1
}

fail() {
    echo "check-boundaries.test: $1" >&2
    exit 1
}

# What one crate depends on besides itself; the others have a clean tree.
of() { printf 'echo "$crate v0.1.0"; echo "libm v0.2.0"; if [ "$crate" = %s ]; then echo "%s v1.0.0"; fi' "$1" "$2"; }
base=crates/avionics-base

run 'echo "$crate v0.1.0"; echo "libm v0.2.0"' $base || fail "a clean tree is refused"
run "$(of sim-glass-maps sim-glass-view)" $base || fail "a crate that has a line for it is refused"
run "$(of sim-glass-view wgpu)" $base || fail "the GPU is refused where frames are drawn"
if run "$(of sim-glass-maps jsbsim)" $base; then fail "the flight model passes under the maps"; fi
if run "$(of sim-glass-view jsbsim)" $base; then fail "the flight model passes under the view"; fi
if run "$(of frame-picture jsbsim)" $base; then fail "the flight model passes under the pictures"; fi
if run "$(of avionics-base wgpu)" $base; then fail "a forbidden crate from outside passes"; fi
if run "$(of sim-glass avionics-base)" $base; then fail "the avionics pass under the drawing"; fi
if run "$(of avionics-base glass-charts)" $base; then fail "the drawing passes under the avionics"; fi
if run "$(of avionics-scales sim-glass)" $base; then fail "the drawing passes under the scales"; fi
run "$(of glass-instruments avionics-scales)" $base || fail "the scales are refused under what draws them"
if run "$(of avionics-systems sim-glass)" $base; then fail "the drawing passes under the systems"; fi
run "$(of avionics-systems avionics-base)" $base || fail "the base is refused under the systems"
if run "$(of avionics-afcs avionics-plan)" $base; then fail "the plan passes under the autopilot"; fi
run "$(of avionics-afcs avionics-base)" $base || fail "the base is refused under the autopilot"
if run "$(of avionics-servos avionics-xplane)" $base; then fail "a simulator passes under the servos"; fi
run "$(of avionics-servos avionics-afcs)" $base || fail "the autopilot is refused under the servos"
if run "$(of avionics-plan sim-glass)" $base; then fail "the drawing passes under the plan"; fi
run "$(of avionics-plan avionics-base)" $base || fail "the base is refused under the plan"
if run "$(of sim-glass cockpit-link)" $base; then fail "the messages to a cockpit pass under the drawing"; fi
if run "$(of sim-glass-view sim-glass-maps)" $base; then fail "the maps pass under the view"; fi
if run "$(of sim-glass-screen wgpu)" $base; then fail "the graphics card passes under a screen in memory"; fi
if run "$(of avionics-base rows)" $base; then fail "a check tool passes under the avionics"; fi
if run 'echo "$crate v0.1.0"' $base crates/avionics-unknown; then fail "a crate without a line passes"; fi
if run 'echo "$crate v0.1.0"'; then fail "a manifest without crates passes"; fi
if run 'exit 101' $base; then fail "a tree that cannot be read passes"; fi
if run 'true' $base; then fail "an empty tree passes"; fi
user=sim-glass-view
if run 'echo "$crate v0.1.0"' $base; then fail "a crate uses one with unsafe code"; fi
echo "check-boundaries.test: ok"
