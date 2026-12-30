#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# Copyright (C) 2026 Fang Luo
# Kinds of files, names, sizes, licence lines, other makers' names and the lints of each crate, in
# every file that git knows or would add.
set -euo pipefail
cd "$(dirname "$0")/.."

# These crates are pure logic: every loop has a limit that a reader sees, and overflow is decided.
args=(--root . --words scripts/foreign-words.txt --logic crates/avionics-afcs
    --logic crates/avionics-base --logic crates/avionics-plan --logic crates/avionics-scales
    --logic crates/avionics-servos --logic crates/avionics-systems --logic crates/avionics-terrain
    --logic crates/avionics-traffic --logic crates/avionics-weather --logic crates/cockpit-link)
# X-Plane demands these names, and they hold a word of the list. Nothing else is in these files.
args+=(--words-exempt adapters/cockpit-xplane/src/names.rs
    --words-exempt adapters/avionics-xplane/src/names.rs)
# Unsafe code may stand in these files alone: what calls C, what C calls, and the stand-ins for it.
plugin=adapters/cockpit-xplane-plugin
for file in src/{entry,gl,shared,sim}.rs tests/loads.rs tests/loaded/{sharing,simulator}.rs \
    tests/stand_ins/opengl/{main,sharing}.rs tests/stand_ins/xplm/{main,numbers,user}.rs; do
    args+=(--unsafe "$plugin/$file")
done
# And these, which call Vulkan and Windows. The last is the other program of the test.
for file in gpu gpu/tests textures/raw textures/tests/other; do
    args+=(--unsafe "adapters/glass-shared/src/$file.rs")
done
# Where links are turned off, git writes one as a file that holds its target, and nothing shows that
# it is a link elsewhere.
links="$(git -c core.quotePath=false ls-files -s | grep '^120000 ' || true)"
if [ -n "$links" ]; then
    echo "check-source: a symbolic link hides what is compiled: $links" >&2
    exit 1
fi
files="$(git -c core.quotePath=false ls-files -co --exclude-standard)"
while IFS= read -r file; do
    case "$file" in
        '"'*)
            echo "check-source: a name with quotes or control characters: $file" >&2
            exit 1
            ;;
    esac
    # A file that was deleted but not committed is still listed; a link to nowhere is there.
    if [ -e "$file" ] || [ -L "$file" ]; then printf '%s\n' "$file"; fi
done <<< "$files" | cargo run --quiet --locked -p source-rules -- "${args[@]}"
