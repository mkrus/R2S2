//! Turns a download into the PNG that the app shows.

use std::io::Cursor;

use image::codecs::webp::WebPDecoder;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Rgba, RgbImage};

use super::ImageError;

/// The largest width or height that is decoded.
const MAX_SOURCE_SIDE: u32 = 10_000;
/// The most memory that the pixels of one decode may need.
/// It counts the decoded image, or its RGBA copy when that is larger.
/// For a WebP, it counts the buffers that the decoder holds at once.
/// It does not bound the white background and the resize after the decode.
const MAX_DECODE_BYTES: u64 = 256 * 1024 * 1024;
/// What a still WebP holds for each pixel of its canvas.
/// The most is for a lossy image with alpha: the output, the decode of the alpha and the YUV planes.
const WEBP_STILL_BYTES: u64 = 12;
/// An animation holds its canvas and its first frame too.
const WEBP_ANIMATED_BYTES: u64 = 16;
/// The largest size of a stored image.
const MAX_WIDTH: u32 = 1360;
const MAX_HEIGHT: u32 = 8000;

pub(super) fn is_webp(bytes: &[u8]) -> bool {
    matches!(image::guess_format(bytes), Ok(ImageFormat::WebP))
}

/// One opaque PNG of at most 1360 by 8000 pixels, on white.
/// The content picks the format of `bytes`.
pub(super) fn convert(bytes: &[u8]) -> Result<Vec<u8>, ImageError> {
    let format = image::guess_format(bytes).map_err(|_| ImageError::Format)?;
    let (mut decoder, pixel_bytes): (Box<dyn ImageDecoder + '_>, u64) = match format {
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Gif => {
            let decoder = ImageReader::with_format(Cursor::new(bytes), format)
                .into_decoder()
                .map_err(|_| ImageError::Decode)?;
            // The RGBA copy.
            (Box::new(decoder), 4)
        }
        ImageFormat::WebP => {
            let decoder = webp_decoder(bytes)?;
            let animated = decoder.has_animation();
            let pixel_bytes = if animated { WEBP_ANIMATED_BYTES } else { WEBP_STILL_BYTES };
            (Box::new(decoder), pixel_bytes)
        }
        _ => return Err(ImageError::Format),
    };
    let (width, height) = decoder.dimensions();
    if width > MAX_SOURCE_SIDE || height > MAX_SOURCE_SIDE {
        return Err(ImageError::Dimensions);
    }
    // Not every decoder obeys `max_alloc`.
    let needed = u64::from(width) * u64::from(height) * pixel_bytes;
    if decoder.total_bytes().max(needed) > MAX_DECODE_BYTES {
        return Err(ImageError::Memory);
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_SIDE);
    limits.max_image_height = Some(MAX_SOURCE_SIDE);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    decoder.set_limits(limits).map_err(|_| ImageError::Decode)?;
    let orientation = match format {
        ImageFormat::WebP => webp_orientation(bytes),
        _ => decoder.orientation().map_err(|_| ImageError::Decode)?,
    };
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

/// An animation gives its first frame, on a white canvas.
/// On the default canvas, the part that the frame leaves out can turn black.
fn webp_decoder(bytes: &[u8]) -> Result<WebPDecoder<Cursor<&[u8]>>, ImageError> {
    let mut decoder = WebPDecoder::new(Cursor::new(bytes)).map_err(|_| ImageError::Decode)?;
    if decoder.has_animation() {
        decoder.set_background_color(Rgba([255; 4])).map_err(|_| ImageError::Decode)?;
    }
    Ok(decoder)
}

/// The EXIF data of a WebP, at most as large as the file.
/// The decoder of `image` reads it with no limit, so a small file can ask for 4 GiB.
fn webp_exif(bytes: &[u8]) -> Result<Option<Vec<u8>>, image_webp::DecodingError> {
    let mut decoder = image_webp::WebPDecoder::new(Cursor::new(bytes))?;
    decoder.set_memory_limit(bytes.len());
    decoder.exif_metadata()
}

/// EXIF data that cannot be read gives no rotation.
fn webp_orientation(bytes: &[u8]) -> Orientation {
    let exif = webp_exif(bytes).ok().flatten();
    exif.and_then(|exif| Orientation::from_exif_chunk(&exif)).unwrap_or(Orientation::NoTransforms)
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
pub(super) mod tests {
    use image::{Rgb, RgbaImage};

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

    const RED: [u8; 3] = [255, 0, 0];
    const BLUE: [u8; 3] = [0, 0, 255];
    const WHITE: [u8; 3] = [255, 255, 255];

    /// A frame of one color: left, top, width, height and the color.
    type GifFrame = (u16, u16, u16, u16, [u8; 3]);

    /// A GIF with a canvas of `width` by `height` pixels.
    fn gif(width: u16, height: u16, frames: &[GifFrame]) -> Vec<u8> {
        let mut out = b"GIF89a".to_vec();
        out.extend([width.to_le_bytes(), height.to_le_bytes()].concat());
        // A global palette of two colors.
        out.extend([0x80, 0, 0]);
        out.extend([RED, BLUE].concat());
        for &(left, top, width, height, color) in frames {
            out.push(0x2c);
            for value in [left, top, width, height] {
                out.extend(value.to_le_bytes());
            }
            out.extend([0, 2]);
            // Codes of 3 bits: a clear code before each pixel, and the end code.
            let index = u32::from(color == BLUE);
            let pixels = usize::from(width) * usize::from(height);
            let codes = std::iter::repeat_n([4, index], pixels).flatten().chain([5]);
            let (mut data, mut bits, mut count) = (Vec::new(), 0_u32, 0);
            for code in codes {
                bits |= code << count;
                count += 3;
                while count >= 8 {
                    data.push(bits as u8);
                    bits >>= 8;
                    count -= 8;
                }
            }
            data.push(bits as u8);
            for block in data.chunks(255) {
                out.push(block.len() as u8);
                out.extend(block);
            }
            out.push(0);
        }
        out.push(0x3b);
        out
    }

    const ANIMATED: u8 = 0x02;
    const HAS_EXIF: u8 = 0x08;
    const HAS_ALPHA: u8 = 0x10;

    fn riff_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = [kind.as_slice(), &(data.len() as u32).to_le_bytes(), data].concat();
        out.resize(out.len().next_multiple_of(2), 0);
        out
    }

    fn u24(value: u32) -> [u8; 3] {
        let [a, b, c, _] = value.to_le_bytes();
        [a, b, c]
    }

    /// An extended WebP with a canvas of `width` by `height` pixels.
    fn webp(flags: u8, width: u32, height: u32, chunks: &[Vec<u8>]) -> Vec<u8> {
        let header = [[flags, 0, 0, 0].as_slice(), &u24(width - 1), &u24(height - 1)].concat();
        let body = [b"WEBP".to_vec(), riff_chunk(b"VP8X", &header), chunks.concat()].concat();
        riff_chunk(b"RIFF", &body)
    }

    /// The image chunk of a lossless WebP of one color.
    fn vp8l(width: u32, height: u32, color: [u8; 3]) -> Vec<u8> {
        let image = RgbImage::from_pixel(width, height, Rgb(color));
        let file = encode(image, ImageFormat::WebP);
        assert_eq!(&file[12..16], b"VP8L");
        file[12..].to_vec()
    }

    /// An animation frame that replaces the canvas under it.
    fn anmf(left: u32, top: u32, width: u32, height: u32, color: [u8; 3]) -> Vec<u8> {
        let mut data = [u24(left / 2), u24(top / 2), u24(width - 1), u24(height - 1)].concat();
        data.extend(u24(100));
        data.push(0x02);
        data.extend(vp8l(width, height, color));
        riff_chunk(b"ANMF", &data)
    }

    /// A WebP that makes `image-webp` panic.
    /// A lossy picture of 64 by 64 pixels, made by `cwebp`, lies in a frame of 2 by 2 with alpha.
    pub(in crate::article_images) fn panicking_webp() -> Vec<u8> {
        const PICTURE: &[u8] = &[
        0x56, 0x50, 0x38, 0x20, 0x42, 0x00, 0x00, 0x00, 0xd0, 0x03, 0x00, 0x9d, 0x01, 0x2a,
        0x40, 0x00, 0x40, 0x00, 0x3f, 0xcd, 0xe6, 0xf0, 0x72, 0x3f, 0xb8, 0x33, 0x2c, 0x22,
        0x08, 0x03, 0xf0, 0x39, 0x89, 0x69, 0x00, 0xd0, 0x54, 0x06, 0xdf, 0xda, 0x67, 0x75,
        0xd1, 0xc4, 0xef, 0x30, 0x00, 0x00, 0xfe, 0xd0, 0xca, 0xb7, 0x7e, 0xdf, 0xd6, 0xbc,
        0xfd, 0xc8, 0xbe, 0x32, 0x9b, 0x73, 0x5b, 0xea, 0x52, 0xb9, 0xed, 0xe3, 0x25, 0x5c,
        0x86, 0x60, 0x00, 0x00,
        ];
        // No compression, no filter, and one byte for each pixel of the frame.
        let alpha = riff_chunk(b"ALPH", &[0, 128, 128, 128, 128]);
        let mut frame = [u24(0), u24(0), u24(1), u24(1), u24(100)].concat();
        frame.push(0x02);
        frame.extend(alpha);
        frame.extend(PICTURE);
        let chunks = [riff_chunk(b"ANIM", &[0; 6]), riff_chunk(b"ANMF", &frame)];
        webp(ANIMATED | HAS_ALPHA, 2, 2, &chunks)
    }

    #[test]
    fn gif_and_webp_each_give_one_png() {
        for format in [ImageFormat::Gif, ImageFormat::WebP] {
            let out = converted(&red(8, 4, format));
            assert_eq!(out.dimensions(), (8, 4), "{format:?}");
            assert_eq!(out.get_pixel(7, 3).0, [200, 30, 30], "{format:?}");
        }
    }

    /// A lossy WebP of 8 by 4 pixels of the color of `red`, made by `cwebp`.
    const LOSSY_WEBP: &[u8] = b"RIFF\x40\0\0\0WEBPVP8 \x34\0\0\0\
        \x10\x02\0\x9d\x01\x2a\x08\0\x04\0\0\0\0\x25\xa0\x02\x74\xba\x01\xf8\x01\xfa\0\x03\
        \xc8\0\xfe\xff\x43\xd9\x7f\xf5\x93\xef\x7d\x2e\x9f\xfa\xca\x2f\xff\xbb\xca\x9f\x8f\
        \x79\x95\xff\xee\xe0\0\0";

    #[test]
    fn a_lossy_webp_works() {
        let out = converted(LOSSY_WEBP);
        assert_eq!(out.dimensions(), (8, 4));
        let [red, green, blue] = out.get_pixel(4, 2).0;
        assert!(red > 180 && green < 60 && blue < 60, "{red} {green} {blue}");
    }

    #[test]
    fn a_gif_gives_its_first_frame_only() {
        let out = converted(&gif(2, 2, &[(0, 0, 2, 2, RED), (0, 0, 2, 2, BLUE)]));
        assert_eq!(out.into_raw(), [RED; 4].concat());
    }

    #[test]
    fn a_first_gif_frame_smaller_than_the_canvas_keeps_its_place_on_white() {
        // The decoder has one path for a frame of the canvas width, and one for a narrower frame.
        for (left, width) in [(0, 4), (1, 2)] {
            let frames = [(left, 1, width, 1, RED), (0, 0, 4, 3, BLUE)];
            let out = converted(&gif(4, 3, &frames));
            assert_eq!(out.dimensions(), (4, 3));
            for (x, y, pixel) in out.enumerate_pixels() {
                let in_frame = y == 1 && (left..left + width).contains(&(x as u16));
                assert_eq!(pixel.0, if in_frame { RED } else { WHITE }, "{width}: {x},{y}");
            }
        }
    }

    #[test]
    fn an_animated_webp_gives_its_first_frame_on_white() {
        let anim = riff_chunk(b"ANIM", &[0; 6]);
        for flags in [ANIMATED, ANIMATED | HAS_ALPHA] {
            let chunks = [anim.clone(), anmf(2, 2, 2, 1, RED), anmf(0, 0, 6, 4, BLUE)];
            let out = converted(&webp(flags, 6, 4, &chunks));
            assert_eq!(out.dimensions(), (6, 4));
            for (x, y, pixel) in out.enumerate_pixels() {
                let in_frame = y == 2 && (2..4).contains(&x);
                assert_eq!(pixel.0, if in_frame { RED } else { WHITE }, "{flags}: {x},{y}");
            }
        }
    }

    #[test]
    fn the_exif_orientation_applies_to_webp() {
        let chunks = [vp8l(16, 8, RED), riff_chunk(b"EXIF", &exif(6))];
        let turned = webp(HAS_EXIF, 16, 8, &chunks);
        assert_eq!(converted(&turned).dimensions(), (8, 16));
    }

    #[test]
    fn a_webp_exif_chunk_that_claims_4_gib_is_not_read() {
        let mut claim = riff_chunk(b"EXIF", &[]);
        claim[4..].copy_from_slice(&0xffff_ff00_u32.to_le_bytes());
        let file = webp(HAS_EXIF, 1, 1, &[vp8l(1, 1, RED), claim]);

        // With no limit, the decoder allocates, and fails at the end of the file instead.
        let got = webp_exif(&file);
        assert!(matches!(got, Err(image_webp::DecodingError::MemoryLimitExceeded)), "{got:?}");
        assert_eq!(converted(&file).into_raw(), RED);
    }

    #[test]
    fn a_gif_or_webp_canvas_over_a_limit_is_refused() {
        let frame = (0, 0, 1, 1, RED);
        for (width, height) in [(10_001, 1), (1, 10_001)] {
            let got = convert(&gif(width, height, &[frame]));
            assert_eq!(got, Err(ImageError::Dimensions));
            let got = convert(&webp(0, width.into(), height.into(), &[vp8l(1, 1, RED)]));
            assert_eq!(got, Err(ImageError::Dimensions));
        }
        assert_eq!(convert(&gif(10_000, 10_000, &[frame])), Err(ImageError::Memory));
        let got = convert(&webp(0, 9000, 9000, &[vp8l(1, 1, RED)]));
        assert_eq!(got, Err(ImageError::Memory));
    }

    #[test]
    fn a_still_webp_may_have_a_canvas_of_4729_by_4729_pixels() {
        let still = |side| convert(&webp(0, side, side, &[vp8l(1, 1, RED)]));
        assert_eq!(still(4730), Err(ImageError::Memory));
        // Under the limit, the decode starts, and finds a picture of another size.
        assert_eq!(still(4729), Err(ImageError::Decode));
    }

    #[test]
    fn an_animated_webp_may_have_a_canvas_of_4096_by_4096_pixels() {
        // The frame lies outside the canvas, so a decode that starts ends at once.
        let animated = |width| {
            let chunks = [riff_chunk(b"ANIM", &[0; 6]), anmf(width, 0, 2, 2, RED)];
            convert(&webp(ANIMATED, width, 4096, &chunks))
        };
        assert_eq!(animated(4098), Err(ImageError::Memory));
        assert_eq!(animated(4096), Err(ImageError::Decode));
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
            ((3, 10_000), (2, 8000)),
            ((20, 10), (20, 10)),
        ] {
            let got = converted(&red(size.0, size.1, ImageFormat::Png)).dimensions();
            assert_eq!(got, expected, "{size:?}");
        }
    }
}
