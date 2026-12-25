#!/usr/bin/env bash
# Smoke test of the real app on a virtual X display (Linux only).
#
# Starts the debug build under Xvfb, drives it with xdotool through the main
# features, checks the results on disk and saves screenshots for a visual
# review. Config, state and trash live in a temporary folder, never in the
# user's real ones (F8 uses the real trash code, into that folder's trash).
#
# usage: scripts/smoke.sh [screenshot-dir]   (default: target/smoke)
#   Needs: Xvfb, xdotool, ImageMagick (import), a Vulkan driver (Mesa llvmpipe
#   is fine). Builds with cargo first. Exits non-zero if a check fails.
#   SMOKE_DELAY (seconds between keys, default 0.4) and SMOKE_DISPLAY
#   (default :99) can be set in the environment.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d /tmp/yagni-smoke.XXXXXX)
shots=${1:-$root/target/smoke}
delay=${SMOKE_DELAY:-0.4}
display=${SMOKE_DISPLAY:-:99}
cargo=${CARGO:-$(command -v cargo || echo "$HOME/.cargo/bin/cargo")}

for tool in Xvfb setxkbmap xdotool xprop import xclip; do
    command -v "$tool" >/dev/null || { echo "smoke: $tool is not installed" >&2; exit 2; }
done

"$cargo" build --manifest-path "$root/Cargo.toml" -q
app=$root/target/debug/yagni-commander

mkdir -p "$shots" "$work/xdg" "$work/config/yagni-commander" "$work/state" "$work/data" "$work/tmp"
chmod 700 "$work/xdg"
# TMPDIR: the app's private copies (F3 in an archive, F4 on a host) go there.
export DISPLAY=$display XDG_RUNTIME_DIR=$work/xdg XDG_CONFIG_HOME=$work/config \
    XDG_STATE_HOME=$work/state XDG_DATA_HOME=$work/data TMPDIR=$work/tmp
# A stand-in for xdg-open (Enter on a file): records its argument, opens
# nothing.
mkdir -p "$work/bin"
printf '#!/bin/sh\necho "$1" >>"%s/opened"\n' "$work" >"$work/bin/xdg-open"
chmod +x "$work/bin/xdg-open"
export PATH="$work/bin:$PATH"
# A stand-in terminal (Ctrl-Shift-T): records the folder it started in.
printf '#!/bin/sh\npwd >"%s/terminal-ran-in"\n' "$work" >"$work/bin/fake-terminal"
chmod +x "$work/bin/fake-terminal"
export TERMINAL=fake-terminal
# The same for the terminal setting: records its argument too.
printf '#!/bin/sh\necho "$1 $(pwd)" >"%s/terminal-ran-in"\n' "$work" >"$work/bin/fake-terminal-arg"
chmod +x "$work/bin/fake-terminal-arg"
# A stand-in editor: records the file it was given and exits at once.
printf '#!/bin/sh\necho "$1" >>"%s/edited"\n' "$work" >"$work/bin/fake-editor"
chmod +x "$work/bin/fake-editor"
printf '#!/bin/sh\necho "$1" >"%s/user-command"\n' "$work" >"$work/bin/smoke-command"
chmod +x "$work/bin/smoke-command"
printf '# smoke config\neditor = "fake-editor"\nlog = true\ncheck_updates = false\nshared_clipboard = "smokehost"\n\n[[commands]]\nname = "&Smoke"\ncommand = "smoke-command {active_path}"\n\n[[commands]]\nname = "A long one"\ncommand = "smoke-command --first-option=value --second-option=value --third-option=value --fourth-option=value {active_dir} {active_path}"\n\n[[commands]]\nname = "&Host"\ncommand = "smoke-command ssh-remote+{active_host}:{active_path}"\n' >"$work/config/yagni-commander/config.toml"
# Two applications for text files (Shift-Enter), found through the
# temporary XDG folders; the first is the default. Each records its file.
mkdir -p "$work/data/applications"
for kind in editor viewer; do
    printf '#!/bin/sh\necho "$1" >"%s/opened-with-%s"\n' "$work" "$kind" >"$work/bin/smoke-$kind"
    chmod +x "$work/bin/smoke-$kind"
    printf '[Desktop Entry]\nType=Application\nName=Smoke %s\nExec=smoke-%s %%f\nMimeType=text/plain;\n' \
        "${kind^}" "$kind" >"$work/data/applications/smoke-$kind.desktop"
done
printf '[Default Applications]\ntext/plain=smoke-editor.desktop\n' >"$work/config/mimeapps.list"
# A stand-in ssh for remote folders: OpenSSH's sftp-server over the pipes,
# in the folder that becomes the login folder (no sshd, no network).
remote=$work/remote
mkdir -p "$remote"
printf fetched >"$remote/fetch.txt"
printf before >"$remote/edit-me.txt"
# The same places as core's `sftp::SERVER_PATHS`.
sftp_server=${YAGNI_SFTP_SERVER:-}
for candidate in /usr/lib/openssh/sftp-server /usr/lib/ssh/sftp-server \
    /usr/libexec/openssh/sftp-server /usr/libexec/sftp-server \
    /opt/homebrew/opt/openssh/libexec/sftp-server /usr/local/opt/openssh/libexec/sftp-server; do
    [[ -n $sftp_server ]] && break
    [[ -x $candidate ]] && sftp_server=$candidate
done
[[ -n $sftp_server ]] || { echo "smoke: OpenSSH's sftp-server is needed (Debian/Ubuntu: openssh-sftp-server) or YAGNI_SFTP_SERVER" >&2; exit 2; }
printf '#!/bin/sh\ncd "%s" && exec "%s"\n' "$remote" "$sftp_server" >"$work/bin/ssh"
chmod +x "$work/bin/ssh"
# An old log file that startup must delete.
logs=$work/state/yagni-commander/logs
mkdir -p "$logs"
: >"$logs/operations-2020-01-01.log"

left=$work/left
right=$work/right
mkdir -p "$left/docs" "$left/.config" "$right"
printf hello >"$left/notes.txt"
printf secret >"$left/.hidden"
printf old >"$right/notes.txt"
# The right folder is a Git repository: its path header shows "main"
# (01-start), and "main •" once files are copied there.
git -C "$right" -c init.defaultBranch=main init -q
git -C "$right" add notes.txt
git -C "$right" -c user.name=smoke -c user.email=smoke@example.com commit -qm smoke
printf move >"$left/movable.txt"
printf '#!/bin/sh\necho ran >"%s/ran"\n' "$work" >"$left/run.sh"
chmod +x "$left/run.sh"
seq 1 200000 | sed 's/^/line /' >"$left/big.txt"
mkdir -p "$left/yc-pics"
cp "$root/app-icon/hicolor/48x48/apps/yagni-commander.png" "$left/yc-pics/logo.png"
printf '# Guide\n\nSome **bold** text and a [link](https://example.com).\n\nLogo: ![logo](yc-pics/logo.png) Badge: ![remote badge](https://example.com/b.svg)\n\n## Second heading\n\n- one\n- two\n\n| Key | Action |\n|-----|--------|\n| F3  | View   |\n\n```rust\nfn main() { let s = "code block"; }\n```\n' >"$left/guide.md"
head -c 300000 /dev/zero | tr '\0' 'x' >"$left/oneline.txt"
mkdir -p "$left/many"
(cd "$left/many" && seq 1 150000 | xargs touch)

