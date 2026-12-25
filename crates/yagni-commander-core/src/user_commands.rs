//! User commands (Ctrl-S): programs the user lists to open the entry under
//! the cursor with, for file types nothing is registered for. A command is
//! split into words here and started directly, never through a shell, so a
//! file name can't change what runs.
//!
//! On a remote folder the parameters are the paths on the host, and a
//! command must name the host (`{active_host}`): one written for local files
//! would otherwise open whatever has the same path on this machine.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::apps::App;
use crate::commander::Side;
use crate::remote;

/// Which panel a parameter reads: the word before its `_`.
const PANELS: [(&str, Which); 4] = [
    ("active", Which::Active),
    ("inactive", Which::Inactive),
    ("left", Which::Left),
    ("right", Which::Right),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Which {
    Active,
    Inactive,
    Left,
    Right,
}

/// What a parameter asks for, after its panel's `active_`, `inactive_`,
/// `left_` or `right_`.
const PARTS: [(&str, Part, &str); 6] = [
    (
        "path",
        Part::Path,
        "full path of the entry under the cursor",
    ),
    ("name", Part::Name, "its name, with the extension"),
    ("stem", Part::Stem, "its name, without the extension"),
    ("ext", Part::Ext, "its extension, without the dot"),
    ("dir", Part::Dir, "full path of the panel's folder"),
    (
        "host",
        Part::Host,
        "a remote folder's host; the paths are then the host's",
    ),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Path,
    Name,
    Stem,
    Ext,
    Dir,
    Host,
}

/// Every parameter with what it stands for: the active panel's first, then
/// the inactive, left and right panel's, each in the same order.
pub fn parameters() -> Vec<(String, String)> {
    PANELS
        .iter()
        .flat_map(|(panel, _)| {
            PARTS
                .iter()
                .map(move |(part, _, text)| (format!("{{{panel}_{part}}}"), (*text).to_owned()))
        })
        .collect()
}

/// The parameters as the help box's table: a row per part, with its
/// parameter for each panel (active, inactive, left, right) and what it
/// stands for.
pub fn parameter_rows() -> Vec<([String; 4], &'static str)> {
    PARTS
        .iter()
        .map(|(part, _, text)| {
            (
                PANELS.map(|(panel, _)| format!("{{{panel}_{part}}}")),
                *text,
            )
        })
        .collect()
}

/// Every parameter with its value on `panels`, in [`parameters`]' order, or
/// a note saying why it has none.
pub fn values(panels: &Panels) -> Vec<(String, Result<OsString, &'static str>)> {
    PANELS
        .iter()
        .flat_map(|(name, which)| {
            let place = panels.place(*which).ok();
            PARTS.iter().map(move |(part_name, part, _)| {
                let value = match place {
                    None => Err("inside an archive"),
                    Some(place) => place
                        .part(*part)
                        .map(OsStr::to_owned)
                        .ok_or("not a remote folder"),
                };
                (format!("{{{name}_{part_name}}}"), value)
            })
        })
        .collect()
}

/// A panel as a command sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// The host of a remote folder; the paths are then the host's.
    host: Option<String>,
    /// The entry under the cursor; on ".." the panel's folder.
    entry: PathBuf,
    /// The panel's folder.
    dir: PathBuf,
}

impl Place {
    /// `entry` and `dir` are panel paths, `sftp://host/...` on a host.
    pub fn new(entry: PathBuf, dir: PathBuf) -> Self {
        let on_host = |path: &Path| {
            let location = remote::parse(path)?;
            Some(PathBuf::from(OsStr::from_bytes(location.path)))
        };
        Self {
            host: remote::parse(&dir).map(|location| location.host.to_owned()),
            entry: on_host(&entry).unwrap_or(entry),
            dir: on_host(&dir).unwrap_or(dir),
        }
    }

    /// `None` only for the host of a local folder.
    fn part(&self, part: Part) -> Option<&OsStr> {
        let empty = OsStr::new("");
        Some(match part {
            Part::Path => self.entry.as_os_str(),
            Part::Name => self.entry.file_name().unwrap_or(empty),
            Part::Stem => self.entry.file_stem().unwrap_or(empty),
            Part::Ext => self.entry.extension().unwrap_or(empty),
            Part::Dir => self.dir.as_os_str(),
            Part::Host => OsStr::new(self.host.as_deref()?),
        })
    }
}

