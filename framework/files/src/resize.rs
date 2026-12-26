//! Makes smaller copies of an image, from bytes to bytes. The images come from strangers, so they are
//! only read with code in Rust, and never opened if they would need too much memory.

use std::io::Cursor;

use bytes::Bytes;
use ecomminux_kernel::file::FileType;
use fast_image_resize::{FilterType, MulDiv, ResizeAlg, ResizeOptions, Resizer};
use image::codecs::gif::GifDecoder;
use image::codecs::jpeg::JpegDecoder;
use image::codecs::png::PngDecoder;
use image::codecs::webp::WebPDecoder;
use image::metadata::Orientation;
use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageError, Limits};
use moxcms::{ColorProfile, DataColorSpace, Layout, TransformOptions};

/// The most memory for reading one image, in bytes. A photo with 96 megapixels needs this much.
const MOST_MEMORY: u64 = 480_000_000;

/// In pixels. WebP cannot have more.
const LONGEST_SIDE: u32 = 16_383;

/// 0 to 100. A shopper sees no difference to the original, and the file is small.
const QUALITY: f32 = 80.0;

pub(crate) struct Smaller {
    pub(crate) width: u32,
    pub(crate) bytes: Bytes,
}

/// Why an image has no copies. The original is still shown.
#[derive(Debug, thiserror::Error)]
pub(crate) enum NoCopies {
    #[error("copies of this type are not made")]
    Type,
    #[error("it moves")]
    Moves,
    #[error("it needs too much memory")]
    TooLarge,
    #[error("it is damaged: {0}")]
    Damaged(#[from] ImageError),
    #[error("a copy cannot be written: {0}")]
    Failed(String),
}

/// The pixels, and what is needed to show them right.
struct Opened {
    image: DynamicImage,
    turn: Orientation,
    colours: Option<Vec<u8>>,
}

/// Copies with these widths, as far as they are smaller than the image, and one with its own width if
/// that is not more than the largest of them. From small to large.
pub(crate) fn make_copies(bytes: &[u8], widths: &[u32]) -> Result<Vec<Smaller>, NoCopies> {
    let mut opened = open(bytes)?;
    weigh_colours(&mut opened.image)?;
    let is_on_its_side = matches!(
        opened.turn,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    );
    let (mut width, mut height) = (opened.image.width(), opened.image.height());
    if is_on_its_side {
        (width, height) = (height, width);
    }
    let mut sizes = Vec::new();
    for wanted in widths.iter().copied().filter(|wanted| *wanted < width) {
        sizes.push((wanted, height_for(wanted, width, height)));
    }
    if widths.iter().any(|wanted| *wanted >= width) {
        sizes.push((width, height));
    }
    sizes.retain(|(_, height)| *height <= LONGEST_SIDE);
    let mut copies = Vec::new();
    for (width, height) in sizes {
        // The small image is turned, and not the large one, which would need the memory twice.
        let before_turn = match is_on_its_side {
            true => (height, width),
            false => (width, height),
        };
        let mut small = shrink(&opened.image, before_turn)?;
        small.apply_orientation(opened.turn);
        let bytes = write(small, opened.colours.as_deref())?;
        copies.push(Smaller { width, bytes });
    }
    Ok(copies)
}

/// The height that keeps the shape, and at least 1.
fn height_for(wanted: u32, width: u32, height: u32) -> u32 {
    let (wanted, width, height) = (u64::from(wanted), u64::from(width), u64::from(height));
    let exact = (wanted * height + width / 2) / width;
    u32::try_from(exact).unwrap_or(u32::MAX).max(1)
}

fn open(bytes: &[u8]) -> Result<Opened, NoCopies> {
    let from = Cursor::new(bytes);
    match FileType::of(bytes) {
        FileType::Jpeg => {
            let decoder = JpegDecoder::new(from)?;
            check_memory(&decoder, if is_progressive(bytes) { 12 } else { 5 })?;
            read(decoder, true)
        }
        FileType::Png => {
            let decoder = PngDecoder::with_limits(from, limits())?;
            if decoder.is_apng()? {
                return Err(NoCopies::Moves);
            }
            let color = decoder.color_type();
            let bytes = u64::from(color.bytes_per_pixel());
            let is_solid = !color.has_alpha();
            check_memory(
                &decoder,
                if is_solid {
                    bytes * 3 / 2 + 1
                } else {
                    bytes * 2
                },
            )?;
            read(decoder, true)
        }
        FileType::WebP => {
            let decoder = WebPDecoder::new(from)?;
            if decoder.has_animation() {
                return Err(NoCopies::Moves);
            }
            let is_solid = !decoder.color_type().has_alpha();
            check_memory(&decoder, if is_solid { 8 } else { 15 })?;
            // Browsers do not turn WebP images.
            read(decoder, false)
        }
        FileType::Gif => {
            let mut decoder = GifDecoder::new(from)?;
            check_memory(&decoder, 13)?;
            decoder.set_limits(limits())?;
            let mut frames = decoder.into_frames();
            let Some(first) = frames.next() else {
                return Err(NoCopies::Type);
            };
            let first = first?;
            if frames.next().is_some() {
                return Err(NoCopies::Moves);
            }
            Ok(Opened {
                image: DynamicImage::ImageRgba8(first.into_buffer()),
                turn: Orientation::NoTransforms,
                colours: None,
            })
        }
        _ => Err(NoCopies::Type),
    }
}

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_alloc = Some(MOST_MEMORY);
    limits
}