pids=()
cleanup() {
    for pid in "${pids[@]}"; do kill "$pid" 2>/dev/null || true; done
}
# The temporary folder is kept only when a check failed, for its app.log.
trap cleanup EXIT

# -noreset: Xvfb resets its keymap whenever its last client leaves, which would
# undo setxkbmap (and the app quits and restarts below).
Xvfb "$display" -noreset -screen 0 1280x860x24 >/dev/null 2>&1 &
pids+=($!)
sleep 1
# Newer xkeyboard-config (Ubuntu 26.04) gives the F-keys a five-level type for
# Ctrl-Alt-Fn console switching; xdotool then holds Alt with every F-key, so F7
# arrived as Alt-F7.
setxkbmap -option srvrkeys:none
"$app" "$left" "$right" >"$work/app.log" 2>&1 &
pids+=($!)

failures=0
pass() { echo "  ok    $1"; }
fail() {
    echo "  FAIL  $1" >&2
    failures=$((failures + 1))
}
# check "description" command...: passes once the command succeeds (5 s).
check() {
    local what=$1
    shift
    for _ in $(seq 50); do
        if "$@" 2>/dev/null; then
            pass "$what"
            return
        fi
        sleep 0.1
    done
    fail "$what"
}
keys() {
    for key in "$@"; do
        xdotool key "$key"
        sleep "$delay"
    done
}
typed() {
    xdotool type --delay 40 "$1"
    sleep "$delay"
}
shot() { import -window root "$shots/$1.png"; }
has() { [[ $(cat "$1") == "$2" ]]; }
last_line() { [[ $(tail -1 "$1") == "$2" ]]; }
title_is() { [[ $(xdotool getwindowname "$window") == "$1 - yagni-commander" ]]; }
# The app id: WM_CLASS on X11 (the Wayland app_id is the same string).
app_id() { xprop -id "$1" WM_CLASS | grep -q '= "yagni-commander", "yagni-commander"$'; }

for _ in $(seq 50); do
    window=$(xdotool search --name yagni-commander 2>/dev/null | head -1) && break
    sleep 0.2
done
[[ -n ${window:-} ]] || { echo "smoke: the app did not start; see $work/app.log" >&2; exit 1; }
xdotool windowfocus "$window"
sleep 1

echo "smoke: $work"
shot 01-start
check "main window app id" app_id "$window"

echo "quick search"
typed no
shot 02-quick-search
keys Escape

echo "Right and Left step through the quick search's matches"
clipboard() { [[ $(xclip -o -selection clipboard) == "$1" ]]; }
typed m
keys Right
shot 02e-quick-search-next
keys Escape ctrl+shift+c
check "Right went from the folder many to movable.txt" clipboard movable.txt
typed m
keys Left Left
keys Escape ctrl+shift+c
check "Left wrapped round and back to many" clipboard many

echo "Shift-Down toggles the entries it leaves, Shift-Up toggles them back"
keys Home Down shift+Down shift+Down
shot 02a-shift-select
keys Up shift+Up shift+Up
shot 02b-shift-deselect
keys Home

echo "Enter on a file hands it to xdg-open"
typed notes
keys Escape Return
check "xdg-open got notes.txt" has "$work/opened" "$left/notes.txt"
echo "Enter on an executable script runs it"
typed run
keys Escape Return
check "run.sh ran" has "$work/ran" ran
check "run.sh not handed to xdg-open" has "$work/opened" "$left/notes.txt"

echo "Shift-Enter opens a file with an application picked from a list"
typed notes
keys Escape shift+Return
shot 02c-open-with
keys Down Return
check "Smoke Viewer got notes.txt" has "$work/opened-with-viewer" "$left/notes.txt"
keys shift+Return Return
check "the default, Smoke Editor, got notes.txt" has "$work/opened-with-editor" "$left/notes.txt"

echo "F7 new directory"
keys F7
typed made
keys Return
check "made/ created" test -d "$left/made"

echo "Shift-F4 new file"
keys shift+F4
typed new.txt
keys Return
check "new.txt created" test -f "$left/new.txt"
check "the editor got new.txt" last_line "$work/edited" "$left/new.txt"

echo "F2 rename (the name is preselected up to the extension)"
keys F2
typed renamed
keys Return
check "new.txt renamed to renamed.txt" test -f "$left/renamed.txt"

echo "F5 copy onto an existing file: Enter overwrites (preselected)"
typed notes
keys F5 Return
sleep 1
shot 03-conflict
keys Return
check "right/notes.txt overwritten" has "$right/notes.txt" hello
check "left/notes.txt kept" has "$left/notes.txt" hello

echo "F6 move"
typed made
keys F6 Return
check "made/ moved to the right" test -d "$right/made"
check "made/ gone from the left" test ! -e "$left/made"

echo "F5 one file under a new name (the name is preselected)"
typed notes
keys F5
typed notes2
shot 03b-copy-rename
keys Return
check "copied as right/notes2.txt" has "$right/notes2.txt" hello

echo "F6 one file to a full path with new folders"
typed movable
keys F6 ctrl+a
typed "$right/new/sub/moved.txt"
keys Return
check "moved into new folders" has "$right/new/sub/moved.txt" move
check "movable.txt gone from the left" test ! -e "$left/movable.txt"

echo "F8 trash (into the temporary trash)"
typed renamed
keys F8
shot 04-trash-confirm
keys Return
check "renamed.txt gone" test ! -e "$left/renamed.txt"
check "renamed.txt in the trash" test -f "$work/data/Trash/files/renamed.txt"

echo "Shift-Del delete permanently"
printf bye >"$left/doomed.txt"
keys ctrl+r
typed doomed
keys shift+Delete
shot 05-delete-confirm
keys Return
check "doomed.txt deleted" test ! -e "$left/doomed.txt"
check "doomed.txt not in the trash" test ! -e "$work/data/Trash/files/doomed.txt"

echo "Alt-F5 pack a folder with a link (stored), Alt-F6 extract it"
mkdir -p "$left/bundle"
printf hello >"$left/bundle/hi.txt"
ln -s hi.txt "$left/bundle/link"
keys ctrl+r
typed bundle
keys Escape alt+F5
shot 08a-pack-prompt
keys Return            # into the right panel as bundle.zip
sleep 1
shot 08b-link-prompt
keys Right Return      # Store as link
check "bundle.zip written" test -f "$right/bundle.zip"
check "zip lists the files" python3 -c 'import sys, zipfile; n = sorted(zipfile.ZipFile(sys.argv[1]).namelist()); sys.exit(0 if n == ["bundle/", "bundle/hi.txt", "bundle/link"] else 1)' "$right/bundle.zip"
keys Tab               # the right panel
typed bundle.z
keys Escape alt+F6
keys ctrl+a
typed "$work/unpacked"
keys Return
check "extracted the file" has "$work/unpacked/bundle/hi.txt" hello
check "extracted the link" test -L "$work/unpacked/bundle/link"

