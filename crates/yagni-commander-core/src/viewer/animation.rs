//! Image mode's animations: the frames of an animated GIF, WebP or PNG, for
//! as long as they are wanted. Each round decodes the file again, so a long
//! animation takes no more memory than a short one.

use std::io::{BufRead, BufReader, Seek};
use std::time::Duration;

use image::codecs::gif::GifDecoder;
use image::codecs::png::PngDecoder;
use image::codecs::webp::WebPDecoder;
use image::metadata::Orientation;
use image::{
    AnimationDecoder, Delay, DynamicImage, Frame, Frames, ImageDecoder, ImageFormat, ImageReader,
    Rgba, RgbaImage, imageops,
};

use super::picture::{MAX_ALLOC, Reader, drawable, limits, read_full};
use super::source::Source;

/// A larger animation shows its first frame only: a decoder holds up to four
/// whole frames of 4 bytes per pixel (the canvas, the one before it, the new
/// frame and the copy handed over).
const ANIMATION_PIXELS: u64 = MAX_ALLOC / 16;

/// A frame meant to show this long or less (many files say 0) shows for
/// `FAST_FRAME` instead, as in browsers.
const TOO_FAST: Duration = Duration::from_millis(10);
const FAST_FRAME: Duration = Duration::from_millis(100);

/// Hands `show` the frames of an animated GIF, WebP or PNG, from the first,
/// each whole and with the time it shows, over and over until `show` returns
/// false; upright and cut to `max_side` like `read_picture`'s. Returns at
/// once for anything else, a file of one frame included. A damaged file plays
/// the frames before the damage.
pub fn play<S: Source>(source: &S, max_side: u32, mut show: impl FnMut(Frame) -> bool) {
    let mut own_size = None;
    while let Some(mut animation) = Animation::open(source) {
        // Another size: the file was written over meanwhile.
        if *own_size.get_or_insert(animation.size) != animation.size {
            return;
        }
        let orientation = animation.orientation;
        let (Some(first), Some(second)) = (animation.next(), animation.next()) else {
            return;
        };
        for frame in [first, second].into_iter().chain(animation) {
            let delay = Delay::from_saturating_duration(shown_for(frame.delay().into()));
            let mut image = DynamicImage::from(frame.into_buffer());
            image.apply_orientation(orientation);
            let pixels = drawable(image, max_side);
            if !show(Frame::from_parts(pixels, 0, 0, delay)) {
                return;
            }
        }
    }
}

fn shown_for(delay: Duration) -> Duration {
    if delay <= TOO_FAST { FAST_FRAME } else { delay }
}

/// One round through a file's frames, up to the first damaged one.
struct Animation<'a> {
    size: (u32, u32),
    orientation: Orientation,
    frames: Frames<'a>,
}

impl<'a> Animation<'a> {
    /// `None` for a file that is no animation or over the limits.
    fn open<S: Source>(source: &'a S) -> Option<Self> {
        let stream = || BufReader::new(Reader { source, pos: 0 });
        let format = ImageReader::new(stream()).with_guessed_format().ok()?;
        match format.format()? {
            ImageFormat::Gif => {
                let decoder = GifDecoder::new(stream()).ok()?;
                Self::checked(decoder, |d| Some(d.into_frames()))
            }
            ImageFormat::Png => {
                let decoder = PngDecoder::with_limits(stream(), limits()).ok()?;
                if !decoder.is_apng().ok()? {
                    return None;
                }
                Self::checked(decoder, |d| {
                    let frames = PngFrames::new(stream(), d.dimensions())?;
                    Some(Frames::new(Box::new(frames.map(Ok))))
                })
            }
            ImageFormat::WebP => {
                let decoder = WebPDecoder::new(stream()).ok()?;
                if !decoder.has_animation() {
                    return None;
                }
                Self::checked(decoder, |d| {
                    let frames = WebpFrames::new(source, d.dimensions());
                    Some(Frames::new(Box::new(frames.map(Ok))))
                })
            }
            _ => None,
        }
    }