/// What a command runs on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Panels {
    pub active: Place,
    /// `None` while the other panel is inside an archive.
    pub inactive: Option<Place>,
    /// The active panel's side, for `left_` and `right_`.
    pub active_side: Side,
    /// Where the program starts.
    pub cwd: PathBuf,
}

impl Panels {
    /// The panel `which` names, or why it can't be used.
    fn place(&self, which: Which) -> Result<&Place, &'static str> {
        let side = match which {
            Which::Active => return Ok(&self.active),
            Which::Inactive => return self.inactive.as_ref().ok_or(IN_ARCHIVE),
            Which::Left => Side::Left,
            Which::Right => Side::Right,
        };
        if side == self.active_side {
            Ok(&self.active)
        } else {
            self.inactive.as_ref().ok_or(match side {
                Side::Left => LEFT_IN_ARCHIVE,
                Side::Right => RIGHT_IN_ARCHIVE,
            })
        }
    }
}

/// One piece of a word.
#[derive(Debug, PartialEq, Eq)]
enum Piece<'a> {
    Text(&'a str),
    Parameter { which: Which, part: Part },
}

const UNKNOWN: &str = "Unknown parameter: see Help for the list";
const IN_ARCHIVE: &str = "The other panel is inside an archive";
const LEFT_IN_ARCHIVE: &str = "The left panel is inside an archive";
const RIGHT_IN_ARCHIVE: &str = "The right panel is inside an archive";
const NEEDS_HOST: &str = "On a remote folder a command must name the host: use {active_host}";
const OTHER_NEEDS_HOST: &str =
    "The other panel is on a remote folder: the command must name its host, with {inactive_host}";
const NO_HOST: &str =
    "A host parameter, such as {active_host}, needs that panel on a remote folder";

/// The panel `text` starts with, `active_` or another, and the rest.
fn panel_prefix(text: &str) -> Option<(Which, &str)> {
    PANELS.iter().find_map(|(name, which)| {
        let rest = text.strip_prefix(name)?.strip_prefix('_')?;
        Some((*which, rest))
    })
}

/// `word` cut at its parameters. `{word}` in lowercase letters and
/// underscores must be a parameter, so a misspelled one is refused instead
/// of reaching the program as text; so must anything starting with a
/// panel, `{active_`, `{inactive_`, `{left_` or `{right_`. Other braces are
/// plain text: `{}` for find, `{print $1}` for awk.
fn pieces(word: &str) -> Result<Vec<Piece<'_>>, &'static str> {
    let mut out = Vec::new();
    let mut rest = word;
    while let Some(start) = rest.find('{') {
        let inner = &rest[start + 1..];
        let end = inner.find('}');
        let plain_word = end.is_some_and(|end| {
            end > 0
                && inner[..end]
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c == '_')
        });
        if !plain_word && panel_prefix(inner).is_none() {
            out.push(Piece::Text(&rest[..=start]));
            rest = inner;
            continue;
        }
        let end = end.ok_or(UNKNOWN)?;
        let (which, name) = panel_prefix(&inner[..end]).ok_or(UNKNOWN)?;
        let (_, part, _) = PARTS.iter().find(|(n, ..)| *n == name).ok_or(UNKNOWN)?;
        out.push(Piece::Text(&rest[..start]));
        out.push(Piece::Parameter { which, part: *part });
        rest = &inner[end + 1..];
    }
    out.push(Piece::Text(rest));
    Ok(out)
}

fn has_parameter(pieces: &[Piece<'_>]) -> bool {
    pieces.iter().any(|p| matches!(p, Piece::Parameter { .. }))
}

/// One command, as stored in `config.toml` (`[[commands]]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserCommand {
    /// `&` marks the letter, as in the hotlist. May be left out: the popup
    /// then shows the command.
    #[serde(default)]
    pub name: String,
    pub command: String,
}

