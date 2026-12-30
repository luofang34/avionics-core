#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# Copyright (C) 2026 Fang Luo
# Every check of the repository, in gate order. Each cargo step is `--locked`: a lock that does
# not match Cargo.toml is a failure, never an update.
# `--without-slow-maps` runs only the quick ones of the tests of sim-glass-maps that draw, and says so.
set -euo pipefail
cd "$(dirname "$0")/.."

slow_maps=yes
# The modules that are quick without a graphics card. A view ahead takes minutes there.
quick_maps='charts|clock|from_above|open'
case "$*" in
    '') ;;
    --without-slow-maps) slow_maps= ;;
    *)
        echo "usage: scripts/ci.sh [--without-slow-maps]" >&2
        exit 2
        ;;
esac

gate() {
    echo "==> $*"
    "$@"
}

for check in scripts/check-*.sh; do
    gate "$check"
done
gate cargo fmt --check
# The avionics stay fit for a computer without an operating system.
gate cargo check --locked -p avionics-afcs -p avionics-base -p avionics-plan -p avionics-servos -p avionics-systems \
    -p avionics-terrain -p avionics-traffic --target thumbv7em-none-eabihf
# Nothing in the core allocates.
gate cargo build --locked -p no-allocator --target thumbv7em-none-eabihf
gate cargo clippy --locked --workspace --all-targets -- -D warnings
# The stand-ins for X-Plane and for Microsoft Flight Simulator as others get them, without the tests
# around them.
gate cargo clippy --locked -p avionics-xplane --features stand-in -- -D warnings
gate cargo clippy --locked -p avionics-msfs --features stand-in -- -D warnings
# The connection for those who want it. Above, the crate is checked without.
gate cargo clippy --locked -p avionics-msfs --features connection --all-targets -- -D warnings
if [ -n "$slow_maps" ]; then
    gate cargo test --locked --workspace --all-targets --exclude sim-glass-view --exclude frame-picture
else
    gate cargo test --locked --workspace --all-targets --exclude sim-glass-view --exclude frame-picture \
        --exclude sim-glass-maps
    # The tests that draw are those of the module `tests` at the root of the crate. Each runs in a
    # process of its own, so none makes a device beside another.
    gate cargo nextest run --locked -p sim-glass-maps --all-targets \
        -E "not test(/^tests::/) or test(/^tests::($quick_maps)::/)"
fi
# One at a time: the Vulkan loader of Linux crashes now and then when one process makes several
# devices at once.
gate env RUST_TEST_THREADS=1 cargo test --locked -p sim-glass-view -p frame-picture --all-targets
# Examples are no target. Those of the base show what must not compile, that of the recordings the
# bytes of a digest, that of the autopilot how a set of modes is written down.
gate cargo test --locked -p avionics-afcs -p avionics-base -p avionics-msfs -p avionics-record -p avionics-simulate \
    -p avionics-xplane \
    --features avionics-msfs/stand-in,avionics-xplane/stand-in --doc
RUSTDOCFLAGS="-D missing_docs -D rustdoc::broken_intra_doc_links" gate cargo doc --locked --workspace --no-deps
gate cargo build --locked --release --workspace
case "$(uname -s)" in
MINGW* | MSYS*) gate scripts/plugin.sh ;;
*) echo "==> NOT RUN: the plugin for X-Plane, which is built for Windows (scripts/plugin.sh)" ;;
esac
if [ -z "$slow_maps" ]; then
    echo "==> NOT RUN: the tests of sim-glass-maps that draw (adapters/sim-glass-maps/src/tests), but for $quick_maps"
fi
