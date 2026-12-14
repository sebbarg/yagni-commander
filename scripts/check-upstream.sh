#!/usr/bin/env bash
# Whether the gpui that the newest gpui-kit on crates.io builds on fixes one
# of the gpui problems we work around or live with (ARCHITECTURE), so that
# upgrading gpui-kit gets us the fix. Run weekly by
# .github/workflows/upstream-watch.yml.
#
#   scripts/check-upstream.sh <check> [crate-file]
#
# Checks:
#   menu-keys     gpui_platform_macos `key_to_menu_equivalent` maps Enter and
#                 Tab, so the native macOS menu can show them (Gotchas, menu
#                 shortcut labels; actions::hide_native_menu_keys).
#   x11-position  gpui_platform_linux sets a position in the X11 window's
#                 WM_NORMAL_HINTS, so KWin restores and centers the window
#                 (Known issues).
#
# Prints the version of the gpui crate checked. Exit 0: fixed; 1: not yet;
# 2: the check failed. Needs cargo. A local .crate file skips the download
# (for trying the script).
set -euo pipefail

check=${1:-}
case $check in
menu-keys) name=gpui_platform_macos file='*/src/events.rs' ;;
x11-position) name=gpui_platform_linux file='*/src/linux/x11/window.rs' ;;
*)
    echo "usage: $0 menu-keys|x11-position [crate-file]" >&2
    exit 2
    ;;
esac

agent="yagni-commander upstream check (github.com/sebbarg/yagni-commander)"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

if [[ $# -gt 1 ]]; then
    crate=$2
    version=$(basename "$crate" .crate)
    version=${version#"$name"-}
else
    # gpui-kit pins its gpui, so a gpui release alone doesn't reach us: let
    # cargo resolve the newest gpui-kit and take the version it picks
    # (whatever Rust is installed here).
    mkdir -p "$work/kit/src"
    touch "$work/kit/src/lib.rs"
    cat >"$work/kit/Cargo.toml" <<'EOF'
[package]
name = "kit"
version = "0.0.0"
edition = "2021"

[dependencies]
gpui-kit = "*"
EOF
    CARGO_RESOLVER_INCOMPATIBLE_RUST_VERSIONS=allow \
        cargo generate-lockfile --quiet --manifest-path "$work/kit/Cargo.toml" ||
        { echo "cannot resolve the newest gpui-kit" >&2; exit 2; }
    version=$(grep -A1 -Fx "name = \"$name\"" "$work/kit/Cargo.lock" |
        sed -n 's/^version = "\(.*\)"$/\1/p') || true
    [[ $version && $version != *$'\n'* ]] ||
        { echo "not exactly one $name under the newest gpui-kit: ${version:-none}" >&2; exit 2; }
    crate=$work/$name.crate
    curl -fsSL -A "$agent" -o "$crate" \
        "https://static.crates.io/crates/$name/$name-$version.crate" ||
        { echo "cannot download $name $version" >&2; exit 2; }
fi

tar -xzf "$crate" -C "$work" --wildcards "$file" ||
    { echo "no ${file#*/} in $name $version" >&2; exit 2; }
# The glob matches the one file extracted.
# shellcheck disable=SC2206
files=("$work"/$file)
source_file=${files[0]}

case $check in
menu-keys)
    # The match arms of the key table, up to its catch-all.
    table=$(sed -nE '/fn key_to_menu_equivalent/,/_ =>/p' "$source_file")
    [[ -n $table ]] || { echo "no key table in $name $version" >&2; exit 2; }
    echo "$version"
    grep -q '"enter" =>' <<<"$table" && grep -q '"tab" =>' <<<"$table" && exit 0
    ;;
x11-position)
    grep -q 'WmSizeHints::new' "$source_file" ||
        { echo "no WmSizeHints in $name $version" >&2; exit 2; }
    echo "$version"
    grep -q 'size_hints\.position' "$source_file" && exit 0
    ;;
esac
exit 1