echo "Alt-F9 extracts a .tar.gz made by tar"
tar -C "$left" -czf "$right/docs.tar.gz" docs
keys ctrl+r
typed docs.tar
keys Escape alt+F9
keys ctrl+a
typed "$work/untarred"
keys Return
check "tar.gz extracted" test -d "$work/untarred/docs"
keys Tab               # back to the left panel

echo "Alt-F6 asks for a zip's password"
if command -v zip >/dev/null; then
    mkdir -p "$work/locked/secret"
    printf hidden >"$work/locked/secret/s.txt"
    (cd "$work/locked" && zip -q -r -P pw "$left/secret.zip" secret)
    keys ctrl+r
    typed secret.z
    keys Escape alt+F6 ctrl+a
    typed "$work/unlocked"
    keys Return
    sleep 1
    shot 08c-password-prompt
    typed pw
    keys Return
    check "password zip extracted" has "$work/unlocked/secret/s.txt" hidden
else
    echo "  skip  no zip command: the password prompt is not checked"
fi

echo "Ctrl-Shift-C copies the name under the cursor, Ctrl-Alt-C the folder holding it"
typed notes
keys Escape ctrl+shift+c
check "Ctrl-Shift-C copied the name" clipboard notes.txt
typed docs
keys Escape ctrl+alt+c
check "Ctrl-Alt-C copied the parent" clipboard "$left"
keys Home ctrl+alt+c
check "Ctrl-Alt-C on .. copied the panel's own folder" clipboard "$left"
echo "Ctrl-C/Ctrl-X and Ctrl-V copy and move files, with their paths on the clipboard as text"
printf c >"$left/clip-copy.txt"
printf m >"$left/clip-move.txt"
keys ctrl+r
typed clip-c
keys Escape ctrl+c
check "Ctrl-C put the path on the clipboard" clipboard "$left/clip-copy.txt"
shot 02d-clipboard-status
keys Tab ctrl+v
check "Ctrl-V copied into the right panel" has "$right/clip-copy.txt" c
check "the copy's source stays" test -f "$left/clip-copy.txt"
keys Tab
typed clip-m
keys Escape ctrl+x
keys Tab shift+Insert
check "Shift-Ins moved the cut file" has "$right/clip-move.txt" m
check "the cut file left its folder" test ! -e "$left/clip-move.txt"
keys Tab
typed clip-c
keys Escape ctrl+Insert Escape
check "Escape kept the text" clipboard "$left/clip-copy.txt"
echo "Ctrl-C in a text field copies its text"
keys F7
typed typed-text
keys ctrl+a ctrl+c
check "the field's text copied" clipboard typed-text
keys Escape
echo "Ctrl-C in an error box copies its text"
keys F7
typed docs
keys Return            # "docs" exists: an error box
keys ctrl+c
check "the error copied" sh -c 'xclip -o -selection clipboard | head -1 | grep -qx "Cannot create directory"'
shot 01b-error-box
keys Return Escape     # dismiss, then cancel the prompt

echo "menu: Files > Compare by content on two selected folders"
mkdir -p "$left/cmp1" "$left/cmp2"
printf a >"$left/cmp1/x"
printf b >"$left/cmp2/x"
printf o >"$left/cmp1/only"
keys ctrl+r
typed cmp1
keys Escape Insert Insert
# Compare by content is the 14th Files item.
keys F10 Down Down Down Down Down Down Down Down Down Down Down Down Down Down
shot 08d-menu-compare
keys Return
sleep 1
shot 08e-compare-result
keys ctrl+c
check "compare listed the differences" clipboard "$(printf 'Compare\nThe folders differ:\nonly in cmp1: only\ndifferent: x')"
keys Return
typed cmp1
keys Escape Insert Insert   # deselect

echo "Alt-Enter shows a folder's properties"
mkdir -p "$left/propdir/sub"
printf 12345 >"$left/propdir/a.txt"
printf 123 >"$left/propdir/sub/b.txt"
keys ctrl+r
typed propdir
keys Escape alt+Return
sleep 1
shot 08h-properties
keys ctrl+c
check "properties counted the folder" bash -c 'xclip -o -selection clipboard | grep -qx "Contains: 2 files, 1 folder"'
check "properties added up the sizes" bash -c 'xclip -o -selection clipboard | grep -qx "Size: 8 bytes (8 B)"'
keys Escape

echo "Alt-Shift-Enter counts every folder's size into the Size column"
keys alt+shift+Return
sleep 1
shot 08h1-folder-sizes

echo "Shift-F5 copies a file beside itself (the name is preselected)"
printf twin >"$left/twin.txt"
keys ctrl+r
typed twin
keys Escape shift+F5
typed twin2
shot 08h2-copy-here
keys Return
check "copied as left/twin2.txt" has "$left/twin2.txt" twin

echo "menu: Alt-M opens Mark (TC's selection menu)"
keys alt+m
shot 08h3a-menu-mark
keys Escape

echo "Num+ selects by a mask, Num* inverts twice, F8 trashes the selection"
keys KP_Add
typed "twin*"
shot 08h3-select-group
keys Return KP_Multiply KP_Multiply
shot 08h4-selected
keys F8 Return
check "twin.txt trashed" test ! -e "$left/twin.txt"
check "twin2.txt trashed" test ! -e "$left/twin2.txt"
check "propdir kept" test -d "$left/propdir"

echo "Alt-Left goes back, Alt-Right forward, Alt-Down lists the folder history"
typed propdir
keys Escape Return
check "into propdir" title_is "$left/propdir"
keys alt+Left
check "Alt-Left went back" title_is "$left"
keys alt+Right
check "Alt-Right went forward" title_is "$left/propdir"
keys alt+Down
shot 08h5-folder-history
keys Down Return
check "a pick in the history went there" title_is "$left"