    fn checked<D: ImageDecoder>(
        mut decoder: D,
        frames: impl FnOnce(D) -> Option<Frames<'a>>,
    ) -> Option<Self> {
        let size = decoder.dimensions();
        if u64::from(size.0) * u64::from(size.1) > ANIMATION_PIXELS {
            return None;
        }
        decoder.set_limits(limits()).ok()?;
        Some(Self {
            size,
            orientation: decoder.orientation().ok()?,
            frames: frames(decoder)?,
        })
    }
}

impl Iterator for Animation<'_> {
    type Item = Frame;

    fn next(&mut self) -> Option<Frame> {
        self.frames.next()?.ok()
    }
}

/// The picture an animation's frames are drawn on, for WebP and PNG, whose
/// frames may be only the part that changed. Not the `image` crate's own
/// (0.25.10, image-webp 0.2.4), which differ from the formats' rules: WebP
/// frames are never cleared though they ask for it, and a PNG frame that is
/// to be undone brings back what the frame before it had cleared.
struct Canvas {
    pixels: RgbaImage,
    /// Done to the last frame before the next is drawn.
    pending: Pending,
}

enum Pending {
    Nothing,
    Clear(Place),
    Restore(RgbaImage),
}

/// What becomes of a frame once its time is over.
#[derive(Clone, Copy)]
enum Then {
    Stays,
    Cleared,
    Undone,
}

#[derive(Clone, Copy)]
struct Place {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

impl Canvas {
    fn new((width, height): (u32, u32)) -> Self {
        Self {
            pixels: RgbaImage::new(width, height),
            pending: Pending::Nothing,
        }
    }

    /// Draws `part` at (`x`, `y`), over what is there or (`replaces`) in its
    /// place. The whole picture then, or `None` if the part doesn't fit.
    fn draw(
        &mut self,
        part: &RgbaImage,
        (x, y): (u32, u32),
        replaces: bool,
        then: Then,
    ) -> Option<RgbaImage> {
        let (width, height) = part.dimensions();
        if x + width > self.pixels.width() || y + height > self.pixels.height() {
            return None;
        }
        match std::mem::replace(&mut self.pending, Pending::Nothing) {
            Pending::Nothing => {}
            Pending::Clear(old) => {
                for y in old.y..old.y + old.height {
                    for x in old.x..old.x + old.width {
                        self.pixels.put_pixel(x, y, Rgba([0; 4]));
                    }
                }
            }
            Pending::Restore(before) => self.pixels = before,
        }
        self.pending = match then {
            Then::Stays => Pending::Nothing,
            Then::Cleared => Pending::Clear(Place {
                x,
                y,
                width,
                height,
            }),
            Then::Undone => Pending::Restore(self.pixels.clone()),
        };
        if replaces {
            imageops::replace(&mut self.pixels, part, x.into(), y.into());
        } else {
            imageops::overlay(&mut self.pixels, part, x.into(), y.into());
        }
        Some(self.pixels.clone())
    }
}

/// An animated PNG's frames, without a first picture that is no part of the
/// animation (for programs that show no animations).
struct PngFrames<R: BufRead + Seek> {
    reader: png::Reader<R>,
    canvas: Canvas,
}

impl<R: BufRead + Seek> PngFrames<R> {
    fn new(stream: R, size: (u32, u32)) -> Option<Self> {
        let limits = png::Limits {
            bytes: MAX_ALLOC as usize,
        };
        let mut decoder = png::Decoder::new_with_limits(stream, limits);
        // 8 bits with alpha, whatever the file has: gray or RGB.
        decoder.set_transformations(
            png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
        );
        Some(Self {
            reader: decoder.read_info().ok()?,
            canvas: Canvas::new(size),
        })
    }
}

impl<R: BufRead + Seek> Iterator for PngFrames<R> {
    type Item = Frame;