/// Looks only at the size that the file claims. `for_each_pixel` is how many bytes reading it needs, as
/// measured for each type.
fn check_memory(decoder: &impl ImageDecoder, for_each_pixel: u64) -> Result<(), NoCopies> {
    let (width, height) = decoder.dimensions();
    let pixels = u64::from(width) * u64::from(height);
    if pixels.saturating_mul(for_each_pixel) > MOST_MEMORY {
        return Err(NoCopies::TooLarge);
    }
    Ok(())
}

/// Does a JPEG appear step by step? Then all its steps are in memory at once.
fn is_progressive(jpeg: &[u8]) -> bool {
    let mut rest = jpeg.get(2..).unwrap_or_default();
    // Each part has a marker of 2 bytes, and then its length in 2 bytes, which count too.
    while let [0xFF, marker, high, low, ..] = *rest {
        match marker {
            // An empty byte before the marker.
            0xFF => rest = &rest[1..],
            0xC0 | 0xC1 => return false,
            0xC2..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => return true,
            _ => {
                let length = usize::from(u16::from_be_bytes([high, low]));
                rest = rest.get(2 + length..).unwrap_or_default();
            }
        }
    }
    true
}

fn read(mut decoder: impl ImageDecoder, can_turn: bool) -> Result<Opened, NoCopies> {
    decoder.set_limits(limits())?;
    let turn = match can_turn {
        // A damaged note does not matter for browsers either.
        true => decoder.orientation().unwrap_or(Orientation::NoTransforms),
        false => Orientation::NoTransforms,
    };
    let colours = decoder.icc_profile().unwrap_or(None);
    let image = DynamicImage::from_decoder(decoder)?;
    Ok(Opened {
        image,
        turn,
        colours,
    })
}

/// The colours count as much as they can be seen, so that hidden ones do not appear at the edges.
fn weigh_colours(image: &mut DynamicImage) -> Result<(), NoCopies> {
    if image.color().has_alpha() {
        let done = MulDiv::new().multiply_alpha_inplace(image);
        done.map_err(|error| NoCopies::Failed(error.to_string()))?;
    }
    Ok(())
}

