//! Bounded conversion of negotiated camera frames to preview RGB8.
use super::frame::{MAX_HEIGHT, MAX_WIDTH, RgbFrame};
use crate::error::{Error, Result};
use uuid::Uuid;
mod jpeg;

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

// Recovery is limited to individual payloads. Format, resource and capture
// invariants still report their original error to the caller.
pub(crate) enum FrameDecodeError {
    Damaged(Error),
    Fatal(Error),
}

type DecodeResult<T> = std::result::Result<T, FrameDecodeError>;

impl From<Error> for FrameDecodeError {
    fn from(error: Error) -> Self {
        Self::Fatal(error)
    }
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

fn yuyv(format: VideoFormat, input: &[u8]) -> DecodeResult<Vec<u8>> {
    if input.len() < format.required_bytes()? {
        return Err(FrameDecodeError::Damaged(invalid(
            "Camera frame has a truncated YUYV row",
        )));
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

fn complete_jpeg(input: &[u8]) -> Result<&[u8]> {
    if !input.starts_with(&[0xff, 0xd8]) {
        return Err(invalid("Camera JPEG is missing its start marker"));
    }
    let mut cursor = 2;
    let mut entropy = false;
    let mut saw_scan = false;
    loop {
        if entropy {
            while input.get(cursor).is_some_and(|byte| *byte != 0xff) {
                cursor += 1;
            }
        }
        if input.get(cursor) != Some(&0xff) {
            return Err(invalid("Camera JPEG is incomplete"));
        }
        while input.get(cursor) == Some(&0xff) {
            cursor += 1;
        }
        let marker = *input
            .get(cursor)
            .ok_or_else(|| invalid("Camera JPEG is incomplete"))?;
        cursor += 1;
        match marker {
            0x00 | 0xd0..=0xd7 if entropy => continue,
            0xd9 if saw_scan => return Ok(&input[..cursor]),
            0x00 | 0xd0..=0xd9 => return Err(invalid("Camera JPEG has an invalid marker")),
            0x01 => continue,
            _ => {
                let length = input
                    .get(cursor..cursor + 2)
                    .ok_or_else(|| invalid("Camera JPEG header is incomplete"))?;
                let length = usize::from(u16::from_be_bytes([length[0], length[1]]));
                if length < 2 || cursor + length > input.len() {
                    return Err(invalid("Camera JPEG segment is incomplete"));
                }
                cursor += length;
                entropy = marker == 0xda;
                saw_scan |= entropy;
            }
        }
    }
}

fn mjpeg(format: VideoFormat, input: &[u8]) -> DecodeResult<Vec<u8>> {
    let input = complete_jpeg(input).map_err(FrameDecodeError::Damaged)?;
    jpeg::decode(format, input)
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
    decode_frame(format, input, session_id, sequence).map_err(|error| match error {
        FrameDecodeError::Damaged(error) | FrameDecodeError::Fatal(error) => error,
    })
}

pub(crate) fn decode_frame(
    format: VideoFormat,
    input: &[u8],
    session_id: Uuid,
    sequence: u64,
) -> DecodeResult<RgbFrame> {
    if session_id.is_nil() || sequence == 0 {
        return Err(invalid("Camera frame identity is invalid").into());
    }
    format.validate()?;
    if input.is_empty() || input.len() > MAX_INPUT_BYTES {
        return Err(invalid("Camera input frame exceeds preview limits").into());
    }
    let rgb = match format.pixel_format {
        PixelFormat::Mjpeg => mjpeg(format, input)?,
        PixelFormat::Yuyv => yuyv(format, input)?,
    };
    let (width, height, rgb) = resize(rgb, format.width, format.height)?;
    Ok(RgbFrame::new(session_id, sequence, width, height, rgb)?)
}