echo "Alt-F7 finds files: by name with an exclude, feed to listbox, F5; by content, go to file"
mkdir -p "$left/findme/deep" "$left/findme/target"
printf 'fn a' >"$left/findme/a.rs"
printf 'a needle' >"$left/findme/deep/b.rs"
printf needle >"$left/findme/target/c.rs"
keys ctrl+r
typed findme
keys Escape Return alt+F7
typed '*.rs | target/'
keys Return
sleep 1
shot 08i-find-dialog
# The Skip folders popup must paint over the dialog (only a screenshot
# shows that): Shift-Tab from the list reaches the control.
keys shift+Tab shift+Tab shift+Tab shift+Tab shift+Tab shift+Tab shift+Tab space
shot 08i1-find-skip-popup
keys Escape
xdotool key --clearmodifiers Tab Tab Tab Tab Tab Tab Tab
sleep "$delay"
# The results list has focus: Tab reaches the buttons (ringed, the list's
# cursor muted), Right selects Feed.
keys Tab
shot 08i2-find-buttons-focused
keys Right Return
shot 08j-find-results-panel
# Fed into a new tab on the left; the first tab stays in findme.
check "results fed to a new tab" title_is "$left/findme"
keys ctrl+a F5 ctrl+a
typed "$right"
keys Return
check "found a.rs copied" has "$right/a.rs" "fn a"
check "found deep/b.rs copied flat" has "$right/b.rs" "a needle"
check "target/ excluded" test ! -e "$right/c.rs"
# Alt-T: Containing text, from Search for.
keys BackSpace alt+F7 alt+t
typed needle
keys Return
sleep 1
shot 08k-find-content
# F4 on a result opens the editor; the dialog stays.
keys F4
check "F4 on a result opened the editor" last_line "$work/edited" "$left/findme/deep/b.rs"
keys Return
check "go to file opened its folder" title_is "$left/findme/deep"
# Closing the results tab shows the tab searched from, still in findme.
keys ctrl+w
check "the tab searched from kept its folder" title_is "$left/findme"
keys BackSpace
check "back in left after find" title_is "$left"
keys Tab
check "right back on right" title_is "$right"
keys Tab

echo "Ctrl-Shift-T starts \$TERMINAL in the active panel's folder"
keys ctrl+shift+t
check "terminal started in left" has "$work/terminal-ran-in" "$left"

echo "Ctrl-. hidden files"
keys ctrl+period
shot 07-hidden-shown
keys ctrl+period

echo "menu: a lone Alt opens it, Escape closes it"
keys alt
shot 07a-menu-files
keys Escape

echo "menu: Alt-F opens Files, Escape closes it"
keys alt+f
shot 07a2-menu-alt-f
keys Escape

echo "menu: F10, Show > Hidden files"
keys F10 Right Right Right
shot 07b-menu-show
keys Down Return
shot 07c-hidden-from-menu
keys ctrl+period

echo "menu: Help > About"
keys F10 Left Down Return
shot 07d-about
keys Return

echo "settings: Ctrl-, opens it; Space toggles the sort switch; Enter is OK, Escape cancels"
cfg=$work/config/yagni-commander/config.toml
keys ctrl+comma
shot 07e-settings
# OK has focus on opening; Tab goes round to Theme, then Editor, Terminal.
keys Tab Tab Tab Tab space
shot 07f-settings-toggled
keys Return
check "setting saved" grep -q "^case_sensitive_sort = true" "$cfg"
check "config comment kept" grep -q "^# smoke config" "$cfg"
check "other keys kept" grep -q '^editor = "fake-editor"' "$cfg"

echo "Ctrl-D hotlist: add the current folder, leave, come back by its letter"
keys ctrl+d
shot 07g-hotlist-popup
keys Return            # empty hotlist: the first row is "Add current folder"
keys ctrl+a
typed "&Left"
keys Return
check "hotlist entry saved" grep -q '^name = "&Left"' "$cfg"
check "hotlist path saved" grep -q "^path = \"$left\"" "$cfg"
check "config comment kept after the hotlist save" grep -q "^# smoke config" "$cfg"
typed docs
keys Escape Return     # into docs
check "in docs" title_is "$left/docs"
keys ctrl+d
shot 07h-hotlist-entry
keys l
check "back in left by the hotlist letter" title_is "$left"
shot 07i-hotlist-back

echo "config saved elsewhere (another instance, an editor) is picked up"
cp "$cfg" "$work/config-before"
cp "$cfg" "$cfg.new"   # replaced by a rename, as the app saves it
printf '\n[[hotlist]]\nname = "&Zdocs"\npath = "%s"\n' "$left/docs" >>"$cfg.new"
printf '\n[[hotlist]]\nname = "Documents"\npath = "%s"\n' "$left/docs" >>"$cfg.new"
mv "$cfg.new" "$cfg"
sleep 1.5
keys ctrl+d z
check "the hotlist entry added elsewhere works" title_is "$left/docs"

echo "Ctrl-D quick search: letters no entry marks search the names"
keys ctrl+d l
check "back in left" title_is "$left"
keys ctrl+d
typed do
shot 07h0-hotlist-search
keys Return
check "do and Enter went to Documents" title_is "$left/docs"
cp "$work/config-before" "$cfg.new"
mv "$cfg.new" "$cfg"
sleep 1.5
keys ctrl+d l
check "back in left" title_is "$left"

echo "Ctrl-S user commands: run one on the cursor entry, look at Configure"
typed notes
keys Escape
keys ctrl+s
shot 07i1-user-commands
keys s
check "the user command got notes.txt" has "$work/user-command" "$left/notes.txt"
keys ctrl+s Up Return
shot 07i2-user-commands-configure
keys Tab Return        # Help
shot 07i3-user-commands-help
xdotool mousemove 640 500
sleep 0.3
xdotool click --repeat 20 --delay 30 5
sleep 0.5
shot 07i3b-user-commands-help-examples
keys alt+v             # Current values
shot 07i4-user-commands-values
keys Escape
keys Escape
keys Escape

echo "Alt-F1/Alt-F2 mounts dropdown: Root by its letter on both sides"
keys alt+F1
shot 07j-mounts-left
keys r
check "Root from the mounts dropdown" title_is "/"
keys ctrl+d l
check "left back in left" title_is "$left"
keys Tab ctrl+t Tab     # a throwaway tab on the right; the left is active
keys alt+F2
shot 07k-mounts-right
keys r
check "Root on the right, which became active" title_is "/"
keys ctrl+w
check "right back in right" title_is "$right"
keys Tab
check "left active again" title_is "$left"

echo "menu: Alt-H opens Help; Go to config file, Go to operation log"
keys alt+h
shot 07i0-help-menu
keys Down Down Down Return
check "went to the config folder" title_is "$work/config/yagni-commander"
shot 07i1-go-to-config
keys alt+h Down Down Down Down Return
check "went to the log folder" title_is "$logs"
shot 07i2-go-to-log

echo "command palette: Ctrl-Shift-P lists every command, typing filters, Enter runs it"
keys ctrl+shift+p
shot 07i3-palette
typed "config file"
shot 07i4-palette-filtered
keys Return
check "the palette went to the config folder" title_is "$work/config/yagni-commander"
echo "command palette: in a short window the list scrolls inside it"
eval "$(xdotool getwindowgeometry --shell "$window" | grep -E '^(WIDTH|HEIGHT)=')"
xdotool windowsize "$window" "$WIDTH" 400
sleep 0.5
keys ctrl+shift+p
for _ in 1 2 3 4 5 6; do keys Next; done
shot 07i5-palette-short
keys Escape
xdotool windowsize "$window" "$WIDTH" "$HEIGHT"
sleep 0.5
keys ctrl+d l
check "back in left after the go-to items" title_is "$left"
keys ctrl+d Up Return  # Configure...
shot 07j-hotlist-configure
keys Escape
keys ctrl+comma Tab Tab Tab Tab space Return
check "setting saved back" grep -q "^case_sensitive_sort = false" "$cfg"

