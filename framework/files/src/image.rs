//! Measures images while they are sent. It reads only the start and never the pixels, so a small file
//! that claims to be huge costs nothing.

use std::io::Cursor;

use bytes::{Bytes, BytesMut};
use ecomminux_kernel::file::FileType;

/// How much of an image is kept to look for its size. A JPEG can have large hidden data before it.
const START: usize = 1024 * 1024;

/// In pixels. JPEG, GIF and WebP cannot have more. A longer side means that the file is damaged.
const LONGEST_SIDE: i32 = 65_535;

/// The start of an image.
pub(crate) struct ImageStart {
    file_type: FileType,
    bytes: BytesMut,
}

impl ImageStart {
    /// `None` if this is not an image.
    pub(crate) fn new(file_type: FileType) -> Option<Self> {
        let is_image = matches!(
            file_type,
            FileType::Jpeg | FileType::Png | FileType::Gif | FileType::WebP | FileType::Avif
        );
        is_image.then(|| Self {
            file_type,
            bytes: BytesMut::new(),
        })
    }

    pub(crate) fn add(&mut self, bytes: &Bytes) {
        let room = START - self.bytes.len();
        self.bytes
            .extend_from_slice(&bytes[..bytes.len().min(room)]);
    }

    /// Width and height as a browser shows the image, or `None` if they cannot be read.
    pub(crate) fn size(&self) -> Option<(i32, i32)> {
        let size = imagesize::blob_size(&self.bytes).ok()?;
        let side = |pixels: usize| {
            let pixels = i32::try_from(pixels).ok()?;
            (1..=LONGEST_SIDE).contains(&pixels).then_some(pixels)
        };
        let (width, height) = (side(size.width)?, side(size.height)?);
        if self.is_on_its_side() {
            return Some((height, width));
        }
        Some((width, height))
    }

    /// Has the camera noted that the image must be turned by 90 degrees? Browsers do that for JPEG and
    /// PNG, but not for WebP. For AVIF, the size is already right.
    fn is_on_its_side(&self) -> bool {
        if !matches!(self.file_type, FileType::Jpeg | FileType::Png) {
            return false;
        }
        let notes = exif::Reader::new().read_from_container(&mut Cursor::new(&self.bytes));
        let Ok(notes) = notes else { return false };
        let turn = notes.get_field(exif::Tag::Orientation, exif::In::PRIMARY);
        let turn = turn.and_then(|field| field.value.get_uint(0));
        turn.is_some_and(|turn| (5..=8).contains(&turn))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

    use ecomminux_kernel::access::Permission;
    use ecomminux_kernel::file::{FileKind, MB};

    use super::*;

    const EDIT: Permission = Permission::new("shop.edit", "Edit");
    const IMAGES: &[FileType] = &[
        FileType::Jpeg,
        FileType::Png,
        FileType::Gif,
        FileType::WebP,
        FileType::Avif,
    ];
    const ANY: FileKind = FileKind::new("shop.image", &EDIT, IMAGES, MB);

    fn read(name: &str) -> Vec<u8> {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/images");
        std::fs::read(format!("{folder}/{name}")).unwrap()
    }

    /// Sends it in pieces, as a client does.
    fn size(bytes: &[u8]) -> Option<(i32, i32)> {
        let start = &bytes[..bytes.len().min(FileType::START)];
        let mut image = ImageStart::new(ANY.accepts(start).unwrap()).unwrap();
        for piece in bytes.chunks(1000) {
            image.add(&Bytes::copy_from_slice(piece));
        }
        assert!(image.bytes.len() <= START);
        image.size()
    }

    /// The sizes are those that Chrome gives for the same files.
    #[test]
    fn an_image_has_the_size_that_a_browser_shows() {
        for (name, expected) in [
            ("plain.jpg", (60, 40)),
            ("plain.png", (60, 40)),
            ("plain.webp", (60, 40)),
            ("plain.avif", (60, 40)),
            ("plain.gif", (60, 40)),
            ("progressive.jpg", (60, 40)),
            ("moving.gif", (60, 40)),
            ("moving.webp", (60, 40)),
            ("upside_down.jpg", (60, 40)),
            ("turned.jpg", (40, 60)),
            ("turned.png", (40, 60)),
            ("turned.avif", (40, 60)),
            // Browsers do not turn this one.
            ("turned.webp", (60, 40)),
        ] {
            assert_eq!(size(&read(name)), Some(expected), "{name}");
        }
    }

    #[test]
    fn an_image_can_have_much_hidden_data() {
        let image = read("turned.jpg");
        let with_hidden = |parts: usize| {
            // One part has 65,535 bytes at most, and 2 of them say how many.
            let part = [&[0xFF, 0xEB, 0xFF, 0xFF][..], &[7; 65_533]].concat();
            [&image[..2], &part.repeat(parts), &image[2..]].concat()
        };
        assert_eq!(size(&with_hidden(10)), Some((40, 60)));
        // More than we keep.
        assert_eq!(size(&with_hidden(17)), None);
    }

    #[test]
    fn a_damaged_image_has_no_size() {
        for name in [
            "plain.jpg",
            "plain.png",
            "plain.webp",
            "plain.avif",
            "plain.gif",
        ] {
            let image = read(name);
            for length in 32..image.len() {
                let size = size(&image[..length]);
                assert!(size.is_none_or(|size| size == (60, 40)), "{name} {length}");
            }
        }
        let mut png = read("plain.png");
        // The width is in the bytes 16 to 19.
        png[16..20].copy_from_slice(&65_535_u32.to_be_bytes());
        assert_eq!(size(&png), Some((65_535, 40)));
        for wrong in [0, 65_536, u32::MAX] {
            png[16..20].copy_from_slice(&wrong.to_be_bytes());
            assert_eq!(size(&png), None);
        }
        assert!(ImageStart::new(FileType::Pdf).is_none());
    }
}