    fn next(&mut self) -> Option<Frame> {
        let mut data = vec![0; self.reader.output_buffer_size()?];
        let (part, control) = loop {
            let part = self.reader.next_frame(&mut data).ok()?;
            if let Some(control) = self.reader.info().frame_control {
                break (part, control);
            }
        };
        // An interlaced frame's rows are as far apart as the whole picture's.
        let row = if self.reader.info().interlaced {
            self.reader.output_line_size(self.reader.info().width)?
        } else {
            part.line_size
        };
        let samples = part.color_type.samples();
        let pixels = RgbaImage::from_fn(part.width, part.height, |x, y| {
            let at = y as usize * row + x as usize * samples;
            Rgba(match data[at..at + samples] {
                [gray, a] => [gray, gray, gray, a],
                [r, g, b, a] => [r, g, b, a],
                _ => unreachable!("normalized to gray or RGB, with alpha"),
            })
        });
        let whole = self.canvas.draw(
            &pixels,
            (control.x_offset, control.y_offset),
            control.blend_op == png::BlendOp::Source,
            match control.dispose_op {
                png::DisposeOp::None => Then::Stays,
                png::DisposeOp::Background => Then::Cleared,
                png::DisposeOp::Previous => Then::Undone,
            },
        )?;
        // A part of a second; 0 parts mean hundredths.
        let parts = match control.delay_den {
            0 => 100,
            parts => parts.into(),
        };
        let delay = Delay::from_numer_denom_ms(u32::from(control.delay_num) * 1000, parts);
        Some(Frame::from_parts(whole, 0, 0, delay))
    }
}

/// An animated WebP's frames, each decoded by the `image` crate as a file of
/// its own.
struct WebpFrames<'a, S> {
    source: &'a S,
    /// The next chunk.
    at: u64,
    canvas: Canvas,
}

/// The bytes of "RIFF", the file's size and "WEBP", before the first chunk.
const RIFF_HEADER: u64 = 12;
/// An `ANMF` chunk's fields, before the frame's own chunks.
const ANMF_HEADER: usize = 16;

impl<'a, S: Source> WebpFrames<'a, S> {
    fn new(source: &'a S, size: (u32, u32)) -> Self {
        Self {
            source,
            at: RIFF_HEADER,
            canvas: Canvas::new(size),
        }
    }

    /// The next `ANMF` chunk's data. `None` at the file's end, or for one cut
    /// off.
    fn next_chunk(&mut self) -> Option<Vec<u8>> {
        loop {
            let mut header = [0; 8];
            if read_full(self.source, &mut header, self.at).ok()? < header.len() {
                return None;
            }
            let [name @ .., a, b, c, d] = header;
            let len = u64::from(u32::from_le_bytes([a, b, c, d]));
            let start = self.at + header.len() as u64;
            // Chunks start at even places.
            self.at = start + len.next_multiple_of(2);
            if &name != b"ANMF" {
                continue;
            }
            if start + len > self.source.len() {
                return None;
            }
            let mut data = vec![0; len as usize];
            let n = read_full(self.source, &mut data, start).ok()?;
            return (n == data.len()).then_some(data);
        }
    }
}

impl<S: Source> Iterator for WebpFrames<'_, S> {
    type Item = Frame;

    fn next(&mut self) -> Option<Frame> {
        let data = self.next_chunk()?;
        let (header, image) = data.split_first_chunk::<ANMF_HEADER>()?;
        let number =
            |at: usize| u32::from_le_bytes([header[at], header[at + 1], header[at + 2], 0]);
        let at = (number(0) * 2, number(3) * 2);
        let flags = header[15];
        let part = decode_webp_frame(image, number(6) + 1, number(9) + 1)?;
        let then = if flags & 1 != 0 {
            Then::Cleared
        } else {
            Then::Stays
        };
        let whole = self.canvas.draw(&part, at, flags & 2 != 0, then)?;
        let delay = Delay::from_numer_denom_ms(number(12), 1);
        Some(Frame::from_parts(whole, 0, 0, delay))
    }
}

/// A frame's chunks (`VP8L`, `VP8 `, or `ALPH` and `VP8 `) decoded as a WebP
/// file of their own. `None` when damaged or not of the size its header said.
fn decode_webp_frame(chunks: &[u8], width: u32, height: u32) -> Option<RgbaImage> {
    let mut body = b"WEBP".to_vec();
    if chunks.starts_with(b"ALPH") {
        const HAS_ALPHA: u8 = 0x10;
        body.extend(b"VP8X");
        body.extend(10u32.to_le_bytes());
        body.extend([HAS_ALPHA, 0, 0, 0]);
        body.extend(&(width - 1).to_le_bytes()[..3]);
        body.extend(&(height - 1).to_le_bytes()[..3]);
    }
    body.extend(chunks);
    let mut file = b"RIFF".to_vec();
    file.extend((body.len() as u32).to_le_bytes());
    file.extend(body);
    let decoder = WebPDecoder::new(std::io::Cursor::new(file)).ok()?;
    if decoder.dimensions() != (width, height) {
        return None;
    }
    Some(DynamicImage::from_decoder(decoder).ok()?.into_rgba8())
}

