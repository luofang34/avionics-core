#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# Copyright (C) 2026 Fang Luo
# Who may build on whom. Each crate has a line below, with the crates of this repository it may
# use and what it may use of the simulator, a window or a GPU, directly or through another crate;
# published libraries are free. A crate without a line is a failure, and so is a tree that cannot
# be read: the check says "ok" only of what it has seen. No crate may bring the simulator's flight
# model along: it is under the LGPL, and nothing here flies an aircraft.
# Usage: scripts/check-boundaries.sh [folder]
set -euo pipefail
export LC_ALL=C
cd "${1:-$(dirname "$0")/..}"

ours='^(avionics|cockpit|glass|sim-glass|(frame-picture|no-allocator|rows|source-rules)$)'
outside='^(sim|flightdeck|navigate|aviate|pilotage|maplibre|wgpu|winit|tokio|world|flightbag|indicate)'
failures=0
seen=' '

fail() {
    echo "check-boundaries: $1" >&2
    failures=$((failures + 1))
}

# check <crate> <crates of ours, "none"> <crates outside, "none">; both are whole names or
# patterns for whole names.
check() {
    local crate="$1" tree names found
    seen="$seen$crate "
    if ! tree="$(cargo tree --locked -p "$crate" -e normal --prefix none --format '{p}')" ||
        ! grep -q "^$crate v" <<<"$tree"; then
        fail "what $crate depends on cannot be read"
        return
    fi
    names="$(cut -d' ' -f1 <<<"$tree" | sort -u)"
    ! grep -q '^jsbsim' <<<"$names" || fail "$crate brings the simulator's flight model along"
    found="$({ grep -E "$ours" <<<"$names" || true; } | { grep -vxE "$crate|$2" || true; })
$({ grep -vE "$ours" <<<"$names" || true; } | { grep -E "$outside" || true; } | { grep -vxE "$3" || true; })"
    [ "$found" = $'\n' ] || fail "$crate depends on $(xargs <<<"$found")"
}

check avionics-afcs avionics-base none
check avionics-base none none
check avionics-memory none none
check avionics-msfs avionics-base none
check avionics-navfiles 'avionics-(base|navpacks)' 'flightbag-(core|airports)|world-.*'
check avionics-navpacks avionics-base 'flightbag-(core|airports)|world-.*'
check avionics-plan avionics-base none
check avionics-record avionics-base none
check avionics-scales none none
check avionics-servos 'avionics-(afcs|base)' none
check avionics-screens 'sim-glass(-(screen|view))?' '.*'
check avionics-simulate 'avionics-(afcs|base|systems|variation)|cockpit-link' 'sim.*|world.*|flightbag.*'
check avionics-variation avionics-base 'world-(core|geomag)'
check avionics-xplane 'avionics-(afcs|base|servos)' none
check glass-instruments 'avionics-scales|sim-glass' 'indicate-.*'
check avionics-systems avionics-base none
check avionics-terrain avionics-base none
check avionics-traffic avionics-base none
check avionics-weather avionics-base none
check cockpit-link avionics-base none
# simd-adler32 is a published library that writes the sums in a PNG, and nothing of the simulator.
check cockpit-page 'avionics-base|cockpit-(link|screen)|glass-pairing' simd-adler32
check cockpit-screen 'avionics-base|cockpit-link' none
check cockpit-xplane 'avionics-base|cockpit-link' none
check cockpit-xplane-plugin 'avionics-base|cockpit-(link|screen|xplane)' none
check glass-pairing none none
check glass-shared none 'wgpu.*'
check sim-glass none 'indicate-.*'
check sim-glass-link none none
check sim-glass-screen sim-glass 'indicate-.*'
check sim-glass-view sim-glass '.*'
check sim-glass-maps 'sim-glass|sim-glass-view' '.*'
check frame-picture 'sim-glass|sim-glass-view' '.*'
check no-allocator 'avionics-(afcs|base|plan|scales|servos|systems)|cockpit-link' none
check rows none none
check source-rules rows none

# Crates with unsafe code. Nobody else may bring one along, not even for a test or behind a feature:
# with it the unsafe code would be in the process of the avionics.
for crate in cockpit-xplane-plugin glass-shared; do
    if ! users="$(cargo tree --locked --workspace --all-features --target all -e all --prefix none \
        --format '{p}' -i "$crate")" || ! grep -q "^$crate v" <<<"$users"; then
        fail "who depends on $crate cannot be read"
        continue
    fi
    users="$(cut -d' ' -f1 <<<"$users" | sort -u | { grep -vx "$crate" || true; })"
    [ -z "$users" ] || fail "$(xargs <<<"$users") depends on $crate, which has unsafe code"
done

members="$(sed -n '/^members = \[/,/^\]/s/^ *"\(.*\)",*$/\1/p' Cargo.toml)"
[ -n "$members" ] || fail "Cargo.toml names no crates"
for member in $members; do
    name="$(sed -n 's/^name = "\(.*\)"$/\1/p' "$member/Cargo.toml" | head -1)"
    case "$seen" in
    *" $name "*) ;;
    *) fail "$member has no line here that says what it may depend on" ;;
    esac
done

[ "$failures" -eq 0 ] || exit 1
echo "check-boundaries: ok"
