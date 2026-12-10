//! Image inputs (SPEC §2.1): PNG, JPEG, WebP, BMP and TIFF (every page of a multi-page TIFF).
//! EXIF / TIFF orientation is applied before anything else. The format is detected from the
//! content, not the extension.

use std::fs;
use std::io::Cursor;
use std::path::Path;

use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbImage};
use tiff::ColorType as TiffColor;
use tiff::decoder::{Decoder as TiffDecoder, DecodingResult};
use tiff::tags::Tag;

use crate::error::Error;

const SUPPORTED: &str = "not a supported image (PNG, JPEG, WebP, BMP or TIFF)";

/// Decode an image file into its pages (one page, or one per TIFF page), as RGB, upright.
pub fn load_image_pages(path: &Path) -> Result<Vec<RgbImage>, Error> {
    let bytes = fs::read(path).map_err(|e| input(path, format!("could not read the file: {e}")))?;
    if bytes.is_empty() {
        return Err(input(path, "the file is empty"));
    }
    let format = image::guess_format(&bytes).map_err(|_| input(path, SUPPORTED))?;
    match format {
        ImageFormat::Tiff => tiff_pages(path, &bytes),
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Bmp => {
            single_page(path, &bytes, format).map(|page| vec![page])
        }
        _ => Err(input(path, SUPPORTED)),
    }
}

fn input(path: &Path, message: impl Into<String>) -> Error {
    Error::Input {
        path: path.to_path_buf(),
        message: message.into(),
    }
}

fn decode_error(path: &Path, e: impl std::fmt::Display) -> Error {
    input(path, format!("could not decode the image: {e}"))
}

fn single_page(path: &Path, bytes: &[u8], format: ImageFormat) -> Result<RgbImage, Error> {
    let mut decoder = ImageReader::with_format(Cursor::new(bytes), format)
        .into_decoder()
        .map_err(|e| decode_error(path, e))?;
    // A missing or unreadable orientation tag means "upright".
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder).map_err(|e| decode_error(path, e))?;
    image.apply_orientation(orientation);
    Ok(image.into_rgb8())
}

fn tiff_pages(path: &Path, bytes: &[u8]) -> Result<Vec<RgbImage>, Error> {
    let mut decoder = TiffDecoder::new(Cursor::new(bytes)).map_err(|e| decode_error(path, e))?;
    let mut pages = Vec::new();
    loop {
        let page_no = pages.len() + 1;
        let page = tiff_page(&mut decoder)
            .map_err(|e| input(path, format!("could not decode TIFF page {page_no}: {e}")))?;
        pages.push(page);
        if !decoder.more_images() {
            break;
        }
        decoder.next_image().map_err(|e| decode_error(path, e))?;
    }
    Ok(pages)
}

fn tiff_page(decoder: &mut TiffDecoder<Cursor<&[u8]>>) -> Result<RgbImage, String> {
    let (width, height) = decoder.dimensions().map_err(|e| e.to_string())?;
    let color = decoder.colortype().map_err(|e| e.to_string())?;
    let orientation = decoder
        .get_tag_u32(Tag::Orientation)
        .ok()
        .and_then(|v| u8::try_from(v).ok())
        .and_then(Orientation::from_exif)
        .unwrap_or(Orientation::NoTransforms);
    let rgb: Vec<u8> = match (decoder.read_image().map_err(|e| e.to_string())?, color) {
        (DecodingResult::U8(data), TiffColor::RGB(8)) => data,
        (DecodingResult::U8(data), TiffColor::RGBA(8)) => data
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&[r, g, b, _]| [r, g, b])
            .collect(),
        (DecodingResult::U8(data), TiffColor::Gray(8)) => {
            data.iter().flat_map(|&g| [g, g, g]).collect()
        }
        (DecodingResult::U8(data), TiffColor::GrayA(8)) => data
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|&[g, _]| [g, g, g])
            .collect(),
        (DecodingResult::U16(data), TiffColor::RGB(16)) => {
            data.iter().map(|&v| (v >> 8) as u8).collect()
        }
        (DecodingResult::U16(data), TiffColor::Gray(16)) => data
            .iter()
            .flat_map(|&v| {
                let g = (v >> 8) as u8;
                [g, g, g]
            })
            .collect(),
        (_, other) => return Err(format!("unsupported TIFF colour type {other:?}")),
    };
    let page = RgbImage::from_raw(width, height, rgb)
        .ok_or_else(|| "pixel data does not match the page size".to_owned())?;
    let mut image = DynamicImage::ImageRgb8(page);
    image.apply_orientation(orientation);
    Ok(image.into_rgb8())
}