echo "settings: the Owner column switch hides it (and it stays hidden after the restart)"
# Alt-O: the Owner switch, by its underlined letter.
keys ctrl+comma alt+o
shot 07g-owner-hidden
keys Return
check "show_owner saved" grep -q "^show_owner = false" "$cfg"
echo "settings: Escape (Cancel) puts the file back"
cp "$cfg" "$work/config-before"
keys ctrl+comma alt+g alt+m Escape
check "cancel restored the config" cmp -s "$cfg" "$work/config-before"

echo "settings: the Icons switch turns icons off and on"
keys ctrl+comma Tab Tab Tab Tab Tab Tab Tab Tab space Return
check "icons = false saved" grep -q "^icons = false" "$cfg"
shot 07h-icons-off
keys ctrl+comma Tab Tab Tab Tab Tab Tab Tab Tab space Return
check "icons = true saved" grep -q "^icons = true" "$cfg"

echo "settings: the Git switch hides the branch in the right panel's header"
keys ctrl+comma Tab Tab Tab Tab Tab Tab Tab Tab Tab space Return
check "git = false saved" grep -q "^git = false" "$cfg"
shot 07h1-git-off
keys ctrl+comma Tab Tab Tab Tab Tab Tab Tab Tab Tab space Return
check "git = true saved" grep -q "^git = true" "$cfg"

echo "settings: the Terminal field replaces \$TERMINAL, with {active_dir} for the folder"
keys ctrl+comma alt+r
typed "fake-terminal-arg {active_dir}"
shot 07h2-settings-terminal
keys Return
check "terminal saved" grep -q '^terminal = "fake-terminal-arg {active_dir}"' "$cfg"
rm -f "$work/terminal-ran-in"
keys ctrl+shift+t
check "the configured terminal got the folder and started in it" has "$work/terminal-ran-in" "$left $left"
keys ctrl+comma alt+r BackSpace Return
check "terminal emptied" bash -c "! grep -q '^terminal = ' '$cfg'"
rm -f "$work/terminal-ran-in"
keys ctrl+shift+t
check "back to \$TERMINAL" has "$work/terminal-ran-in" "$left"

echo "a big folder loads in the background"
typed many
keys Return
shot 08a-loading
check "big folder opened" xdotool search --name "^$left/many - yagni-commander\$"
keys BackSpace
check "back in the left folder" xdotool search --name "^$left - yagni-commander\$"

echo "the watcher lists a file created outside the app"
printf watched >"$left/watched.txt"
sleep 1.5
typed watched
keys F2
typed seen
keys Return
check "the new file was listed (renamed through the panel)" test -f "$left/seen.txt"
check "watched.txt is gone" test ! -e "$left/watched.txt"
shot 08b-watched

echo "the watcher leaves a folder deleted outside the app"
mkdir -p "$left/vanish/inner"
sleep 1.5
typed vanish
keys Return
check "in the folder" xdotool search --name "^$left/vanish - yagni-commander\$"
rm -rf "$left/vanish"
check "back in the parent" xdotool search --name "^$left - yagni-commander\$"
shot 08c-vanished

echo "tabs: Ctrl-T, Ctrl-Tab, Ctrl-Shift-Tab, Ctrl-W"
keys ctrl+t
typed docs
keys Return
check "second tab in docs" xdotool search --name "^$left/docs - yagni-commander\$"
keys ctrl+shift+Tab
check "first tab on the left folder" xdotool search --name "^$left - yagni-commander\$"
printf bg >"$left/docs/background.txt"
keys ctrl+Tab
check "back in docs" xdotool search --name "^$left/docs - yagni-commander\$"
typed background
keys F2
typed seen-in-tab
keys Return
check "a background tab caught up when shown" test -f "$left/docs/seen-in-tab.txt"
keys ctrl+t
shot 08d-tabs
keys ctrl+w
check "closed the third tab, docs in front" xdotool search --name "^$left/docs - yagni-commander\$"
keys ctrl+shift+Tab
check "first tab again" xdotool search --name "^$left - yagni-commander\$"

echo "F3 viewer"
typed big
keys F3
check "viewer window open" xdotool search --name "^$left/big.txt\$"
check "viewer window app id" app_id "$(xdotool search --name "^$left/big.txt\$" | head -1)"
# No window manager here to focus the new window.
xdotool windowfocus "$(xdotool search --name "^$left/big.txt\$" | head -1)"
sleep 0.5
shot 08-viewer
echo "F4 in the viewer opens the file in the editor"
keys F4
check "the editor got big.txt" last_line "$work/edited" "$left/big.txt"
check "the viewer stays open" xdotool search --name "^$left/big.txt\$"
keys ctrl+End
shot 09-viewer-end
# No wrap at the first start: Right scrolls sideways.
keys Right Right
shot 10-viewer-nowrap
echo "Selection and copy in the viewer (W: wrap, kept for the next viewers)"
keys w ctrl+Home
viewer=$(xdotool search --name "^$left/big.txt\$" | head -1)
# Drag from the start of row 0 to far right on row 1 (rows are 18 px, 8 px padding).
xdotool mousemove --window "$viewer" 10 17 mousedown 1
sleep 0.2
xdotool mousemove --window "$viewer" 400 35
sleep 0.2
xdotool mouseup 1
sleep 0.3
shot 10s-viewer-selection
keys ctrl+c
check "viewer selection copied" clipboard "$(printf 'line 1\nline 2')"
echo "Ctrl-F and F3 in the viewer"
keys ctrl+Home ctrl+f
typed "line 150000"
shot 10a0-viewer-find-dialog
keys Return
sleep 1
shot 10a-viewer-found
keys F3
sleep 1
shot 10b-viewer-not-found
keys Escape
check "Escape closed only the not-found box" xdotool search --name "^$left/big.txt\$"
echo "H: hex mode, the match marked in both columns"
keys h
shot 10c-viewer-hex
echo "?: the key overlay (W dimmed in hex), Escape closes only it"
keys question
sleep 0.3
shot 10c1-viewer-keys
keys Escape
check "Escape closed only the key overlay" xdotool search --name "^$left/big.txt\$"
keys t
keys Escape
check "viewer closed" bash -c '! xdotool search --name "/big.txt\$"'
xdotool windowfocus "$window"
sleep 0.5

echo "A: a binary file opens in ASCII only, A shows its UTF-8"
printf 'sm\303\270r\000 \346\227\245\n' >"$left/binary.dat"
keys ctrl+r
typed binary
keys F3
check "viewer window open" xdotool search --name "^$left/binary.dat\$"
xdotool windowfocus "$(xdotool search --name "^$left/binary.dat\$" | head -1)"
sleep 0.5
shot 10c2-viewer-ascii
keys a
shot 10c3-viewer-ascii-off
keys Escape
check "viewer closed" bash -c '! xdotool search --name "/binary.dat\$"'
rm "$left/binary.dat"
xdotool windowfocus "$window"
sleep 0.5
keys ctrl+r