#[cfg(test)]
mod tests {
    use super::super::picture::tests::{SQUARE, encoded, png_chunk};
    use super::super::picture::{PICTURE_SIDE, read_picture};
    use super::*;
    use std::io;

    /// A GIF of one-color frames: the color's red and the delay in ms.
    fn gif(width: u32, height: u32, frames: &[(u8, u32)]) -> Vec<u8> {
        let mut out = Vec::new();
        image::codecs::gif::GifEncoder::new(&mut out)
            .encode_frames(frames.iter().map(|&(red, ms)| {
                let pixels = RgbaImage::from_pixel(width, height, Rgba([red, 20, 30, 255]));
                Frame::from_parts(pixels, 0, 0, Delay::from_numer_denom_ms(ms, 1))
            }))
            .unwrap();
        out
    }

    /// The red and the delay in ms of the first `count` frames played.
    fn played<S: Source>(source: &S, count: usize) -> Vec<(u8, u128)> {
        let mut seen = Vec::new();
        play(source, PICTURE_SIDE, |frame| {
            let pixel = frame.buffer().get_pixel(0, 0).0;
            assert_eq!((pixel[0], pixel[1], pixel[3]), (30, 20, 255), "BGRA");
            seen.push((pixel[2], Duration::from(frame.delay()).as_millis()));
            seen.len() < count
        });
        seen
    }

    #[test]
    fn a_gif_plays_over_and_over() {
        let gif = gif(3, 2, &[(10, 50), (20, 70), (30, 2000)]);
        assert_eq!(
            played(&gif, 5),
            [(10, 50), (20, 70), (30, 2000), (10, 50), (20, 70)]
        );
    }

    #[test]
    fn frames_without_a_time_show_for_a_tenth_of_a_second() {
        let gif = gif(3, 2, &[(10, 0), (20, 10), (30, 20)]);
        assert_eq!(played(&gif, 3), [(10, 100), (20, 100), (30, 20)]);
    }

    #[test]
    fn only_an_animation_plays() {
        for still in [
            gif(3, 2, &[(10, 50)]),
            encoded(ImageFormat::Png, 3, 2),
            encoded(ImageFormat::WebP, 3, 2),
            encoded(ImageFormat::Jpeg, 3, 2),
            whole_webp(&[(10, 50)]),
            apng(3, 2, None, &[(10, 50)]),
            SQUARE.as_bytes().to_vec(),
            b"GIF89a".to_vec(),
            Vec::new(),
        ] {
            assert_eq!(played(&still, 9), []);
        }
    }

    #[test]
    fn a_large_animation_is_cut_like_its_first_frame() {
        let gif = gif(40, 10, &[(10, 50), (20, 50)]);
        let first = read_picture(&gif, 20, 1.0).unwrap();
        assert_eq!((first.width, first.height), (40, 10));
        play(&gif, 20, |frame| {
            assert_eq!(frame.buffer().dimensions(), (20, 5));
            assert_eq!(
                frame.buffer().dimensions(),
                first.frame.buffer().dimensions()
            );
            false
        });
    }

    #[test]
    fn a_huge_animation_does_not_play() {
        let mut gif = gif(3, 2, &[(10, 50), (20, 50)]);
        gif[6..10].copy_from_slice(&[0x20, 0x4E, 0x20, 0x4E]); // 20000x20000
        assert_eq!(played(&gif, 9), []);
    }

    #[test]
    fn a_cut_off_animation_plays_the_frames_it_has() {
        let whole = gif(3, 2, &[(10, 50), (20, 50), (30, 50)]);
        let two = gif(3, 2, &[(10, 50), (20, 50)]);
        // Into the third frame's header (the end marker is one byte).
        let cut = whole[..two.len() + 4].to_vec();
        assert_eq!(played(&cut, 4), [(10, 50), (20, 50), (10, 50), (20, 50)]);
    }

