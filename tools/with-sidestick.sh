#!/usr/bin/env bash
# The add-on's tests with a SideStick that isn't out yet: the one in this folder (default: ../sidestick).
#
#   bash tools/with-sidestick.sh [<SideStick's folder>]
#
# In a copy (target/with-sidestick), so neither Cargo.toml nor Cargo.lock changes here. With the versions locked, cargo only warns when
# it can't take the folder's code and tests the old one again: so it's checked, and stops.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
sidestick=$(cd "${1:-../sidestick}" && { pwd -W 2>/dev/null || pwd; })
core="$sidestick/crates/core"
[ -f "$core/Cargo.toml" ] || { echo "with-sidestick: no SideStick in $sidestick" >&2; exit 1; }
copy=target/with-sidestick
rm -rf "$copy"
mkdir -p "$copy"
# As the files are now, changes not committed included.
git ls-files -z --cached --others --exclude-standard | while IFS= read -r -d '' f; do
  [ -f "$f" ] || continue
  mkdir -p "$copy/$(dirname "$f")"
  cp "$f" "$copy/$f"
done
export CARGO_TARGET_DIR="$PWD/target/with-sidestick-build"
cd "$copy"
# Alone, not a part of the folder around it.
printf '\n[workspace]\n' >> Cargo.toml
patch="patch.\"https://github.com/sidestick-gremlin/sidestick\".sidestick-core.path=\"$core\""
cargo update --quiet --config "$patch" -p sidestick-core
used=$(cargo tree --config "$patch" -e dev --depth 1 --prefix none | grep '^sidestick-core ')
case "${used//\\//}" in
  *"($core)"*) echo "with-sidestick: $used" ;;
  *) echo "with-sidestick: cargo would test another SideStick: $used" >&2; exit 1 ;;
esac
cargo test --config "$patch"