echo "a .md file opens in Markdown mode; search and copy there"
typed guide
keys F3
xdotool windowfocus "$(xdotool search --name "^$left/guide.md\$" | head -1)"
sleep 1.5
shot 10d-viewer-markdown
keys question
sleep 0.3
shot 10d1-viewer-markdown-keys
keys question
keys ctrl+f
typed "second"
keys Return
sleep 0.5
shot 10e-viewer-markdown-found
keys ctrl+a ctrl+c
check "markdown copy is the shown text" bash -c "xclip -o -selection clipboard | grep -qx 'Second heading'"
check "markdown copy has no marks" bash -c "! xclip -o -selection clipboard | grep -q '[#*|]'"
check "a remote image is its alt text" bash -c "xclip -o -selection clipboard | grep -q 'Badge: remote badge'"
echo "a file changed behind the viewer lights the reload button; Ctrl-R reads it"
printf '\nAdded behind the viewer\n' >>"$left/guide.md"
sleep 1.5
shot 10e1-viewer-file-changed
keys ctrl+r
sleep 1
shot 10e2-viewer-reloaded
keys ctrl+a ctrl+c
check "the reload shows the new text" bash -c "xclip -o -selection clipboard | grep -q 'Added behind the viewer'"
keys t
shot 10f-viewer-markdown-off
keys Escape
check "markdown viewer closed" bash -c '! xdotool search --name "/guide.md\$"'
xdotool windowfocus "$window"
sleep 0.5