/// `image` has weighted colours, and the result does not.
fn shrink(image: &DynamicImage, (width, height): (u32, u32)) -> Result<DynamicImage, NoCopies> {
    let failed = |error: &dyn std::fmt::Display| NoCopies::Failed(error.to_string());
    let mut small;
    if (width, height) == (image.width(), image.height()) {
        small = image.clone();
    } else {
        small = DynamicImage::new(width, height, image.color());
        let options = ResizeOptions::new()
            .resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3))
            .use_alpha(false);
        Resizer::new()
            .resize(image, &mut small, &options)
            .map_err(|error| failed(&error))?;
    }
    if small.color().has_alpha() {
        MulDiv::new()
            .divide_alpha_inplace(&mut small)
            .map_err(|error| failed(&error))?;
    }
    Ok(small)
}

/// Writes only pixels, so no hidden data of the original can get into the copy.
fn write(image: DynamicImage, colours: Option<&[u8]>) -> Result<Bytes, NoCopies> {
    let (width, height) = (image.width(), image.height());
    let (mut pixels, layout, to) = if image.color().has_alpha() {
        let pixels = image.into_rgba8().into_raw();
        (pixels, Layout::Rgba, webp::PixelLayout::Rgba)
    } else {
        let pixels = image.into_rgb8().into_raw();
        (pixels, Layout::Rgb, webp::PixelLayout::Rgb)
    };
    if let Some(changed) = colours.and_then(|colours| for_screens(&pixels, layout, colours)) {
        pixels = changed;
    }
    let encoder = webp::Encoder::new(&pixels, to, width, height);
    let written = encoder
        .encode_simple(false, QUALITY)
        .map_err(|error| NoCopies::Failed(format!("{error:?}")))?;
    Ok(Bytes::copy_from_slice(&written))
}

