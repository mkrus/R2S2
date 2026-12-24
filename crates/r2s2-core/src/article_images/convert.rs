//! Turns a download into the PNG that the app shows.

use std::io::Cursor;

use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbImage};

use super::ImageError;

/// The largest width or height that is decoded.
const MAX_SOURCE_SIDE: u32 = 10_000;
/// The most memory that one decode may need.
const MAX_DECODE_BYTES: u64 = 256 * 1024 * 1024;
/// The largest size of a stored image.
const MAX_WIDTH: u32 = 1360;
const MAX_HEIGHT: u32 = 8000;

/// One opaque PNG of at most 1360 by 8000 pixels, on white.
/// The content picks the format of `bytes`.
pub(super) fn convert(bytes: &[u8]) -> Result<Vec<u8>, ImageError> {
    let format = image::guess_format(bytes).map_err(|_| ImageError::Format)?;
    if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg) {
        return Err(ImageError::Format);
    }
    let mut decoder = ImageReader::with_format(Cursor::new(bytes), format)
        .into_decoder()
        .map_err(|_| ImageError::Decode)?;
    let (width, height) = decoder.dimensions();
    if width > MAX_SOURCE_SIDE || height > MAX_SOURCE_SIDE {
        return Err(ImageError::Dimensions);
    }
    // Not every decoder obeys `max_alloc`.
    // Four bytes per pixel count the RGBA copy below.
    let rgba_bytes = u64::from(width) * u64::from(height) * 4;
    if decoder.total_bytes().max(rgba_bytes) > MAX_DECODE_BYTES {
        return Err(ImageError::Memory);
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_SIDE);
    limits.max_image_height = Some(MAX_SOURCE_SIDE);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    decoder.set_limits(limits).map_err(|_| ImageError::Decode)?;
    let orientation = decoder.orientation().map_err(|_| ImageError::Decode)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| ImageError::Decode)?;
    image.apply_orientation(orientation);

    let mut image = DynamicImage::ImageRgb8(on_white(image));
    if image.width() > MAX_WIDTH || image.height() > MAX_HEIGHT {
        image = image.resize(MAX_WIDTH, MAX_HEIGHT, image::imageops::FilterType::Lanczos3);
    }

    let mut png = Cursor::new(Vec::new());
    image.write_to(&mut png, ImageFormat::Png).map_err(|_| ImageError::Decode)?;
    Ok(png.into_inner())
}