echo "an image opens in image mode; T shows its bytes, I the image again"
python3 -c 'import base64,struct,sys,zlib
w,h=640,360
raw=b"".join(b"\0"+bytes(v for x in range(w) for v in (x*255//w,y*255//h,120)) for y in range(h))
def chunk(t,d): return struct.pack(">I",len(d))+t+d+struct.pack(">I",zlib.crc32(t+d))
open(sys.argv[1],"wb").write(b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",w,h,8,2,0,0,0))+chunk(b"IDAT",zlib.compress(raw))+chunk(b"IEND",b""))' "$left/photo.png"
convert -size 360x640 gradient:orange-navy "$left/photo2.png"
echo "not a picture" >"$left/photo3.png"
keys ctrl+r
typed photo
keys Escape F3
xdotool windowfocus "$(xdotool search --name "^$left/photo.png\$" | head -1)"
sleep 1.5
shot 10g-viewer-image
keys t
sleep 0.3
shot 10g1-viewer-image-as-text
keys i
sleep 1
shot 10g2-viewer-image-again
keys question
sleep 0.3
shot 10g3-viewer-image-keys
keys question ctrl+equal ctrl+equal ctrl+equal Down Down Down Down Down Down
sleep 0.5
shot 10g4-viewer-image-zoomed
echo "PageDown, PageUp, Home and End flip through the folder's pictures"
keys Next
check "PageDown shows the next picture" xdotool search --name "^$left/photo2.png\$"
sleep 1
shot 10g4a-viewer-image-next
keys End
check "End shows the last picture" xdotool search --name "^$left/photo3.png\$"
sleep 1
shot 10g4b-viewer-image-damaged
keys Return Prior Prior
check "PageUp goes back, past a damaged one" xdotool search --name "^$left/photo.png\$"
sleep 1
shot 10g4c-viewer-image-back
keys Escape
check "image viewer closed" bash -c '! xdotool search --name "/photo.png\$"'
xdotool windowfocus "$window"
sleep 0.5
rm "$left"/photo*.png
keys ctrl+r
sleep 0.5

echo "an SVG opens in image mode, drawn again sharp when zoomed"
cat >"$left/drawing.svg" <<'SVG'
<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="320" height="180" viewBox="0 0 32 18">
  <rect width="32" height="18" rx="2" fill="#2b4c7e"/>
  <circle cx="9" cy="9" r="6" fill="#f2c14e"/>
  <path d="M17 14 L22 4 L27 14 Z" fill="#e94f37"/>
  <text x="16" y="17" font-size="2.2" font-family="sans-serif" fill="#ffffff" text-anchor="middle">yagni SVG</text>
</svg>
SVG
keys ctrl+r
typed drawing
keys Escape F3
xdotool windowfocus "$(xdotool search --name "^$left/drawing.svg\$" | head -1)"
sleep 1.5
shot 10g5-viewer-svg
keys ctrl+equal ctrl+equal ctrl+equal ctrl+equal ctrl+equal
sleep 1
shot 10g6-viewer-svg-zoomed
keys ctrl+0 Escape
check "SVG viewer closed" bash -c '! xdotool search --name "/drawing.svg\$"'
xdotool windowfocus "$window"
sleep 0.5
rm "$left/drawing.svg"
keys ctrl+r
sleep 0.5

echo "an animated GIF, WebP and PNG play, also without focus"
# Both of its colors show in the middle of the window within a few seconds.
plays() {
    local seen=""
    for _ in $(seq 40); do
        seen+=" $(import -window "$viewer" -gravity center -crop 1x1+0+0 +repage txt:- | grep -oE 'red|blue')"
        if [[ $seen == *red* && $seen == *blue* ]]; then
            return 0
        fi
        sleep 0.1
    done
    return 1
}
for kind in gif webp png; do
    moving=$left/moving.$kind
    if [[ $kind == png ]]; then
        python3 -c 'import struct,sys,zlib
w,h=320,180
def chunk(t,d): return struct.pack(">I",len(d))+t+d+struct.pack(">I",zlib.crc32(t+d))
def frame(n): return chunk(b"fcTL",struct.pack(">IIIIIHHBB",n,w,h,0,0,40,100,0,0))
def rows(c): return zlib.compress((b"\0"+c*w)*h)
open(sys.argv[1],"wb").write(b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",w,h,8,2,0,0,0))+chunk(b"acTL",struct.pack(">II",2,0))+frame(0)+chunk(b"IDAT",rows(b"\xff\0\0"))+frame(1)+chunk(b"fdAT",struct.pack(">I",2)+rows(b"\0\0\xff"))+chunk(b"IEND",b""))' "$moving"
    else
        convert -delay 40 -size 320x180 xc:red xc:blue -loop 0 -define webp:lossless=true "$moving"
    fi
    keys ctrl+r
    typed moving
    keys Escape F3
    viewer=$(xdotool search --name "^$moving\$" | head -1)
    xdotool windowfocus "$viewer"
    sleep 1.5
    shot "10g7-viewer-moving-$kind"
    check "the $kind plays" plays
    if [[ $kind == gif ]]; then
        xdotool windowfocus "$window"
        sleep 0.5
        check "the $kind plays without focus" plays
        xdotool windowfocus "$viewer"
        sleep 0.5
    fi
    keys Escape
    check "$kind viewer closed" bash -c '! xdotool search --name "/moving.[a-z]*\$"'
    xdotool windowfocus "$window"
    sleep 0.5
    rm "$moving"
    keys ctrl+r
    sleep 0.5
done

echo "a .rs file opens in source mode; T shows it plain, S colored again"
printf '// A sample.\nfn main() {\n    let answer: u32 = 42;\n    println!("{answer} is \\"it\\"");\n}\n' >"$left/sample.rs"
keys ctrl+r
typed sample
keys Escape F3
xdotool windowfocus "$(xdotool search --name "^$left/sample.rs\$" | head -1)"
sleep 1.5
shot 10h-viewer-source
keys ctrl+a ctrl+c
check "source mode copies the file's text" bash -c "xclip -o -selection clipboard | grep -qx '    let answer: u32 = 42;'"
keys t
sleep 0.3
shot 10h1-viewer-source-as-text
keys s
sleep 1
shot 10h2-viewer-source-again
keys Home
keys l m a r
sleep 0.3
shot 10h3-viewer-language-popup
keys Return
sleep 1
shot 10h4-viewer-language-picked
keys Escape
check "source viewer closed" bash -c '! xdotool search --name "/sample.rs\$"'
xdotool windowfocus "$window"
sleep 0.5
rm "$left/sample.rs"
keys ctrl+r
sleep 0.5

echo "a .csproj file opens in source mode as XML"
cat >"$left/App.csproj" <<'XML'
<?xml version="1.0" encoding="utf-8"?>
<!-- A sample project. -->
<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <TargetFramework>net9.0</TargetFramework>
    <Nullable>enable</Nullable>
  </PropertyGroup>
  <ItemGroup>
    <PackageReference Include="Serilog" Version="4.0.0" />
  </ItemGroup>
</Project>
XML
keys ctrl+r
typed App.cs
keys Escape F3
xdotool windowfocus "$(xdotool search --name "^$left/App.csproj\$" | head -1)"
sleep 1.5
shot 10h5-viewer-source-xml
keys Escape
check "XML viewer closed" bash -c '! xdotool search --name "/App.csproj\$"'
xdotool windowfocus "$window"
sleep 0.5
rm "$left/App.csproj"
keys ctrl+r
sleep 0.5

echo "Enter opens a zip; F3 views an entry; F5 copies entries out"
mkdir -p "$work/browse/docs"
printf one >"$work/browse/docs/readme.txt"
printf two >"$work/browse/docs/guide.txt"
(cd "$work/browse" && python3 -m zipfile -c "$left/browse.zip" docs)
keys ctrl+r
typed browse.z
keys Escape Return
check "inside the zip" title_is "$left/browse.zip"
typed docs
keys Escape Return
check "inside docs in the zip" title_is "$left/browse.zip/docs"
shot 08f-archive-inside
typed readme
keys Escape F3
check "viewer on the zip entry" xdotool search --name "^$left/browse.zip/docs/readme.txt\$"
xdotool windowfocus "$(xdotool search --name "^$left/browse.zip/docs/readme.txt\$" | head -1)"
sleep 0.5
shot 08g-archive-viewer
keys Escape
check "entry viewer closed" bash -c '! xdotool search --name "/browse.zip/docs/readme.txt\$"'
check "one temp folder for the run" bash -c '[[ $(compgen -G "$1/yagni-commander-*" | wc -l) == 1 ]]' _ "$work/tmp"
check "its private copy deleted" bash -c '[[ -z $(find "$1"/yagni-commander-* -mindepth 1) ]]' _ "$work/tmp"
xdotool windowfocus "$window"
sleep 0.5
echo "Enter on an entry: a read-only copy for xdg-open"
typed readme
keys Escape Return
sleep 0.5
check "xdg-open got a read-only copy of readme.txt" bash -c 'f=$(tail -1 "$1"); [[ $f == "$2"/yagni-commander-*/view-*/readme.txt && $(cat "$f") == one && ! -w $f ]]' _ "$work/opened" "$work/tmp"
keys ctrl+a F5
sleep 0.5
keys Return
check "F5 copied readme.txt out" has "$right/readme.txt" one
check "F5 copied guide.txt out" has "$right/guide.txt" two
check "the zip is untouched" python3 -c 'import sys, zipfile; sys.exit(0 if len(zipfile.ZipFile(sys.argv[1]).namelist()) == 3 else 1)' "$left/browse.zip"
keys BackSpace BackSpace
check "out of the zip" title_is "$left"
tar -C "$work/browse" -czf "$left/browse2.tar.gz" docs
keys ctrl+r
typed browse2
keys Escape Return
check "inside the tar.gz" title_is "$left/browse2.tar.gz"
keys BackSpace
check "out of the tar.gz" title_is "$left"

echo "F3 viewer on a giant single line"
typed oneline
keys F3
check "viewer window open" xdotool search --name "^$left/oneline.txt\$"
# No window manager here to focus the new window.
xdotool windowfocus "$(xdotool search --name "^$left/oneline.txt\$" | head -1)"
sleep 0.5
keys ctrl+End
shot 11-viewer-oneline-end
echo "M on a 300 KB paragraph: a box, the text view stays"
keys m
sleep 0.5
shot 11a-viewer-markdown-refused
keys Return
check "the box closed, the viewer stays" xdotool search --name "^$left/oneline.txt\$"
keys q
check "viewer closed" bash -c '! xdotool search --name "/oneline.txt\$"'
xdotool windowfocus "$window"
sleep 0.5

echo "themes: Classic through the dropdown, then Gruvbox Dark (kept through the restart)"
keys ctrl+comma Tab Return
sleep 0.5
shot 07t1-theme-dropdown
keys Down Down Down Down Down Down Return  # Classic, the last
sleep 0.5
shot 07t2-settings-classic
keys Tab Return  # to Editor, then OK
check "theme saved: classic" grep -q '^theme = "classic"' "$cfg"
shot 07t3-main-classic
keys F7
shot 07t4-prompt-classic
keys Escape
keys alt+F7
shot 07t5-find-classic
keys Escape
keys ctrl+comma Tab Return Up Up Up Up Up Return Tab Return  # Classic -> Gruvbox Dark
sleep 0.5
check "theme saved" grep -q '^theme = "gruvbox-dark"' "$cfg"
shot 07t6-main-gruvbox

echo "a narrow window drops Permissions (Owner is off), Name keeps its room"
eval "$(xdotool getwindowgeometry --shell "$window" | grep -E '^(WIDTH|HEIGHT)=')"
xdotool windowsize "$window" 760 500
sleep 0.5
shot 07n-narrow-columns
echo "a narrower one drops the footer's free space beside the quick search"
xdotool windowsize "$window" 620 500
sleep 0.5
shot 07n1-narrow-space
typed no
shot 07n2-narrow-space-search
keys Escape
xdotool windowsize "$window" "$WIDTH" "$HEIGHT"
sleep 0.5

echo "zoom: 150% in the main window, a prompt, the Show menu and the viewer"
keys ctrl+equal ctrl+equal ctrl+equal ctrl+equal ctrl+equal ctrl+equal ctrl+equal ctrl+equal
sleep 0.5
shot 12a-zoom-main
keys F7
shot 12b-zoom-prompt
keys Escape
keys F10 Right Right Right
shot 12c-zoom-menu
keys Escape
typed big
keys F3
check "zoomed viewer window open" xdotool search --name "^$left/big.txt\$"
xdotool windowfocus "$(xdotool search --name "^$left/big.txt\$" | head -1)"
sleep 0.5
keys ctrl+equal ctrl+equal ctrl+equal ctrl+equal ctrl+equal ctrl+equal ctrl+equal ctrl+equal
sleep 0.5
shot 12d-zoom-viewer
keys Escape
check "zoomed viewer closed" bash -c '! xdotool search --name "/big.txt\$"'
xdotool windowfocus "$window"
sleep 0.5

echo "remote folder: Ctrl-F (a tab of its own), F7, F5 down, F4 with an upload, F8, Ctrl-Shift-T"
keys ctrl+f
shot 13a-connect
typed smokehost
keys Return
check "connected to the login folder" title_is "sftp://smokehost$remote"
shot 13b-remote
keys ctrl+f
typed smokehost
keys Return
check "a second Ctrl-F to the host connected" title_is "sftp://smokehost$remote"
shot 13b0-second-tab    # two sftp: tabs
keys ctrl+d l
check "Ctrl-D took the remote tab to a local folder" title_is "$left"
keys ctrl+w ctrl+shift+Tab
check "the first remote tab was left alone" title_is "sftp://smokehost$remote"
keys F7
typed made-remotely
keys Return
check "F7 made a folder on the host" test -d "$remote/made-remotely"
typed fetch
keys Escape F5 Return
check "F5 fetched a remote file" bash -c "find '$work' -name fetch.txt -not -path '$remote/*' | grep -q ."
typed edit-me
keys Escape F4
check "F4 opened the editor on a local copy" bash -c "tail -1 '$work/edited' | grep -q '/edit-me.txt\$'"
keys ctrl+s h
check "Ctrl-S gave a command the host and the path there" has "$work/user-command" "ssh-remote+smokehost:$remote/edit-me.txt"
keys ctrl+s s
shot 13b1-command-needs-host
keys Escape
check "a command for local files did not run on the host" has "$work/user-command" "ssh-remote+smokehost:$remote/edit-me.txt"
copy=$(tail -1 "$work/edited")
printf changed >"$copy"
touch -d '+2 seconds' "$copy"
check "the save went up to the host" has "$remote/edit-me.txt" changed
typed made
keys Escape F8
shot 13c-remote-delete
keys Return
check "F8 deleted on the host" test ! -e "$remote/made-remotely"
rm -f "$work/terminal-ran-in"
keys ctrl+shift+t
shot 13d-remote-terminal
keys Return
check "Ctrl-Shift-T copied the ssh command" clipboard "ssh -t smokehost 'cd $remote; exec \"\$SHELL\" -l'"
check "and started the terminal in home" has "$work/terminal-ran-in" "$HOME"

echo "shared clipboard: Ctrl-K Ctrl-C pushes the text, Ctrl-K Ctrl-V lists and copies it back, Cut takes it"
clip=$remote/.local/share/yagni-commander/clipboard
printf 'shared smoke text' | xclip -selection clipboard
keys ctrl+k ctrl+c
check "Ctrl-K Ctrl-C pushed an item to the host" bash -c "compgen -G '$clip/*.txt'"
check "the item holds the text" bash -c "cat '$clip'/*.txt | grep -qx 'shared smoke text'"
check "the folder is private" bash -c "[[ \$(stat -c %a '$clip') == 700 ]]"
printf 'something else' | xclip -selection clipboard
keys ctrl+k ctrl+v
shot 13e-shared-clipboard
keys F3
check "F3 viewed the item from the host" xdotool search --name "^sftp://smokehost$clip/"
xdotool windowfocus "$(xdotool search --name "^sftp://smokehost$clip/" | head -1)"
sleep 0.5
shot 13f-shared-viewer
keys Escape
check "the item's viewer closed" bash -c "! xdotool search --name '^sftp://smokehost$clip/'"
xdotool windowfocus "$window"
sleep 0.5
keys Return
check "Ctrl-K Ctrl-V copied it back" clipboard "shared smoke text"
printf 'something else' | xclip -selection clipboard
keys ctrl+k ctrl+v
sleep 0.5
keys alt+t
check "Cut copied it" clipboard "shared smoke text"
check "and deleted it on the host" bash -c "! compgen -G '$clip/*.txt'"
shot 13g-shared-cut
# Closing it brings its right neighbor (docs) to the front; back one.
keys ctrl+w ctrl+shift+Tab
check "the local tab it was opened from, in front again" title_is "$left"

echo "quit (with the right panel active)"
keys Tab
keys alt+F4
check "state file written" test -f "$work/state/yagni-commander/state.toml"
check "hidden files hidden again in the state" grep -q "show_hidden = false" \
    "$work/state/yagni-commander/state.toml"
check "viewer geometry in the state" grep -q "^\[viewer\]" "$work/state/yagni-commander/state.toml"
check "tabs in the state" grep -qF "left_tabs = [\"$left\", \"$left/docs\"]" "$work/state/yagni-commander/state.toml"
check "right tab in the state" grep -qF "right_tabs = [\"$right\"]" "$work/state/yagni-commander/state.toml"
check "temp folder removed on quit" bash -c '! compgen -G "$1/yagni-commander-*"' _ "$work/tmp"
check "nothing temporary next to the state" test ! -e "$work/state/yagni-commander/viewer-tmp"
check "zoom saved" grep -q '^ui_zoom = 24' "$work/state/yagni-commander/state.toml"
check "viewer zoom saved" grep -q '^viewer_zoom = 24' "$work/state/yagni-commander/state.toml"

echo "restart without arguments: same folders, right panel active"
"$app" >"$work/app2.log" 2>&1 &
pids+=($!)
check "reopened on the right folder" xdotool search --name "^$right - yagni-commander\$"
shot 12-restart
check "theme kept" grep -q '^theme = "gruvbox-dark"' "$cfg"
xdotool windowfocus "$(xdotool search --name "^$right - yagni-commander\$" | head -1)"
sleep 0.5
keys Tab ctrl+Tab
check "the restored second tab reads docs" xdotool search --name "^$left/docs - yagni-commander\$"
shot 12b-restart-tabs
keys alt+F4
check "restarted app quit" bash -c '! xdotool search --name "yagni-commander"'

echo "operation log"
check "old log deleted at startup" test ! -e "$logs/operations-2020-01-01.log"
today_log=$logs/operations-$(date +%F).log
for line in "mkdir created directory $left/made" "new file created $left/new.txt" \
    "rename renamed $left/new.txt -> $left/renamed.txt" \
    "copy replacing $right/notes.txt" "move moved $left/made -> $right/made" \
    "trash trashed $left/renamed.txt" "delete deleted $left/doomed.txt" \
    "move created directory $right/new/sub" \
    "command smoke-command $left/notes.txt (in $left)" \
    "config changed elsewhere: hotlist"; do
    check "logged: $line" grep -qF "$line" "$today_log"
done

echo "screenshots: $shots"
if ((failures > 0)); then
    echo "smoke: $failures check(s) failed; app log: $work/app.log" >&2
    exit 1
fi
cleanup
rm -rf "$work"
echo "smoke: all checks passed"
