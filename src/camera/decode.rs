//! Bounded conversion of negotiated camera frames to preview RGB8.
use super::frame::{MAX_HEIGHT, MAX_WIDTH, RgbFrame};
use crate::error::{Error, Result};
use image::{ColorType, ImageDecoder, codecs::jpeg::JpegDecoder};
use std::io::Cursor;
use uuid::Uuid;

pub const MAX_INPUT_AXIS: u32 = 4096;
pub const MAX_INPUT_PIXELS: usize = 8_847_360;
pub const MAX_INPUT_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_DECODED_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelFormat {
    Mjpeg,
    Yuyv,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorEncoding {
    Bt601,
    Bt709,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorRange {
    Limited,
    Full,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoFormat {
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub pixel_format: PixelFormat,
    pub encoding: ColorEncoding,
    pub range: ColorRange,
}

fn invalid(message: &str) -> Error {
    Error::Protocol(message.into())
}
fn pixels(width: u32, height: u32) -> Result<usize> {
    if width == 0 || height == 0 || width > MAX_INPUT_AXIS || height > MAX_INPUT_AXIS {
        return Err(invalid("Camera dimensions exceed preview input limits"));
    }
    (width as usize)
        .checked_mul(height as usize)
        .filter(|n| *n <= MAX_INPUT_PIXELS)
        .ok_or_else(|| invalid("Camera pixel count exceeds preview input limits"))
}
fn buffer(length: usize) -> Result<Vec<u8>> {
    if length > MAX_DECODED_BYTES {
        return Err(invalid("Decoded camera buffer exceeds preview limits"));
    }
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(length)
        .map_err(|_| Error::Unavailable("Cannot allocate camera preview buffer".into()))?;
    bytes.resize(length, 0);
    Ok(bytes)
}

pub fn preview_dimensions(width: u32, height: u32) -> Result<(u32, u32)> {
    pixels(width, height)?;
    if width <= MAX_WIDTH && height <= MAX_HEIGHT {
        return Ok((width, height));
    }
    if u64::from(width) * u64::from(MAX_HEIGHT) >= u64::from(height) * u64::from(MAX_WIDTH) {
        Ok((
            MAX_WIDTH,
            (u64::from(height) * u64::from(MAX_WIDTH) / u64::from(width)).max(1) as u32,
        ))
    } else {
        Ok((
            (u64::from(width) * u64::from(MAX_HEIGHT) / u64::from(height)).max(1) as u32,
            MAX_HEIGHT,
        ))
    }
}

impl VideoFormat {
    pub fn validate(self) -> Result<()> {
        pixels(self.width, self.height)?;
        if self.pixel_format == PixelFormat::Yuyv {
            if !self.width.is_multiple_of(2)
                || self.stride < self.width * 2
                || self.stride as usize > MAX_INPUT_BYTES
            {
                return Err(invalid(
                    "YUYV requires an even width and a complete bounded row stride",
                ));
            }
            self.required_bytes()?;
        }
        Ok(())
    }
    pub(crate) fn required_bytes(self) -> Result<usize> {
        (self.height as usize)
            .checked_sub(1)
            .and_then(|rows| rows.checked_mul(self.stride as usize))
            .and_then(|n| n.checked_add(self.width as usize * 2))
            .filter(|n| *n <= MAX_INPUT_BYTES)
            .ok_or_else(|| invalid("Camera row layout exceeds preview input limits"))
    }
}

fn yuyv(format: VideoFormat, input: &[u8]) -> Result<Vec<u8>> {
    if input.len() < format.required_bytes()? {
        return Err(invalid("Camera frame has a truncated YUYV row"));
    }
    let mut rgb = buffer(pixels(format.width, format.height)? * 3)?;
    let (kr, kb) = match format.encoding {
        ColorEncoding::Bt601 => (0.299, 0.114),
        ColorEncoding::Bt709 => (0.2126, 0.0722),
    };
    let (bias, ys, cs) = match format.range {
        ColorRange::Full => (0., 1., 1.),
        ColorRange::Limited => (16., 255. / 219., 255. / 224.),
    };
    let kg = 1. - kr - kb;
    for row in 0..format.height as usize {
        let packed = &input[row * format.stride as usize..][..format.width as usize * 2];
        let output = &mut rgb[row * format.width as usize * 3..][..format.width as usize * 3];
        for (pair, dest) in packed
            .as_chunks::<4>()
            .0
            .iter()
            .zip(output.as_chunks_mut::<6>().0.iter_mut())
        {
            let cb = (f64::from(pair[1]) - 128.) * cs;
            let cr = (f64::from(pair[3]) - 128.) * cs;
            let delta = [
                (2. - 2. * kr) * cr,
                -kb * (2. - 2. * kb) / kg * cb - kr * (2. - 2. * kr) / kg * cr,
                (2. - 2. * kb) * cb,
            ];
            for (i, y) in [pair[0], pair[2]].into_iter().enumerate() {
                for c in 0..3 {
                    dest[i * 3 + c] = ((f64::from(y) - bias) * ys + delta[c])
                        .round()
                        .clamp(0., 255.) as u8;
                }
            }
        }
    }
    Ok(rgb)
}

fn mjpeg(format: VideoFormat, input: &[u8]) -> Result<Vec<u8>> {
    // The pinned decoder reads its entire input in new(); the caller has already
    // bounded this slice. Its max_alloc setting is best-effort, not a memory cap.
    let mut decoder = JpegDecoder::new(Cursor::new(input))
        .map_err(|e| invalid(&format!("Cannot read camera JPEG header: {e}")))?;
    let (width, height) = decoder.dimensions();
    let count = pixels(width, height)?;
    if (width, height) != (format.width, format.height) {
        return Err(invalid(
            "JPEG dimensions do not match the negotiated camera format",
        ));
    }
    let channels = match decoder.color_type() {
        ColorType::Rgb8 => 3,
        ColorType::L8 => 1,
        _ => return Err(invalid("Camera JPEG colour layout is unsupported")),
    };
    let expected = count
        .checked_mul(channels)
        .ok_or_else(|| invalid("Camera JPEG size overflow"))?;
    if decoder.total_bytes() != expected as u64 {
        return Err(invalid("Camera JPEG advertises an inconsistent pixel size"));
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_INPUT_AXIS);
    limits.max_image_height = Some(MAX_INPUT_AXIS);
    limits.max_alloc = Some(MAX_DECODED_BYTES as u64);
    decoder
        .set_limits(limits)
        .map_err(|e| invalid(&format!("Camera JPEG exceeds decoder limits: {e}")))?;
    let mut decoded = buffer(expected)?;
    decoder
        .read_image(&mut decoded)
        .map_err(|e| invalid(&format!("Cannot decode camera JPEG: {e}")))?;
    if channels == 3 {
        return Ok(decoded);
    }
    let mut rgb = buffer(count * 3)?;
    for (gray, pixel) in decoded
        .into_iter()
        .zip(rgb.as_chunks_mut::<3>().0.iter_mut())
    {
        pixel.fill(gray);
    }
    Ok(rgb)
}

fn resize(rgb: Vec<u8>, width: u32, height: u32) -> Result<(u32, u32, Vec<u8>)> {
    let (out_w, out_h) = preview_dimensions(width, height)?;
    if (out_w, out_h) == (width, height) {
        return Ok((width, height, rgb));
    }
    // Bilinear sampling uses only the input and final output, without a large
    // floating-point intermediate image.
    let mut output = buffer(out_w as usize * out_h as usize * 3)?;
    for y in 0..out_h {
        let sy = ((f64::from(y) + 0.5) * f64::from(height) / f64::from(out_h) - 0.5)
            .clamp(0., f64::from(height - 1));
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(height as usize - 1);
        let fy = sy - y0 as f64;
        for x in 0..out_w {
            let sx = ((f64::from(x) + 0.5) * f64::from(width) / f64::from(out_w) - 0.5)
                .clamp(0., f64::from(width - 1));
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(width as usize - 1);
            let fx = sx - x0 as f64;
            for c in 0..3 {
                let at = |yy, xx| f64::from(rgb[(yy * width as usize + xx) * 3 + c]);
                let top = at(y0, x0) * (1. - fx) + at(y0, x1) * fx;
                let bottom = at(y1, x0) * (1. - fx) + at(y1, x1) * fx;
                output[(y as usize * out_w as usize + x as usize) * 3 + c] =
                    (top * (1. - fy) + bottom * fy).round().clamp(0., 255.) as u8;
            }
        }
    }
    Ok((out_w, out_h, output))
}

/// Input must be the driver's bounded bytesused region. The capture helper owns
/// cancellation and its process memory limit, including decoder intermediates.
pub fn decode(
    format: VideoFormat,
    input: &[u8],
    session_id: Uuid,
    sequence: u64,
) -> Result<RgbFrame> {
    if session_id.is_nil() || sequence == 0 {
        return Err(invalid("Camera frame identity is invalid"));
    }
    format.validate()?;
    if input.is_empty() || input.len() > MAX_INPUT_BYTES {
        return Err(invalid("Camera input frame exceeds preview limits"));
    }
    let rgb = match format.pixel_format {
        PixelFormat::Mjpeg => mjpeg(format, input)?,
        PixelFormat::Yuyv => yuyv(format, input)?,
    };
    let (width, height, rgb) = resize(rgb, format.width, format.height)?;
    RgbFrame::new(session_id, sequence, width, height, rgb)
}