/// The command's words. Spaces separate them; `"..."` and `'...'` keep
/// spaces in a word; a backslash outside single quotes takes the next
/// character as it is. `None` when a quote is left open or a backslash ends
/// the text.
fn split(text: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut started = false;
    let mut quote = None;
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        match (quote, ch) {
            (Some(q), _) if ch == q => quote = None,
            (Some('\''), _) => word.push(ch),
            (_, '\\') => {
                word.push(chars.next()?);
                started = true;
            }
            (Some(_), _) => word.push(ch),
            (None, '"' | '\'') => {
                quote = Some(ch);
                started = true;
            }
            (None, _) if ch.is_whitespace() => {
                if started {
                    words.push(std::mem::take(&mut word));
                }
                started = false;
            }
            (None, _) => {
                word.push(ch);
                started = true;
            }
        }
    }
    if quote.is_some() {
        return None;
    }
    if started {
        words.push(word);
    }
    Some(words)
}

/// The words of a usable command, or why it can't run.
fn checked(text: &str) -> Result<Vec<String>, &'static str> {
    let words = split(text).ok_or("A quote is left open, or a backslash ends the command")?;
    for word in &words {
        pieces(word)?;
    }
    match words.first() {
        None => Err("Enter a command"),
        Some(program) if program.is_empty() || has_parameter(&pieces(program)?) => {
            Err("A command must start with a program")
        }
        Some(_) => Ok(words),
    }
}

/// The Configure dialog's check of a typed command.
pub fn validate(text: &str) -> Result<(), &'static str> {
    checked(text).map(|_| ())
}

/// The hosts a command names, through the host parameters in `words`.
fn hosts_named<'a>(words: &[Vec<Piece<'_>>], panels: &'a Panels) -> Vec<&'a str> {
    words
        .iter()
        .flatten()
        .filter_map(|piece| match piece {
            Piece::Parameter {
                which,
                part: Part::Host,
            } => panels.place(*which).ok()?.host.as_deref(),
            _ => None,
        })
        .collect()
}