/// The pixels of `image` over a white background.
fn on_white(image: DynamicImage) -> RgbImage {
    let rgba = image.into_rgba8();
    let mut out = RgbImage::new(rgba.width(), rgba.height());
    for (to, from) in out.pixels_mut().zip(rgba.pixels()) {
        let alpha = u32::from(from[3]);
        for channel in 0..3 {
            let over = u32::from(from[channel]) * alpha + 255 * (255 - alpha);
            to[channel] = ((over + 127) / 255) as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use image::{Rgb, Rgba, RgbaImage};

    use super::*;

    const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    const GRAY: u8 = 0;
    const RGB: u8 = 2;
    const RGBA: u8 = 6;

    fn encode(image: impl Into<DynamicImage>, format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        image.into().write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    fn red(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
        encode(RgbImage::from_pixel(width, height, Rgb([200, 30, 30])), format)
    }

    /// The converted image, which is a PNG with no alpha channel.
    fn converted(bytes: &[u8]) -> RgbImage {
        let png = convert(bytes).unwrap();
        assert_eq!(image::guess_format(&png).unwrap(), ImageFormat::Png);
        match image::load_from_memory(&png).unwrap() {
            DynamicImage::ImageRgb8(image) => image,
            other => panic!("not opaque: {:?}", other.color()),
        }
    }

    fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut crc = !0_u32;
        for &byte in kind.iter().chain(data) {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
            }
        }
        let mut out = (data.len() as u32).to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        out.extend_from_slice(&(!crc).to_be_bytes());
        out
    }

    /// A PNG that ends where its pixel data starts.
    fn header_only(width: u32, height: u32, color_type: u8) -> Vec<u8> {
        let mut header = [width.to_be_bytes(), height.to_be_bytes()].concat();
        header.extend_from_slice(&[8, color_type, 0, 0, 0]);
        [PNG_SIGNATURE, &chunk(b"IHDR", &header), &chunk(b"IDAT", &[])].concat()
    }

    /// Exif data that holds one orientation tag.
    fn exif(orientation: u8) -> Vec<u8> {
        let mut out = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
        out.extend_from_slice(&[orientation, 0, 0, 0, 0, 0, 0, 0]);
        out
    }

    #[test]
    fn png_and_jpeg_each_give_one_png() {
        for format in [ImageFormat::Png, ImageFormat::Jpeg] {
            assert_eq!(converted(&red(8, 4, format)).dimensions(), (8, 4));
        }
    }

    #[test]
    fn other_formats_and_broken_files_are_refused() {
        let other: [&[u8]; 6] = [
            br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"/>"#,
            b"\0\0\0\x1cftypavif\0\0\0\0avifmif1miaf",
            &red(4, 4, ImageFormat::Bmp),
            &red(4, 4, ImageFormat::Ico),
            b"II*\0\x08\0\0\0\0\0",
            b"<html><body>Not found</body></html>",
        ];
        for sample in other {
            assert_eq!(convert(sample), Err(ImageError::Format), "{sample:?}");
        }
        let random: Vec<u8> = (0..2000_u32).map(|i| (i * 37 % 251) as u8).collect();
        assert_eq!(convert(&random), Err(ImageError::Format));
        for format in [ImageFormat::Png, ImageFormat::Jpeg] {
            let mut cut = red(64, 64, format);
            cut.truncate(cut.len() / 2);
            assert_eq!(convert(&cut), Err(ImageError::Decode), "{format:?}");
        }
    }

    #[test]
    fn a_side_over_10000_pixels_is_refused_from_the_header() {
        for (width, height) in [(10_001, 1), (1, 10_001)] {
            let got = convert(&header_only(width, height, RGB));
            assert_eq!(got, Err(ImageError::Dimensions));
        }
        assert_eq!(converted(&red(10_000, 1, ImageFormat::Png)).dimensions(), (1360, 1));
    }

    #[test]
    fn an_image_that_needs_too_much_memory_is_refused_before_the_decode() {
        for (side, color_type) in [(10_000, RGB), (9000, RGBA), (9000, GRAY)] {
            let got = convert(&header_only(side, side, color_type));
            assert_eq!(got, Err(ImageError::Memory), "{side} of type {color_type}");
        }
        // Under the limit, the decode starts, and finds no pixels.
        assert_eq!(convert(&header_only(8000, 8000, RGBA)), Err(ImageError::Decode));
    }

    #[test]
    fn the_exif_orientation_applies_to_jpeg_and_png() {
        // Orientation 6 is a quarter turn to the right.
        let png = red(16, 8, ImageFormat::Png);
        let after_header = PNG_SIGNATURE.len() + 25;
        let turned =
            [&png[..after_header], &chunk(b"eXIf", &exif(6)), &png[after_header..]].concat();
        assert_eq!(converted(&turned).dimensions(), (8, 16));

        let jpeg = red(16, 8, ImageFormat::Jpeg);
        let data = [b"Exif\0\0".as_slice(), &exif(6)].concat();
        let length = (data.len() as u16 + 2).to_be_bytes();
        let turned = [&jpeg[..2], &[0xff, 0xe1], &length, &data, &jpeg[2..]].concat();
        assert_eq!(converted(&turned).dimensions(), (8, 16));
    }

    #[test]
    fn a_transparent_pixel_becomes_white() {
        let image = RgbaImage::from_fn(3, 1, |x, _| Rgba([0, 0, 0, [0, 255, 128][x as usize]]));
        let out = converted(&encode(image, ImageFormat::Png));
        assert_eq!(out.into_raw(), [255, 255, 255, 0, 0, 0, 127, 127, 127]);
    }

    #[test]
    fn a_large_image_shrinks_to_1360_by_8000_and_a_small_one_keeps_its_size() {
        for (size, expected) in [
            ((2720, 1000), (1360, 500)),
            ((1000, 8000), (1000, 8000)),
            ((1000, 10_000), (800, 8000)),
            ((20, 10), (20, 10)),
        ] {
            let got = converted(&red(size.0, size.1, ImageFormat::Png)).dimensions();
            assert_eq!(got, expected, "{size:?}");
        }
    }
}