    #[test]
    fn an_animation_written_over_with_another_size_stops() {
        /// The first file until it is told to be the second.
        struct Changing([Vec<u8>; 2], std::cell::Cell<usize>);
        impl Source for Changing {
            fn len(&self) -> u64 {
                self.0[self.1.get()].len() as u64
            }
            fn current_len(&self) -> io::Result<u64> {
                Ok(self.len())
            }
            fn read_at(&self, buf: &mut [u8], at: u64) -> io::Result<usize> {
                self.0[self.1.get()].read_at(buf, at)
            }
        }
        let frames = [(10, 50), (20, 50)];
        let files = [gif(3, 2, &frames), gif(4, 2, &frames)];
        let source = Changing(files, Default::default());
        let mut seen = 0;
        play(&source, PICTURE_SIDE, |frame| {
            assert_eq!(frame.buffer().dimensions(), (3, 2));
            seen += 1;
            source.1.set(1);
            seen < 9
        });
        assert_eq!(seen, 2);
    }

    /// A WebP chunk: name, length, data, padded to an even length.
    fn webp_chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
        out.extend(name);
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        out.resize(out.len().next_multiple_of(2), 0);
    }

    fn webp_file(chunks: &[u8]) -> Vec<u8> {
        let mut file = b"RIFF".to_vec();
        file.extend((chunks.len() as u32 + 4).to_le_bytes());
        file.extend(b"WEBP");
        file.extend(chunks);
        file
    }

    fn u24(n: u32) -> [u8; 3] {
        let [a, b, c, _] = n.to_le_bytes();
        [a, b, c]
    }

    const CLEARS: u8 = 1;
    const REPLACES: u8 = 2;

    /// A frame of one color at (`x`, 0), `size` large.
    struct Part {
        x: u32,
        size: (u32, u32),
        color: [u8; 4],
        ms: u32,
        flags: u8,
    }

    fn webp(width: u32, height: u32, parts: &[Part]) -> Vec<u8> {
        let mut chunks = Vec::new();
        let mut info = vec![0x12, 0, 0, 0]; // an animation, with alpha
        info.extend(u24(width - 1));
        info.extend(u24(height - 1));
        webp_chunk(&mut chunks, b"VP8X", &info);
        // An opaque white background (which viewers ignore), played once.
        webp_chunk(&mut chunks, b"ANIM", &[255, 255, 255, 255, 1, 0]);
        for part in parts {
            let mut data = Vec::new();
            data.extend(u24(part.x / 2));
            data.extend(u24(0));
            data.extend(u24(part.size.0 - 1));
            data.extend(u24(part.size.1 - 1));
            data.extend(u24(part.ms));
            data.push(part.flags);
            let mut still = io::Cursor::new(Vec::new());
            RgbaImage::from_pixel(part.size.0, part.size.1, Rgba(part.color))
                .write_to(&mut still, ImageFormat::WebP)
                .unwrap();
            data.extend(&still.into_inner()[RIFF_HEADER as usize..]);
            webp_chunk(&mut chunks, b"ANMF", &data);
        }
        webp_file(&chunks)
    }

    /// Whole 4x2 frames: the color's red and the delay in ms.
    fn whole_webp(frames: &[(u8, u32)]) -> Vec<u8> {
        let parts: Vec<_> = frames
            .iter()
            .map(|&(red, ms)| Part {
                x: 0,
                size: (4, 2),
                color: [red, 20, 30, 255],
                ms,
                flags: 0,
            })
            .collect();
        webp(4, 2, &parts)
    }

    /// A frame of an animated PNG: `data` is its rows, each after a filter
    /// byte.
    struct PngPart {
        x: u32,
        size: (u32, u32),
        data: Vec<u8>,
        delay: (u16, u16),
        /// `dispose_op`: 0 stays, 1 cleared, 2 undone.
        then: u8,
        /// `blend_op`: 0 replaces, 1 over.
        over: u8,
    }

    /// `kind`: the header's bit depth, color type, compression, filter and
    /// interlace. `thumbnail`: a first picture's rows, not in the animation.
    fn png_file(
        size: (u32, u32),
        kind: [u8; 5],
        thumbnail: Option<Vec<u8>>,
        parts: &[PngPart],
    ) -> Vec<u8> {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut header = size.0.to_be_bytes().to_vec();
        header.extend(size.1.to_be_bytes());
        header.extend(kind);
        png_chunk(&mut png, b"IHDR", &header);
        let mut control = (parts.len() as u32).to_be_bytes().to_vec();
        control.extend(1u32.to_be_bytes()); // played once
        png_chunk(&mut png, b"acTL", &control);
        let packed = |rows: &[u8]| {
            let mut zlib = flate2::write::ZlibEncoder::new(Vec::new(), Default::default());
            io::Write::write_all(&mut zlib, rows).unwrap();
            zlib.finish().unwrap()
        };
        let still = thumbnail.is_some();
        if let Some(rows) = thumbnail {
            png_chunk(&mut png, b"IDAT", &packed(&rows));
        }
        let mut sequence = 0u32..;
        for (ix, part) in parts.iter().enumerate() {
            let mut frame = Vec::new();
            for number in [
                sequence.next().unwrap(),
                part.size.0,
                part.size.1,
                part.x,
                0,
            ] {
                frame.extend(number.to_be_bytes());
            }
            frame.extend(part.delay.0.to_be_bytes());
            frame.extend(part.delay.1.to_be_bytes());
            frame.extend([part.then, part.over]);
            png_chunk(&mut png, b"fcTL", &frame);
            if ix == 0 && !still {
                png_chunk(&mut png, b"IDAT", &packed(&part.data));
            } else {
                let mut data = sequence.next().unwrap().to_be_bytes().to_vec();
                data.extend(packed(&part.data));
                png_chunk(&mut png, b"fdAT", &data);
            }
        }
        png_chunk(&mut png, b"IEND", &[]);
        png
    }

    const RGBA8: [u8; 5] = [8, 6, 0, 0, 0];

    /// Unfiltered rows of one color, given as a pixel's bytes.
    fn rows_of(pixel: &[u8], (width, height): (u32, u32)) -> Vec<u8> {
        let mut row = vec![0];
        row.extend(pixel.repeat(width as usize));
        row.repeat(height as usize)
    }

    /// Whole frames in one color: its red and the delay in ms.
    fn apng(width: u32, height: u32, thumbnail: Option<u8>, frames: &[(u8, u16)]) -> Vec<u8> {
        let size = (width, height);
        let rows = |red| rows_of(&[red, 20, 30, 255], size);
        let parts: Vec<_> = frames
            .iter()
            .map(|&(red, ms)| PngPart {
                x: 0,
                size,
                data: rows(red),
                delay: (ms, 1000),
                then: 0,
                over: 0,
            })
            .collect();
        png_file(size, RGBA8, thumbnail.map(rows), &parts)
    }

    #[test]
    fn a_webp_plays_over_and_over() {
        let webp = whole_webp(&[(10, 50), (20, 0), (30, 2000)]);
        assert_eq!(read_picture(&webp, 16, 1.0).unwrap().format, "WebP");
        assert_eq!(
            played(&webp, 4),
            [(10, 50), (20, 100), (30, 2000), (10, 50)]
        );
    }

    #[test]
    fn an_animated_png_plays_over_and_over() {
        let png = apng(3, 2, None, &[(10, 50), (20, 0), (30, 2000)]);
        assert_eq!(read_picture(&png, 16, 1.0).unwrap().format, "PNG");
        assert_eq!(played(&png, 4), [(10, 50), (20, 100), (30, 2000), (10, 50)]);
    }

    #[test]
    fn a_pngs_thumbnail_is_no_frame() {
        let png = apng(3, 2, Some(99), &[(10, 50), (20, 50)]);
        assert_eq!(played(&png, 3), [(10, 50), (20, 50), (10, 50)]);
    }

    #[test]
    fn a_damaged_webp_or_png_plays_the_frames_it_has() {
        let frames = [(10, 50), (20, 50), (30, 50)];
        let twice = [(10, 50), (20, 50), (10, 50), (20, 50)];
        let webp = whole_webp(&frames);
        for cut in [1, 20, webp.len() - whole_webp(&frames[..2]).len() - 4] {
            assert_eq!(
                played(&webp[..webp.len() - cut].to_vec(), 4),
                twice,
                "{cut}"
            );
        }
        let png = apng(3, 2, None, &[(10, 50), (20, 50), (30, 50)]);
        // Into the third frame's data, past the end chunk and its check sum.
        assert_eq!(played(&png[..png.len() - 24].to_vec(), 4), twice);
    }

    /// The pixels of each frame of one round, left to right in the top row.
    fn rows(file: &Vec<u8>) -> Vec<Vec<[u8; 4]>> {
        let animation = Animation::open(file).unwrap();
        let top = |frame: Frame| {
            let image = frame.into_buffer();
            (0..image.width())
                .map(|x| image.get_pixel(x, 0).0)
                .collect()
        };
        animation.map(top).collect()
    }

    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    const NONE: [u8; 4] = [0; 4];

    #[test]
    fn png_frames_are_put_together() {
        let part = |x, width, color: [u8; 4], then, over| PngPart {
            x,
            size: (width, 2),
            data: rows_of(&color, (width, 2)),
            delay: (5, 0),
            then,
            over,
        };
        let png = png_file(
            (4, 2),
            RGBA8,
            None,
            &[
                part(0, 4, RED, 0, 0),
                part(1, 2, BLUE, 1, 0),  // cleared before the next
                part(0, 2, GREEN, 2, 0), // undone, to what was cleared
                part(3, 1, GREEN, 0, 0),
                part(0, 2, NONE, 0, 1), // drawn over: changes nothing
                part(0, 2, NONE, 0, 0),
            ],
        );
        assert_eq!(
            rows(&png),
            [
                [RED, RED, RED, RED],
                [RED, BLUE, BLUE, RED],
                [GREEN, GREEN, NONE, RED],
                [RED, NONE, NONE, GREEN],
                [RED, NONE, NONE, GREEN],
                [NONE, NONE, NONE, GREEN],
            ]
        );
        let first = Animation::open(&png).unwrap().next().unwrap();
        let delay = Duration::from(first.delay());
        assert_eq!(delay.as_millis(), 50, "5 parts of 0 are hundredths");
    }

    #[test]
    fn every_kind_of_png_plays() {
        let gray = |level| [level, level, level, 255];
        for (kind, pixel, shown) in [
            ([8, 0, 0, 0, 0], &[7][..], gray(7)),
            ([16, 0, 0, 0, 0], &[7, 7], gray(7)),
            ([8, 4, 0, 0, 0], &[7, 128], [7, 7, 7, 128]),
            ([8, 2, 0, 0, 0], &[1, 2, 3], [1, 2, 3, 255]),
            ([16, 2, 0, 0, 0], &[1, 1, 2, 2, 3, 3], [1, 2, 3, 255]),
        ] {
            let part = || PngPart {
                x: 0,
                size: (2, 1),
                data: rows_of(pixel, (2, 1)),
                delay: (50, 1000),
                then: 0,
                over: 0,
            };
            let png = png_file((2, 1), kind, None, &[part(), part()]);
            assert_eq!(rows(&png), [[shown; 2]; 2], "{kind:?}");
        }
    }

    #[test]
    fn a_small_interlaced_png_frame_keeps_its_rows() {
        let interlaced = [8, 6, 0, 0, 1];
        // Passes of a 2x2 frame: its first pixel, the second, the second row.
        let small: Vec<u8> = [(1, 1), (1, 1), (2, 1)]
            .iter()
            .flat_map(|&size| rows_of(&BLUE, size))
            .collect();
        let part = |x| PngPart {
            x,
            size: (2, 2),
            data: small.clone(),
            delay: (50, 1000),
            then: 0,
            over: 0,
        };
        // The whole picture: passes 1, 4, 6 and 7 (the others are empty).
        let whole: Vec<u8> = [(1, 1), (1, 1), (2, 1), (4, 1)]
            .iter()
            .flat_map(|&size| rows_of(&RED, size))
            .collect();
        let first = PngPart {
            size: (4, 2),
            data: whole,
            ..part(0)
        };
        let png = png_file((4, 2), interlaced, None, &[first, part(2)]);
        let last = Animation::open(&png).unwrap().last().unwrap().into_buffer();
        for y in 0..2 {
            let row: Vec<_> = (0..4).map(|x| last.get_pixel(x, y).0).collect();
            assert_eq!(row, [RED, RED, BLUE, BLUE], "row {y}");
        }
    }

    #[test]
    fn webp_frames_are_put_together() {
        let part = |x, width, color, flags| Part {
            x,
            size: (width, 2),
            color,
            ms: 50,
            flags,
        };
        let webp = webp(
            6,
            2,
            &[
                part(0, 4, RED, 0),
                part(2, 2, BLUE, CLEARS), // cleared before the next
                part(4, 2, BLUE, 0),
                part(0, 2, NONE, 0), // drawn over: changes nothing
                part(0, 2, NONE, REPLACES),
            ],
        );
        assert_eq!(
            rows(&webp),
            [
                [RED, RED, RED, RED, NONE, NONE],
                [RED, RED, BLUE, BLUE, NONE, NONE],
                [RED, RED, NONE, NONE, BLUE, BLUE],
                [RED, RED, NONE, NONE, BLUE, BLUE],
                [NONE, NONE, NONE, NONE, BLUE, BLUE],
            ]
        );
    }

    #[test]
    fn a_webp_frame_that_does_not_fit_ends_the_animation() {
        let whole = || Part {
            x: 0,
            size: (4, 2),
            color: [10, 20, 30, 255],
            ms: 50,
            flags: 0,
        };
        let outside = Part { x: 2, ..whole() };
        assert_eq!(rows(&webp(4, 2, &[whole(), outside, whole()])).len(), 1);
        // A header that says 3x2 over a picture of 4x2.
        let mut lies = webp(4, 2, &[whole(), whole()]);
        let first = lies.windows(4).position(|w| w == b"ANMF").unwrap();
        lies[first + 8 + 6] = 2;
        assert_eq!(rows(&lies).len(), 0);
    }

    #[test]
    fn a_lossy_webp_frame_with_alpha_decodes() {
        // 2x2, red at half alpha, from libwebp: an ALPH and a VP8 chunk.
        const RED: [u8; 70] = [
            0x41, 0x4C, 0x50, 0x48, 0x05, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x80, 0x80, 0x00,
            0x56, 0x50, 0x38, 0x20, 0x30, 0x00, 0x00, 0x00, 0xD0, 0x01, 0x00, 0x9D, 0x01, 0x2A,
            0x02, 0x00, 0x02, 0x00, 0x01, 0x40, 0x26, 0x25, 0xA0, 0x02, 0x74, 0xBA, 0x01, 0xF8,
            0x00, 0x03, 0xB0, 0x00, 0xFE, 0xF2, 0xEB, 0x7F, 0xFC, 0xD8, 0x15, 0xCD, 0x73, 0xEF,
            0xF7, 0xFF, 0xD2, 0xE0, 0xFD, 0x2E, 0x0F, 0xD2, 0xE0, 0xFF, 0xD2, 0x90, 0x00, 0x00,
        ];
        let image = decode_webp_frame(&RED, 2, 2).unwrap();
        for Rgba([r, g, b, a]) in image.pixels() {
            assert!(*r > 240 && *g < 15 && *b < 15, "{r} {g} {b}");
            assert_eq!(*a, 128);
        }
        assert!(decode_webp_frame(&RED[..20], 2, 2).is_none(), "damaged");
    }

    #[test]
    fn an_animation_is_turned_upright_like_its_first_frame() {
        let mut png = apng(4, 2, None, &[(10, 50), (20, 50)]);
        // An eXIf chunk saying "rotate 90 degrees", after the header.
        let mut exif = b"II*\0\x08\0\0\0\x01\0".to_vec();
        exif.extend([0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0]);
        let mut chunk = Vec::new();
        png_chunk(&mut chunk, b"eXIf", &exif);
        let after_header = 8 + 12 + 13;
        png.splice(after_header..after_header, chunk);
        let first = read_picture(&png, 16, 1.0).unwrap();
        assert_eq!((first.width, first.height), (2, 4));
        play(&png, 16, |frame| {
            assert_eq!(frame.buffer().dimensions(), (2, 4));
            false
        });
        assert_eq!(played(&png, 2), [(10, 50), (20, 50)]);
    }
}