/// `pieces` joined, the parameters filled in from `panels`. A path on a
/// host is refused unless the command names that host (`hosts`). A value
/// need not be UTF-8.
fn filled(pieces: &[Piece<'_>], panels: &Panels, hosts: &[&str]) -> Result<OsString, &'static str> {
    let mut out = OsString::new();
    for piece in pieces {
        match piece {
            Piece::Text(text) => out.push(text),
            Piece::Parameter { which, part } => {
                let place = panels.place(*which)?;
                if place.host.as_deref().is_some_and(|h| !hosts.contains(&h)) {
                    return Err(OTHER_NEEDS_HOST);
                }
                out.push(place.part(*part).ok_or(NO_HOST)?);
            }
        }
    }
    Ok(out)
}

/// `command` as a program to start on `panels`, with exactly the arguments
/// written: nothing is added. A program written `~/...` is under `home`,
/// since no shell expands it. With the active panel on a host, a command
/// that doesn't name that host is refused, whatever else it uses.
pub fn prepare(command: &str, panels: &Panels, home: &Path) -> Result<App, &'static str> {
    let mut words = checked(command)?.into_iter();
    let name = words.next().unwrap_or_default();
    let words: Vec<String> = words.collect();
    let words = words
        .iter()
        .map(|word| pieces(word))
        .collect::<Result<Vec<_>, _>>()?;
    let hosts = hosts_named(&words, panels);
    let active_host = panels.active.host.as_deref();
    if active_host.is_some_and(|host| !hosts.contains(&host)) {
        return Err(NEEDS_HOST);
    }
    let program = match name.strip_prefix("~/") {
        Some(rest) => home.join(rest).into_os_string(),
        None => OsString::from(&name),
    };
    let args = words
        .iter()
        .map(|word| filled(word, panels, &hosts))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(App {
        name,
        default: false,
        program,
        args,
        dir: panels.cwd.clone(),
    })
}

/// `app`'s program and arguments as one line, for the operation log: each
/// word as a command would write it, so the line splits back into the same
/// words. A value that is not UTF-8 is shown lossily.
pub fn command_line(app: &App) -> String {
    std::iter::once(&app.program)
        .chain(&app.args)
        .map(|word| quoted(&word.to_string_lossy()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// `word` as it is, or in single quotes when it is empty or holds a space,
/// a quote or a backslash; a `'` inside becomes `'\''`.
fn quoted(word: &str) -> String {
    let plain = !word.is_empty()
        && !word
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '\'' | '"' | '\\'));
    if plain {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

const TERMINAL_ONLY: &str = "A terminal command takes no parameter but {active_dir}";

/// The `terminal` setting (Ctrl-Shift-T) as a program to start in `dir`:
/// split like a user command, `~/` expanded the same way, and
/// `{active_dir}`, the folder, its only parameter.
pub fn prepare_terminal(command: &str, dir: &Path, home: &Path) -> Result<App, &'static str> {
    let unknown = |why| if why == UNKNOWN { TERMINAL_ONLY } else { why };
    for word in split(command).into_iter().flatten() {
        let only_dir = pieces(&word).map_err(unknown)?.iter().all(|piece| {
            matches!(
                piece,
                Piece::Text(_)
                    | Piece::Parameter {
                        which: Which::Active,
                        part: Part::Dir
                    }
            )
        });
        if !only_dir {
            return Err(TERMINAL_ONLY);
        }
    }
    let panels = Panels {
        active: Place::new(dir.to_owned(), dir.to_owned()),
        inactive: None,
        active_side: Side::Left,
        cwd: dir.to_owned(),
    };
    prepare(command, &panels, home)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::ffi::OsStringExt;

    fn place(entry: &str, dir: &str) -> Place {
        Place::new(entry.into(), dir.into())
    }

    /// The active (left) panel on `a b.txt` in `/srv` of the host `box`.
    fn on_host() -> Panels {
        Panels {
            active: place("sftp://box/srv/a b.txt", "sftp://box/srv"),
            cwd: "/h".into(),
            ..panels("/unused")
        }
    }

    fn panels(file: &str) -> Panels {
        Panels {
            active: place(file, "/f"),
            inactive: Some(place("/o/b.tar.gz", "/o")),
            active_side: Side::Left,
            cwd: "/d".into(),
        }
    }

    fn args_for(command: &str, file: &str) -> (OsString, Vec<OsString>) {
        let app = prepare(command, &panels(file), Path::new("/h")).unwrap();
        (app.program, app.args)
    }

    fn os(texts: &[&str]) -> Vec<OsString> {
        texts.iter().map(OsString::from).collect()
    }

    #[test]
    fn words_are_split_on_spaces_and_kept_by_quotes() {
        let words = split(r#"open -a "DB Browser" 'a "b"' c\ d "e\"f" """#).unwrap();
        assert_eq!(
            words,
            ["open", "-a", "DB Browser", "a \"b\"", "c d", "e\"f", ""]
        );
        assert_eq!(split(r"'a\b'").unwrap(), [r"a\b"]);
        assert_eq!(split("  ").unwrap(), Vec::<String>::new());
    }

    #[test]
    fn an_open_quote_or_a_last_backslash_is_refused() {
        for text in ["a \"b", "a 'b", "a\\"] {
            assert!(validate(text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_command_needs_a_program() {
        assert_eq!(validate("  "), Err("Enter a command"));
        for text in ["\"\" x", "{active_path}", "a{inactive_dir} b"] {
            assert_eq!(validate(text), Err("A command must start with a program"));
        }
        assert_eq!(validate("sqlitebrowser {active_path}"), Ok(()));
    }

    #[test]
    fn every_parameter_is_filled_in() {
        let command = "x {active_path} {active_name} {active_stem} {active_ext} {active_dir} \
                       {inactive_path} {inactive_name} {inactive_stem} {inactive_ext} {inactive_dir}";
        assert_eq!(
            args_for(command, "/f/a.db").1,
            os(&[
                "/f/a.db",
                "a.db",
                "a",
                "db",
                "/f",
                "/o/b.tar.gz",
                "b.tar.gz",
                "b.tar",
                "gz",
                "/o",
            ])
        );
    }

    #[test]
    fn the_help_lists_every_parameter_and_they_all_work() {
        let list = parameters();
        assert_eq!(list.len(), 24);
        for (name, _) in list {
            assert_eq!(validate(&format!("x {name}")), Ok(()), "{name}");
        }
    }

    #[test]
    fn the_help_table_holds_every_parameter_once() {
        let rows = parameter_rows();
        assert_eq!(
            rows[0].0,
            [
                "{active_path}",
                "{inactive_path}",
                "{left_path}",
                "{right_path}"
            ]
        );
        let mut table: Vec<_> = rows.into_iter().flat_map(|(names, _)| names).collect();
        let mut flat: Vec<_> = parameters().into_iter().map(|(name, _)| name).collect();
        table.sort();
        flat.sort();
        assert_eq!(table, flat);
    }

    #[test]
    fn left_and_right_follow_the_sides_not_the_focus() {
        let command = "x {left_path} {right_dir} {left_name}";
        let mut p = panels("/f/a.db");
        let home = Path::new("/h");
        let args = prepare(command, &p, home).unwrap().args;
        assert_eq!(args, os(&["/f/a.db", "/o", "a.db"]));
        p.active_side = Side::Right;
        let args = prepare(command, &p, home).unwrap().args;
        assert_eq!(args, os(&["/o/b.tar.gz", "/f", "b.tar.gz"]));
    }

    #[test]
    fn the_values_are_what_a_command_gets() {
        let p = panels("/f/a.db");
        let values = values(&p);
        let names: Vec<_> = parameters().into_iter().map(|(name, _)| name).collect();
        assert_eq!(
            values.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>(),
            names
        );
        for (name, value) in values {
            if name.ends_with("_host}") {
                assert_eq!(value, Err("not a remote folder"), "{name}");
                continue;
            }
            let (_, args) = args_for(&format!("x {name}"), "/f/a.db");
            assert_eq!(value, Ok(args[0].clone()), "{name}");
        }
    }

    #[test]
    fn a_host_is_a_value_only_on_a_remote_folder() {
        let values = values(&on_host());
        let value = |name: &str| {
            let found = values.iter().find(|(n, _)| n == name);
            found.expect("listed").1.clone()
        };
        assert_eq!(value("{active_host}"), Ok("box".into()));
        assert_eq!(value("{left_host}"), Ok("box".into()));
        assert_eq!(value("{active_path}"), Ok("/srv/a b.txt".into()));
        assert_eq!(value("{inactive_host}"), Err("not a remote folder"));
        assert_eq!(value("{right_host}"), Err("not a remote folder"));
    }

    #[test]
    fn on_a_host_the_parameters_are_the_host_and_the_paths_there() {
        let app = prepare(
            "code --remote ssh-remote+{active_host} {active_path} {active_dir} {active_name} {active_stem} {active_ext}",
            &on_host(),
            Path::new("/h"),
        )
        .unwrap();
        assert_eq!(
            app.args,
            os(&[
                "--remote",
                "ssh-remote+box",
                "/srv/a b.txt",
                "/srv",
                "a b.txt",
                "a b",
                "txt",
            ])
        );
        assert_eq!(app.dir, Path::new("/h"));
    }

    #[test]
    fn the_root_of_a_host_is_a_slash() {
        let mut p = on_host();
        p.active = place("sftp://me@box/", "sftp://me@box/");
        let app = prepare("x {active_host}:{active_dir}", &p, Path::new("/h")).unwrap();
        assert_eq!(app.args, os(&["me@box:/"]));
    }

    #[test]
    fn a_command_that_does_not_name_the_host_is_refused_there() {
        for command in ["x {active_path}", "x {left_dir}", "x", "x {inactive_path}"] {
            assert_eq!(
                prepare(command, &on_host(), Path::new("/h")).unwrap_err(),
                NEEDS_HOST,
                "{command}"
            );
        }
        let named = prepare("x {left_host} {active_path}", &on_host(), Path::new("/h"));
        assert_eq!(named.unwrap().args, os(&["box", "/srv/a b.txt"]));
    }

    #[test]
    fn the_other_panels_host_must_be_named_only_if_that_panel_is_used() {
        let mut p = panels("/f/a");
        p.inactive = Some(place("sftp://box/srv/b", "sftp://box/srv"));
        let run = |command| prepare(command, &p, Path::new("/h")).map(|app| app.args);
        assert_eq!(run("x {active_path}"), Ok(os(&["/f/a"])));
        assert_eq!(run("x {inactive_path}"), Err(OTHER_NEEDS_HOST));
        assert_eq!(run("x {right_path}"), Err(OTHER_NEEDS_HOST));
        assert_eq!(
            run("scp {active_path} {inactive_host}:{inactive_dir}"),
            Ok(os(&["/f/a", "box:/srv"]))
        );
    }

    #[test]
    fn two_panels_on_one_host_need_it_named_once() {
        let mut p = on_host();
        p.inactive = Some(place("sftp://box/tmp/b", "sftp://box/tmp"));
        let command = "ssh {active_host} diff {active_dir} {inactive_path}";
        let app = prepare(command, &p, Path::new("/h")).unwrap();
        assert_eq!(app.args, os(&["box", "diff", "/srv", "/tmp/b"]));
        p.inactive = Some(place("sftp://other/tmp/b", "sftp://other/tmp"));
        assert_eq!(
            prepare(command, &p, Path::new("/h")).unwrap_err(),
            OTHER_NEEDS_HOST
        );
    }

    #[test]
    fn a_host_is_refused_on_a_local_folder() {
        let p = panels("/f/a");
        for command in ["x {active_host}", "x {inactive_host}", "x {right_host}"] {
            assert_eq!(
                prepare(command, &p, Path::new("/h")).unwrap_err(),
                NO_HOST,
                "{command}"
            );
        }
    }

    #[test]
    fn the_other_panels_values_are_missing_while_it_is_in_an_archive() {
        let mut p = panels("/f/a");
        p.inactive = None;
        let values = values(&p);
        assert_eq!(values[0], ("{active_path}".into(), Ok("/f/a".into())));
        for (name, value) in &values {
            let other = name.starts_with("{inactive_") || name.starts_with("{right_");
            assert_eq!(*value == Err("inside an archive"), other, "{name}");
        }
    }

    #[test]
    fn a_side_in_an_archive_is_named_when_used() {
        let mut p = panels("/f/a");
        p.inactive = None;
        let home = Path::new("/h");
        assert_eq!(prepare("x {left_dir}", &p, home).unwrap().args, os(&["/f"]));
        assert_eq!(
            prepare("x {right_dir}", &p, home).unwrap_err(),
            RIGHT_IN_ARCHIVE
        );
        p.active_side = Side::Right;
        assert_eq!(
            prepare("x {left_name}", &p, home).unwrap_err(),
            LEFT_IN_ARCHIVE
        );
        assert_eq!(
            prepare("x {right_name}", &p, home).unwrap().args,
            os(&["a"])
        );
    }

    #[test]
    fn the_command_line_splits_back_into_the_same_words() {
        let words = ["/h/bin/x", "a b", "it's", "\"q\"", r"c\d", "", "-n", "{x}"];
        let app = App {
            name: "x".into(),
            default: false,
            program: words[0].into(),
            args: os(&words[1..]),
            dir: "/d".into(),
        };
        let line = command_line(&app);
        assert_eq!(line, r#"/h/bin/x 'a b' 'it'\''s' '"q"' 'c\d' '' -n {x}"#);
        assert_eq!(split(&line).unwrap(), words);
    }

    #[test]
    fn a_name_without_an_extension_has_an_empty_one() {
        assert_eq!(
            args_for("x {active_stem} {active_ext}", "/f/.bashrc").1,
            os(&[".bashrc", ""])
        );
        assert_eq!(args_for("x {active_name}", "/").1, os(&[""]));
    }

    #[test]
    fn parameters_work_inside_a_word_and_more_than_once() {
        let (program, args) = args_for(
            "x --db={active_path} {active_stem}.{active_stem}",
            "/f/a.db",
        );
        assert_eq!(program, "x");
        assert_eq!(args, os(&["--db=/f/a.db", "a.a"]));
    }

    #[test]
    fn nothing_is_added_to_a_command() {
        assert_eq!(args_for("x", "/f/a.db").1, Vec::<OsString>::new());
        assert_eq!(args_for("x -r", "/f/a.db").1, os(&["-r"]));
        assert_eq!(
            args_for("x -C {active_dir}", "/f/a.db").1,
            os(&["-C", "/f"])
        );
    }

    #[test]
    fn other_braces_are_plain_text() {
        assert_eq!(
            args_for("x a{ {} {1..3} {Foo} '{ print $1 }' {active_name}", "/f/a").1,
            os(&["a{", "{}", "{1..3}", "{Foo}", "{ print $1 }", "a"])
        );
    }

    #[test]
    fn a_misspelled_parameter_is_refused() {
        for text in [
            "x {active_pth}",
            "x {inactive_}",
            "x {left_}",
            "x {right_pth}",
            "x {left_path",
            "x {lefty_path}",
            "x {right}",
            "x {active_path",
            "x {active_1}",
            "x {file_{active_x}",
            "x {file}",
            "x {acitve_path}",
            "x {active}",
            "x {print}",
        ] {
            assert_eq!(validate(text), Err(UNKNOWN), "{text}");
        }
    }

    #[test]
    fn the_other_panel_must_not_be_in_an_archive_only_if_it_is_used() {
        let mut p = panels("/f/a");
        p.inactive = None;
        let home = Path::new("/h");
        assert_eq!(
            prepare("x {inactive_dir}", &p, home).unwrap_err(),
            IN_ARCHIVE
        );
        assert_eq!(
            prepare("x {active_name}", &p, home).unwrap().args,
            os(&["a"])
        );
    }

    #[test]
    fn a_file_name_stays_one_argument_whatever_it_holds() {
        let file = "/f/a b; rm -rf \"$HOME\".db";
        assert_eq!(args_for("x {active_path}", file).1, os(&[file]));
    }

    #[test]
    fn a_file_name_need_not_be_utf8() {
        let file = PathBuf::from(OsString::from_vec(b"/f/\xff.db".to_vec()));
        let mut p = panels("/f");
        p.active.entry = file.clone();
        let app = prepare("x {active_path}", &p, Path::new("/h")).unwrap();
        assert_eq!(app.args, [file.into_os_string()]);
    }

    #[test]
    fn a_program_under_home_is_expanded() {
        assert_eq!(args_for("~/bin/x", "/f").0, "/h/bin/x");
        assert_eq!(args_for("~x/y", "/f").0, "~x/y");
    }

    #[test]
    fn it_starts_in_the_folder_given_and_is_named_by_its_program() {
        let app = prepare("x", &panels("/f"), Path::new("/h")).unwrap();
        assert_eq!(app.dir, Path::new("/d"));
        assert_eq!(app.name, "x");
        assert!(!app.default);
    }

    #[test]
    fn a_bad_command_is_not_prepared() {
        assert!(prepare("a \"b", &panels("/f"), Path::new("/h")).is_err());
    }

    #[test]
    fn a_terminal_command_gets_its_folder_as_active_dir() {
        let (dir, home) = (Path::new("/f/a b"), Path::new("/h"));
        let app = prepare_terminal("wezterm start --cwd {active_dir}", dir, home).unwrap();
        assert_eq!(app.program, "wezterm");
        assert_eq!(app.args, os(&["start", "--cwd", "/f/a b"]));
        assert_eq!(app.dir, dir);
        let app = prepare_terminal("~/bin/t --dir={active_dir} 'x y'", dir, home).unwrap();
        assert_eq!(app.program, "/h/bin/t");
        assert_eq!(app.args, os(&["--dir=/f/a b", "x y"]));
        let app = prepare_terminal("awk '{print $1}'", dir, home).unwrap();
        assert_eq!(app.args, os(&["{print $1}"]), "other braces are text");
    }

    #[test]
    fn a_terminal_command_takes_no_other_parameter() {
        let (dir, home) = (Path::new("/f"), Path::new("/h"));
        for command in [
            "t {active_path}",
            "t {inactive_dir}",
            "t {left_dir}",
            "t {right_dir}",
            "t {active_host}",
            "t {activ_dir}",
            "t {dir}",
        ] {
            assert_eq!(
                prepare_terminal(command, dir, home).unwrap_err(),
                TERMINAL_ONLY,
                "{command}"
            );
        }
        assert!(prepare_terminal("t \"x", dir, home).is_err());
        assert!(prepare_terminal("{active_dir}", dir, home).is_err());
        assert!(prepare_terminal("  ", dir, home).is_err());
    }
}
