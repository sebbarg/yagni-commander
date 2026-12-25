# yagni-commander

<p align="center">
  <img src="docs/yc-omarchy.png" alt="yagni-commander on Omarchy"><br>
  <em>yagni-commander on Omarchy</em>
</p>

An opinionated, keyboard-first, dual-pane file manager for macOS and Linux. The everyday parts of Total Commander, and nothing you won't need. Written in Rust with [gpui](https://github.com/zed-industries/zed/tree/main/crates/gpui), Zed's UI framework.

Website: [commander.yagni.dk](https://commander.yagni.dk)

Strongly inspired by these classics:

- [DOS Navigator](https://en.wikipedia.org/wiki/DOS_Navigator)
- [Total Commander](https://en.wikipedia.org/wiki/Total_Commander)
- [Double Commander](https://en.wikipedia.org/wiki/Double_Commander)

and of course the original, [Norton Commander](https://en.wikipedia.org/wiki/Norton_Commander).

Aimed at macOS, KDE Plasma and Hyprland (Omarchy). Tested on macOS, KDE (X11 and Wayland) and Omarchy (Hyprland).

Bug reports are welcome; feature requests might get a YAGNI.

## Installing

On macOS (Apple Silicon and Intel) and Linux (x86_64):

```sh
curl -fsSL https://github.com/sebbarg/yagni-commander/releases/latest/download/install.sh | sh
```

It downloads the latest release, checks it against the release's `SHA256SUMS`, and installs it for you alone, no root needed: on macOS `yagni-commander.app` in `~/Applications`, on Linux the binary, a launcher entry and the icons in `~/.local`, so it shows in your app menu. Run it again to update. It needs `curl` (Ubuntu 22.04 lacks it: `sudo apt install curl`). To remove it: `... | sh -s -- --uninstall`. The script is short; download it and read it first if you prefer.

### By hand

Download the file for your system from [Releases](https://github.com/sebbarg/yagni-commander/releases), or build it yourself (below).

**macOS** (`yagni-commander-<version>-macos.zip`): unzip it and move `yagni-commander.app` to Applications. The app is not notarized by Apple (that needs a paid developer account), so macOS refuses to open a copy downloaded with a browser. Remove the download mark once:

```sh
xattr -dr com.apple.quarantine /Applications/yagni-commander.app
```

or try to open it, then choose Open Anyway in System Settings > Privacy & Security. The install script and a build from source don't need this step.

**Linux** (`yagni-commander-<version>-linux-x86_64.tar.gz`, built on Ubuntu 22.04, so it needs glibc 2.35 or newer):

```sh
tar -xzf yagni-commander-*-linux-x86_64.tar.gz
cd yagni-commander-*-linux-x86_64
./install.sh
```

`./install.sh uninstall` removes it.

**Without a GPU** (a virtual machine, or no working graphics driver), it renders through Mesa's software Vulkan driver (llvmpipe). Ubuntu 22.04's Mesa (23.2) draws an empty window there: the frame shows, the inside stays see-through. Newer Mesa works (Ubuntu 24.04's does); on 22.04 install it from the kisak PPA:

```sh
sudo add-apt-repository ppa:kisak/kisak-mesa
sudo apt update && sudo apt upgrade
```

The newest Mesa has the opposite problem for now: built with LLVM 22 (Fedora 44, current Arch), llvmpipe crashes compiling a shader ("LLVM ERROR: Cannot select ... X86ISD::MGATHER"), an upstream Mesa/LLVM bug that also hits other apps. With a GPU, none of this applies.

## Features

- Two panels, Tab switches between them. Columns Name, Size, Modified, Owner, Permissions; click a header to sort.
- File icons by name and extension (like `eza --icons`), from a bundled Nerd Font.
- Total Commander keys: F3 view, F4 edit (in your editor), F5 copy, Shift-F5 copy beside itself, F6 move, F7 new folder, F8 trash, Shift-F8 delete (on macOS also Finder's Cmd-Backspace and Alt-Cmd-Backspace), F2 rename, Shift-F4 new file, Alt-Z, Ctrl-U, Ctrl-R. Num+ and Num- select and deselect by a mask (`*.rs`, `*/` for folders), Num* inverts (all also in the Mark menu). Alt-Left and Alt-Right go back and forward through each tab's folders, Alt-Down lists them. Alt-Shift-Enter counts every folder's size into the Size column. On macOS Cmd works wherever Ctrl does (but Ctrl-Tab). The full keymap is in [SPEC.md](SPEC.md#keyboard). Keys can't be remapped in the app, so a key your desktop takes for itself never arrives: free it in the desktop's shortcut settings. Some KDE Plasma versions bind Alt-F7 (find files) to Move Window, and Plasma takes Alt-F1 and Alt-F2 (the mounts dropdowns) by default; the menu items and the dropdown button work either way.
- Menus from the keyboard: on Linux F10, Alt alone or Alt and a menu's underlined letter open them. On macOS the menus are in the system menu bar, which the app can't open itself: turn on System Settings > Keyboard > Keyboard Shortcuts… > Keyboard > "Move focus to the menu bar" (Ctrl-F2, with Fn on most Mac keyboards), then use the arrow keys, Enter and Escape.
- A command palette (Ctrl-Shift-P, Cmd-Shift-P on macOS), as in VS Code: type a few letters of any command, see its key, press Enter to run it.
- Copy, move and delete run in the background with progress, Cancel and a prompt per conflict.
- Drag and drop with Finder (macOS only): drag rows out, drop files on a panel or a folder; both always copy.
- Type to jump: a quick search box finds names starting with what you type.
- A mounts dropdown per panel (Alt-F1, Alt-F2, or the folder button before the path): Root, USB drives and network mounts (and Home, if it is a filesystem of its own), without the system's own mounts.
- Open with (Shift-Enter): pick the application for a file from the ones your desktop (or macOS) registers for its type.
- Remote folders over SFTP (Ctrl-F): browse, copy and move between machines through your own `ssh` (see [Remote folders](#remote-folders-sftp)).
- A shared clipboard between your machines, kept on an ssh host (see [Shared clipboard](#shared-clipboard)).
- A viewer (F3) that opens multi-GB files instantly, with text (T; A shows ASCII only, the start for binary files), source code with syntax colors (S; 29 languages, files up to 4 MiB; L picks the language), hex (H), formatted Markdown (M) and image (I; PNG, JPEG, GIF, WebP and SVG, animations too; PageUp and PageDown flip through the folder's pictures) modes.
- Help > Check for updates (on macOS in the app menu) asks GitHub when you choose it and offers to install a newer release and restart. With the Settings switch "Check for updates" on (the default), it also asks at startup and every hour, and a button in the status bar makes the same offer.
- Panels follow changes made by other programs.
- The Git branch in the path header (`main ↑2 ↓1 •`: commits ahead and behind, a dot when something changed), filled in after the listing so it never slows a folder down.
- The free space on each panel's disk, at the right of its footer.
- Hidden files on Ctrl-., folders and window position remembered between runs.
- Seven themes (Tokyo Night, Gruvbox Dark, Everforest Dark, Dracula, Breeze Dark, Catppuccin Latte, Classic), switched live in the settings dialog (Ctrl-,), and a plain TOML config file; an optional log of every file operation.

## User commands

Ctrl-S lists programs you chose to open the entry under the cursor with, handy for file types nothing is registered for. Add them with Configure in that list, or in `config.toml`:

```toml
[[commands]]
name = "&SQLite"
command = "sqlitebrowser {active_path}"
```

Nothing is added to a command by itself, so use a parameter to pass the file. The parameters are `{active_path}`, `{active_name}`, `{active_stem}`, `{active_ext}` and `{active_dir}`, and the same with `inactive_` for the other panel, or `left_` and `right_` for that side whichever is active, as in `meld {left_path} {right_path}` (the Help button in Configure lists them). `{active_host}` is for remote folders, see below. The command runs without a shell. On a Mac, use for example `open -a "DB Browser for SQLite" {active_path}`.

### On a remote folder

On a remote folder (SFTP) the parameters are the paths on the host, and `{active_host}` (or `inactive_`, `left_`, `right_`) is the host as you would type it after `ssh`. A command runs there only if it uses the host, so one written for local files can't open a local file that happens to have the same path. It starts in your local home folder. To open the entry under the cursor in VS Code with its Remote - SSH extension:

```toml
[[commands]]
name = "&VS Code on host"
command = "code --remote ssh-remote+{active_host} {active_path}"
```

VS Code guesses from the path: with an extension it is a file, without one a folder. For a folder like `conf.d` end the command with `{active_path}/`, for a file like `Makefile` with `--goto {active_path}`.

### Programs that need a terminal

A program that runs in a terminal, such as lazygit, needs a terminal to run in: start one with the program, in the active panel's folder (`{active_dir}`). With WezTerm:

```toml
[[commands]]
name = "&Lazygit"
command = "wezterm start --cwd {active_dir} lazygit"
```

With kitty:

```toml
[[commands]]
name = "&Lazygit"
command = "kitty --directory {active_dir} lazygit"
```

### Seeing a script's output

Enter on an executable script (one that starts with `#!`) runs it without a terminal, so what it prints isn't shown. To see the output, add a command that runs the entry in a terminal that stays open. With Konsole:

```toml
[[commands]]
name = "&Run in terminal"
command = "konsole --hold --workdir {active_dir} -e {active_path}"
```

With Alacritty:

```toml
[[commands]]
name = "&Run in terminal"
command = "alacritty --hold --working-directory {active_dir} -e {active_path}"
```

With kitty:

```toml
[[commands]]
name = "&Run in terminal"
command = "kitty --hold --directory {active_dir} {active_path}"
```

With WezTerm (it has no `--hold`, and a running copy would ignore `--config`, hence the new process):

```toml
[[commands]]
name = "&Run in terminal"
command = 'wezterm --config exit_behavior=\"Hold\" start --always-new-process --cwd {active_dir} {active_path}'
```

### Commands that need a shell

Commands run without a shell, so `&&`, pipes and `>` don't work by themselves: start a shell with `sh -c`. Pass the path as an argument rather than writing it into the script, so a file name can't run code. This one writes a listing of the folder under the cursor to `list.txt` in the other panel:

```toml
[[commands]]
name = "&List files"
command = '''sh -c 'ls -l "$1" > "$2/list.txt"' sh {active_path} {inactive_dir}'''
```

### Windows that open behind yagni-commander

A program the editor (F4), a user command or the terminal setting (Ctrl-Shift-T) starts may open its window behind yagni-commander. yagni-commander can't bring another program's window to the front: on macOS only apps launched through Launch Services (Finder, the Dock, `open`) are brought forward, and on Linux the window manager decides. It happens most with a program that is already running, because the command hands the file to the running copy, which stays in the background. Workarounds:

- **VS Code:** `editor = "code -n"` opens a new window, which comes to the front.
- **macOS, any app:** start it with `open -a`, which brings it forward, for example `open -a "DB Browser for SQLite" {active_path}`. An app started this way gets a minimal `PATH`, so give programs it runs by their full path.
- **macOS, a terminal:** start it through `open -n`, which brings the new instance forward, and pass the folder with `--args`, since `open` doesn't pass on the working folder: `terminal = "open -na WezTerm --args start --cwd {active_dir}"`.
- **macOS, a running app:** run the command, then `open -a` to bring the app forward: `sh -c 'wezterm start --cwd "$1" lazygit; open -a WezTerm' sh {active_dir}`.

## Remote folders (SFTP)

Ctrl-F (or Commands > SFTP connect...) lists the hosts in your `~/.ssh/config`; pick one, or type `user@host`, and its home folder opens in a new tab, labeled `sftp:`. From there it works like a local folder: copy and move in either direction or between two hosts (F5, F6), delete (F8, permanently: there is no trash on a host), rename (F2), new folder (F7), view (F3). Hotlist entries can point at `sftp://host/path` too.

- The connection is your own `ssh`, so everything in `~/.ssh/config` (aliases, users, ports, keys, jump hosts), your ssh agent and `known_hosts` work as they do in a terminal. Password, passphrase and new-host-key questions come up in the app, once per host.
- The host needs an SFTP server. Most Linux servers and macOS (with Remote Login on) have one; routers and other small devices often don't, and the app says so.
- Remote tabs are not remembered: a restart never connects anywhere. Quitting closes the connections.
- Not on remote folders yet: Find files (Alt-F7), Properties, Open with, Compare, packing and extracting.

**Editing (F4) works on a local copy.** The file is copied to a private folder on your machine and opened in your editor; every save is copied back to the host, after a check that nobody changed the file there in the meantime (if somebody did, you are asked first). That is fine for a config file or a quick fix. It is not a remote development setup: only the one file is edited, the copy lives on your machine, and the editor knows nothing about the host. For serious work on a remote machine, use an editor built for it, such as VS Code with its Remote - SSH extension (a user command can open it on the entry under the cursor, see [On a remote folder](#on-a-remote-folder); or Zed's remote development), which runs on the host and edits there directly.

## Shared clipboard

Copy text on one machine and paste it on another, through a server you already reach with ssh. There is nothing to install on the server and no account to make: the items are plain files in your home folder there, and ssh does the logging in.

**Setting it up.** In Settings (Ctrl-,), type the server under Shared clipboard, as you would after `ssh` (an alias from `~/.ssh/config`, or `user@host`). Or set it in `config.toml`:

```toml
shared_clipboard = "myserver"
```

Do this on every machine that should share, with each logging in to the server as the same user.

**Using it.**

1. Copy some text in any application.
2. Switch to yagni-commander and press Ctrl-K Ctrl-C (or Commands > Push to shared clipboard). The status line says "Pushing clipboard to myserver...", then "Pushed clipboard to myserver".
3. On the other machine, press Ctrl-K Ctrl-V (or Commands > Shared clipboard...). A dialog lists the items, newest first, each with its first line, the machine it came from and its age.
4. Pick one with the arrow keys and press Enter (or Copy, or double-click it). It is on your clipboard, ready to paste anywhere.

In the list, F3 (or View) opens the highlighted item in the viewer, Del (or Delete) removes it from the server; Escape (or Close) closes the dialog. The first use of a session may ask for your ssh password or key passphrase, as remote folders do.

**Limitations.**

- **Text only.** Images, files and formatting are not shared. With an image on the clipboard, Ctrl-K Ctrl-C says "The clipboard holds no text." Some applications put a text version beside an image (often the file's path); that text is what gets pushed then. Text copied from a web page or a document arrives as plain text.
- **Up to 1 MiB per item.** Larger text is refused.
- **The newest 50 items are kept.** Each push or listing deletes the older ones.
- **Not automatic.** Nothing syncs on its own: you push on one machine and pick on the other. The keys work only in yagni-commander (in any of its windows for pushing, the main window for the list), so it must be running on both machines.
- **Plain text on the server.** Items stay there until they are pushed out or deleted, readable by your user and the server's administrators. Think twice before pushing a password to a server other people run.
- **One user.** Every machine must log in to the server as the same user; different users see different clipboards. It is not meant for sharing with other people.
- **The server needs SFTP**, as remote folders do. The items are in `~/.local/share/yagni-commander/clipboard` there.

## Building

Install Rust with [rustup](https://rustup.rs/) (1.100 or newer; an older one stops with "requires rustc 1.100", fixed by `rustup update stable`), then the system packages:

- **macOS:** Xcode.
- **Kubuntu / Debian:** `sudo apt install build-essential pkg-config clang cmake libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libfontconfig-dev libfreetype-dev libx11-dev libx11-xcb-dev libxcb1-dev libvulkan-dev`
- **Arch / Omarchy:** `sudo pacman -S --needed base-devel clang cmake libxkbcommon libxkbcommon-x11 wayland fontconfig freetype2 libx11 libxcb vulkan-icd-loader`, plus the Vulkan driver for your GPU.

Then:

```sh
./run.sh [left-folder] [right-folder]
```

Without folders it reopens the ones from the last run.

To install your build as an app with its icon:

- **Linux:** `./build.sh && install/install-linux.sh` puts the binary in `~/.local/bin`, plus a launcher entry and icons under `~/.local/share`, so it shows in the app menu. `install/install-linux.sh uninstall` removes them.
- **macOS:** `./build.sh && install/install-mac.sh` builds `yagni-commander.app` and copies it to `~/Applications`, where Finder, Launchpad and Spotlight find it.

## Configuration

The settings dialog (Ctrl-,) edits a TOML file you can also edit by hand; a saved change applies at once, also in every other running instance. Help > Go to config file shows it in the active panel, ready for F4.

- Linux: `~/.config/yagni-commander/config.toml`
- macOS: `~/Library/Application Support/yagni-commander/config.toml`

Set `editor` to the command F4 runs, for example `editor = "code --wait"`. If its window opens behind yagni-commander, see [Windows that open behind yagni-commander](#windows-that-open-behind-yagni-commander).

Ctrl-Shift-T opens a terminal in the active panel's folder. On Linux it uses `$TERMINAL`, then your desktop's choice (KDE), then the first common terminal it finds; on macOS, Terminal.app. To pick one yourself, set `terminal` to the command to run, with `{active_dir}` for the folder if the terminal needs it as an argument: `terminal = "wezterm start --cwd {active_dir}"`, `terminal = "kitty --directory {active_dir}"`, or on macOS `terminal = "open -na WezTerm --args start --cwd {active_dir}"` (through `open`, so its window comes to the front).

Set `theme` to `tokyo-night` (the default), `gruvbox-dark`, `everforest-dark`, `dracula`, `breeze-dark`, `catppuccin-latte` (light) or `classic` (light), or pick one in the settings dialog; it switches at once.

## Development

`./build.sh` and `./run.sh` build (and run) a release build (on macOS `build.sh` also makes the `.app`), `--debug` for a debug one; `./clean.sh` removes the build output.

`./test.sh` (`cargo test --workspace`), `cargo clippy --workspace --all-targets` and, on Linux, `scripts/smoke.sh`, which drives the real app under Xvfb. The remote-folder tests run OpenSSH's `sftp-server` locally in place of a host (no server is started): `sudo apt install openssh-sftp-server` on Kubuntu (the update tests also need `curl`); Arch's `openssh` and macOS have it already; elsewhere point `YAGNI_SFTP_SERVER` at it. It needs `sudo apt install xvfb xdotool x11-utils imagemagick xclip mesa-vulkan-drivers` (Kubuntu) or `sudo pacman -S xorg-server-xvfb xdotool xorg-xprop imagemagick xclip vulkan-swrast` (Arch).

- [SPEC.md](SPEC.md): what the app does, and why.
- [ARCHITECTURE.md](ARCHITECTURE.md): how the code is organized, technical decisions, known issues.
- [ROADMAP.md](ROADMAP.md): what comes next.
- [CLAUDE.md](CLAUDE.md): how we work on it (with Claude Code).

### Releasing

The version lives in one place, `version` under `[workspace.package]` in the root `Cargo.toml`. Push your work first: the script runs only on a clean `main` that matches `origin/main`.

```sh
git push
release/release.sh 1.1.0    # asks once, then sets the version, updates Cargo.lock, runs the tests, commits, tags v1.1.0 and pushes
```

The script asks for confirmation before the slow part, then runs to the end on its own. It pushes the release commit and the tag with `git push --atomic origin main v1.1.0`: both or neither, so a release is never built from a commit that isn't on `main`. The tag starts the release workflow. If the push fails, the commit and tag stay local and the script prints that command to retry.

The workflow builds the macOS zip and the Linux tarball and uploads them, with `install.sh` and `SHA256SUMS`, as a draft release. Try the files, then publish the draft on the Releases page (`gh release edit v1.1.0 --draft=false`); only then does `releases/latest` serve it.

If the workflow fails: fix it, delete the draft (if one was made) and the tag, and tag the fixed commit again:

```sh
git push origin :v1.1.0 && git tag -d v1.1.0
git tag -a v1.1.0 -m v1.1.0 && git push origin v1.1.0
```

Version numbers: the major number for changes that break habits or files (keys, config, state), the minor number for new features, the patch number for fixes only.

### Testing an update

Only an installed copy can update itself (`~/.local/bin/yagni-commander` on Linux, `~/Applications/yagni-commander.app` on macOS), so a test needs an older version installed there. Then use Help > Check for updates, or turn on "Check for updates" and use the button in the status bar.

To test the released flow, install an older release with that release's own `install.sh`, which installs the version it came with:

```sh
curl -fsSL https://github.com/sebbarg/yagni-commander/releases/download/v1.14.3/install.sh | sh
```

Pick 1.14.3 or newer: older installers have no Cancel and no Downloading and Installing steps. Releases before 1.10.0 have no update button.

To test update code that isn't released yet, give your build an older version and install it. It then updates to the latest release on GitHub:

1. Lower `version` under `[workspace.package]` in `Cargo.toml`, e.g. to `1.14.0`.
2. `./build.sh`: the install scripts build nothing, they copy what is in `target/release/`.
3. `install/install-linux.sh` or `install/install-mac.sh`. Help > About shows the version you installed.
4. Afterwards, `git checkout Cargo.toml Cargo.lock`. Never commit the lowered version.

An `install.sh` that isn't released yet can't be tested through the app, since the app always asks GitHub. Run it on its own with `YAGNI_COMMANDER_RELEASES=file:///path/to/release-folders YAGNI_COMMANDER_VERSION=<version> sh install/install.sh`, where `v<version>/` in that folder holds the release's files and `SHA256SUMS`.

## License

MIT, see [LICENSE](LICENSE). Bundled third-party material (the icon font, the icon table and JetBrains Mono) is listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