/// The pixels with the colours that every screen understands (sRGB). `None` if the profile is damaged or
/// not for pixels with red, green and blue. Browsers ignore it then too.
fn for_screens(pixels: &[u8], layout: Layout, colours: &[u8]) -> Option<Vec<u8>> {
    let from = ColorProfile::new_from_slice(colours).ok()?;
    if from.color_space != DataColorSpace::Rgb {
        return None;
    }
    let to = ColorProfile::new_srgb();
    let change = from
        .create_transform_8bit(layout, &to, layout, TransformOptions::default())
        .ok()?;
    let mut changed = vec![0; pixels.len()];
    change.transform(pixels, &mut changed).ok()?;
    Some(changed)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

    use image::codecs::png::PngEncoder;
    use image::{ExtendedColorType, ImageEncoder, Rgb, RgbImage, Rgba, RgbaImage};

    use super::*;

    const WIDTHS: [u32; 4] = [320, 640, 1280, 1920];
    const DARK: bool = true;
    const LIGHT: bool = false;

    fn read(name: &str) -> Vec<u8> {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/images");
        std::fs::read(format!("{folder}/{name}")).unwrap()
    }

    fn pixels(copy: &Smaller) -> DynamicImage {
        assert_eq!(FileType::of(&copy.bytes), FileType::WebP);
        let decoder = WebPDecoder::new(Cursor::new(&copy.bytes)).unwrap();
        let image = DynamicImage::from_decoder(decoder).unwrap();
        assert_eq!(image.width(), copy.width);
        image
    }

    /// WebP changes colours a little.
    fn is_near(found: &[u8], expected: &[u8]) -> bool {
        let far = found.iter().zip(expected).map(|(a, b)| a.abs_diff(*b));
        found.len() == expected.len() && far.max().unwrap() <= 6
    }

    fn png(image: &DynamicImage, colours: Option<Vec<u8>>) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = PngEncoder::new(&mut bytes);
        if let Some(colours) = colours {
            encoder.set_icc_profile(colours).unwrap();
        }
        let (width, height) = (image.width(), image.height());
        let color = ExtendedColorType::from(image.color());
        encoder
            .write_image(image.as_bytes(), width, height, color)
            .unwrap();
        bytes
    }

    /// All images become lighter from the top to the bottom, before they are turned.
    #[test]
    fn a_copy_looks_like_the_image_in_a_browser() {
        for (name, size, top_left, bottom_right) in [
            ("plain.jpg", (60, 40), DARK, LIGHT),
            ("plain.png", (60, 40), DARK, LIGHT),
            ("plain.webp", (60, 40), DARK, LIGHT),
            ("plain.gif", (60, 40), DARK, LIGHT),
            ("progressive.jpg", (60, 40), DARK, LIGHT),
            ("cmyk.jpg", (60, 40), DARK, LIGHT),
            ("with_place.jpg", (60, 40), DARK, LIGHT),
            ("upside_down.jpg", (60, 40), LIGHT, DARK),
            // The top is now on the right.
            ("turned.jpg", (40, 60), LIGHT, DARK),
            ("turned.png", (40, 60), LIGHT, DARK),
            // Browsers do not turn this one.
            ("turned.webp", (60, 40), DARK, LIGHT),
        ] {
            for (widths, size) in [(&WIDTHS[..], size), (&[20, 30], (20, size.1 * 20 / size.0))] {
                let copies = make_copies(&read(name), widths).unwrap();
                let image = pixels(&copies[0]).into_rgb8();
                assert_eq!(image.dimensions(), size, "{name}");
                let (right, bottom) = (size.0 - 3, size.1 - 3);
                for (at, expected) in [
                    ((2, 2), top_left),
                    ((right, bottom), bottom_right),
                    // The other corners, which are only right if the image is not on its other side.
                    (
                        if size.0 > size.1 {
                            (right, 2)
                        } else {
                            (2, bottom)
                        },
                        top_left,
                    ),
                ] {
                    let found = image.get_pixel(at.0, at.1).0;
                    let right = found
                        .iter()
                        .all(|c| if expected { *c < 80 } else { *c > 170 });
                    assert!(right, "{name} {at:?} {found:?}");
                }
            }
        }
    }

    #[test]
    fn copies_are_smaller_than_the_image() {
        let widths = |width, height| {
            let image = DynamicImage::new(width, height, image::ColorType::L8);
            let copies = make_copies(&png(&image, None), &WIDTHS).unwrap();
            let size = |copy| (pixels(copy).width(), pixels(copy).height());
            copies.iter().map(size).collect::<Vec<_>>()
        };
        assert_eq!(widths(1, 1), [(1, 1)]);
        assert_eq!(widths(319, 10), [(319, 10)]);
        assert_eq!(widths(320, 10), [(320, 10)]);
        assert_eq!(widths(321, 100), [(320, 100), (321, 100)]);
        let all = [(320, 160), (640, 320), (1280, 640), (1920, 960)];
        assert_eq!(widths(1920, 960), all);
        assert_eq!(widths(2000, 1000), all);
        // Very flat, and too tall for WebP.
        assert_eq!(widths(2000, 1)[0], (320, 1));
        assert_eq!(widths(400, 17_000), [(320, 13_600)]);
    }

    #[test]
    fn what_can_be_seen_through_stays_so() {
        // Dark on the left. On the right a white that cannot be seen.
        let image = RgbaImage::from_fn(400, 400, |x, _| match x < 201 {
            true => Rgba([20, 20, 20, 255]),
            false => Rgba([255, 255, 255, 0]),
        });
        let copies = make_copies(&png(&image.into(), None), &WIDTHS).unwrap();
        let copy = pixels(&copies[0]).into_rgba8();
        assert_eq!(copy.get_pixel(10, 10).0[3], 255);
        assert_eq!(copy.get_pixel(310, 10).0[3], 0);
        for pixel in copy.pixels().filter(|pixel| pixel.0[3] > 20) {
            assert!(is_near(&pixel.0[..3], &[20; 3]), "{pixel:?}");
        }
    }

    #[test]
    fn colours_of_a_phone_stay_the_same() {
        let image = |rgb: [u8; 3]| DynamicImage::from(RgbImage::from_pixel(400, 400, Rgb(rgb)));
        let colour = |rgb, profile| {
            let copies = make_copies(&png(&image(rgb), profile), &WIDTHS).unwrap();
            pixels(&copies[0]).into_rgb8().get_pixel(50, 50).0
        };
        let phone = || Some(ColorProfile::new_display_p3().encode().unwrap());
        let of_phone = colour([200, 100, 50], phone());
        // From the definition of both colour spaces.
        assert!(is_near(&of_phone, &[215, 93, 31]), "{of_phone:?}");
        for ignored in [None, Some(vec![1, 2, 3])] {
            let found = colour([200, 100, 50], ignored);
            assert!(is_near(&found, &[200, 100, 50]), "{found:?}");
        }
        // Each colour with 16 bits, and only grey.
        let deep = DynamicImage::from(image([200, 100, 50]).into_rgb16());
        let copies = make_copies(&png(&deep, phone()), &WIDTHS).unwrap();
        let found = pixels(&copies[0]).into_rgb8().get_pixel(50, 50).0;
        assert!(is_near(&found, &of_phone), "{found:?}");
        let grey = DynamicImage::from(image([90; 3]).into_luma8());
        let copies = make_copies(&png(&grey, None), &WIDTHS).unwrap();
        let found = pixels(&copies[0]).into_rgb8().get_pixel(50, 50).0;
        assert!(is_near(&found, &[90; 3]), "{found:?}");
    }

    #[test]
    fn a_copy_has_no_hidden_data() {
        let has = |bytes: &[u8], text: &[u8]| bytes.windows(text.len()).any(|part| part == text);
        let photo = read("with_place.jpg");
        assert!(has(&photo, b"SecretCamera") && has(&photo, b"Exif"));
        let copies = make_copies(&photo, &[30, 60]).unwrap();
        assert_eq!(copies.len(), 2);
        for copy in copies {
            for hidden in [&b"SecretCamera"[..], b"Exif", b"EXIF", b"XMP ", b"ICCP"] {
                assert!(!has(&copy.bytes, hidden));
            }
        }
    }

    #[test]
    fn some_images_have_no_copies() {
        let why = |bytes: &[u8]| make_copies(bytes, &WIDTHS).err().unwrap();
        for name in ["moving.gif", "moving.png", "moving.webp"] {
            assert!(matches!(why(&read(name)), NoCopies::Moves), "{name}");
        }
        assert!(matches!(why(&read("plain.avif")), NoCopies::Type));
        // Small files that claim to have 65,535 x 65,535 pixels.
        let mut gif = read("plain.gif");
        gif[6..10].fill(0xFF);
        assert!(matches!(why(&gif), NoCopies::TooLarge));
        let mut jpeg = read("plain.jpg");
        let start = jpeg
            .windows(2)
            .position(|part| part == [0xFF, 0xC0])
            .unwrap();
        jpeg[start + 5..start + 9].fill(0xFF);
        assert!(matches!(why(&jpeg), NoCopies::TooLarge));
        // 60 megapixels are too many only if all steps of a JPEG are in memory.
        for (name, marker, is_too_large) in
            [("plain.jpg", 0xC0, false), ("progressive.jpg", 0xC2, true)]
        {
            let mut jpeg = read(name);
            let at = jpeg.windows(2).position(|part| part == [0xFF, marker]);
            let at = at.unwrap() + 5;
            jpeg[at..at + 4].copy_from_slice(&[0x1D, 0x4C, 0x1F, 0x40]);
            assert_eq!(is_progressive(&jpeg), is_too_large, "{name}");
            let result = make_copies(&jpeg, &[20]);
            assert_eq!(matches!(result, Err(NoCopies::TooLarge)), is_too_large);
        }
    }

    #[test]
    fn a_damaged_image_does_no_harm() {
        for name in [
            "plain.jpg",
            "plain.png",
            "plain.webp",
            "plain.gif",
            "progressive.jpg",
        ] {
            let image = read(name);
            assert!(make_copies(&image[..40], &WIDTHS).is_err(), "{name}");
            for at in (0..image.len()).step_by(11) {
                let _ = make_copies(&image[..at], &WIDTHS);
                let mut other = image.clone();
                other[at] ^= 0x55;
                let _ = make_copies(&other, &[20]);
            }
        }
    }
}
