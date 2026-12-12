//! The pictures F3's image mode flips through: a panel's, in its order, as
//! they were when the viewer opened. Only the list and the place in it; the
//! viewer opens the files.

use std::path::{Path, PathBuf};

/// Which picture to flip to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flip {
    Next,
    Previous,
    First,
    Last,
}

/// Pictures in order and the one shown, which is never missing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Album {
    paths: Vec<PathBuf>,
    at: usize,
}

impl Album {
    /// `paths` with the one at `at` shown; `None` when there is none.
    pub fn new(paths: Vec<PathBuf>, at: usize) -> Option<Self> {
        (at < paths.len()).then_some(Self { paths, at })
    }

    pub fn path(&self, ix: usize) -> Option<&Path> {
        self.paths.get(ix).map(PathBuf::as_path)
    }

    /// The picture shown, counted from 1, and how many there are: `None`
    /// when it is the only one.
    pub fn place(&self) -> Option<(usize, usize)> {
        (self.paths.len() > 1).then_some((self.at + 1, self.paths.len()))
    }

    /// The index to flip to: `None` at that end already.
    pub fn target(&self, to: Flip) -> Option<usize> {
        let last = self.paths.len() - 1;
        let ix = match to {
            Flip::Next => self.at + 1,
            Flip::Previous => self.at.checked_sub(1)?,
            Flip::First => 0,
            Flip::Last => last,
        };
        (ix <= last && ix != self.at).then_some(ix)
    }

    /// The picture at `ix` is shown now.
    pub fn go(&mut self, ix: usize) {
        if ix < self.paths.len() {
            self.at = ix;
        }
    }

    /// Takes out a picture that can't be opened, never the one shown.
    pub fn drop_picture(&mut self, ix: usize) {
        if ix == self.at || ix >= self.paths.len() {
            return;
        }
        self.paths.remove(ix);
        if ix < self.at {
            self.at -= 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn album(names: &[&str], at: usize) -> Album {
        Album::new(names.iter().map(PathBuf::from).collect(), at).unwrap()
    }

    fn target(album: &Album, to: Flip) -> Option<&str> {
        album
            .target(to)
            .map(|ix| album.path(ix).unwrap().to_str().unwrap())
    }

    #[test]
    fn an_album_needs_a_place_in_its_list() {
        assert!(Album::new(Vec::new(), 0).is_none());
        assert!(Album::new(vec!["a".into()], 1).is_none());
        assert!(Album::new(vec!["a".into()], 0).is_some());
    }

    #[test]
    fn flipping_stops_at_both_ends() {
        let middle = album(&["a", "b", "c", "d"], 1);
        assert_eq!(target(&middle, Flip::Next), Some("c"));
        assert_eq!(target(&middle, Flip::Previous), Some("a"));
        assert_eq!(target(&middle, Flip::First), Some("a"));
        assert_eq!(target(&middle, Flip::Last), Some("d"));
        let first = album(&["a", "b"], 0);
        assert_eq!(target(&first, Flip::Previous), None);
        assert_eq!(target(&first, Flip::First), None, "there already");
        let last = album(&["a", "b"], 1);
        assert_eq!(target(&last, Flip::Next), None);
        assert_eq!(target(&last, Flip::Last), None, "there already");
    }

    #[test]
    fn the_place_counts_from_one_and_one_picture_has_none() {
        let mut album = album(&["a", "b", "c"], 0);
        assert_eq!(album.place(), Some((1, 3)));
        album.go(2);
        assert_eq!(album.place(), Some((3, 3)));
        album.go(9);
        assert_eq!(album.place(), Some((3, 3)), "no such picture");
        assert_eq!(Album::new(vec!["a".into()], 0).unwrap().place(), None);
    }

    #[test]
    fn a_dropped_picture_keeps_the_place_on_the_same_one() {
        let mut album = album(&["a", "b", "c", "d"], 2);
        album.drop_picture(0);
        assert_eq!(album.place(), Some((2, 3)));
        album.drop_picture(2);
        assert_eq!(album.place(), Some((2, 2)));
        assert_eq!(target(&album, Flip::Previous), Some("b"));
        assert_eq!(target(&album, Flip::Next), None);
        album.drop_picture(1);
        assert_eq!(album.place(), Some((2, 2)), "never the one shown");
        album.drop_picture(7);
        assert_eq!(album.place(), Some((2, 2)), "no such picture");
    }
}
