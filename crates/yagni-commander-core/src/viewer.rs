//! The F3 viewer's byte work: reading huge files by position, splitting them
//! into display rows, and counting lines in the background. No gpui here.

mod album;
mod animation;
mod copy;
mod document;
mod hex;
mod images;
mod layout;
mod lines;
mod picture;
mod search;
mod source;
mod syntax;

pub use album::{Album, Flip};
pub use animation::play;
pub use copy::{COPY_CAP, Copy, TooLarge};
pub use document::Document;
pub use hex::{HEX_ROW, offset_digits};
/// A decoded picture's pixels, or an animation's with the time they show.
pub use image::Frame;
pub use images::{Blocks, IMAGE_CAP, Images, has_scheme, local_image};
pub use layout::{
    BLOCK, Encoding, HexColumn, Highlight, MAX_ROW_CHARS, ROW_WINDOW, Row, Visible, Wrap,
};
pub use lines::{LineIndex, count_lines};
pub use picture::{PICTURE_PIXELS, PICTURE_SIDE, Picture, is_picture_name, read_picture};
pub use search::{Direction, find};
pub use source::{FileSource, FileStamp, Source};
pub use syntax::{
    LANGUAGES, Role, SOURCE_CAP, display_name, language, pick_key, role, row_classes,
};
