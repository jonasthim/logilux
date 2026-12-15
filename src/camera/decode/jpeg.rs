//! Fresh, memory-only native decoder. Warnings are failures, never partial frames.
use super::{
    DecodeResult, FrameDecodeError, MAX_DECODED_BYTES, MAX_INPUT_PIXELS, VideoFormat, buffer,
    invalid, pixels,
};
use crate::error::{Error, Result};
use std::{ffi::CStr, ptr::NonNull};
use turbojpeg_sys as tj;

struct Decoder(NonNull<std::ffi::c_void>);
impl Decoder {
    fn new() -> Result<Self> {
        // SAFETY: returns a fresh owned decoder or null; no callbacks enter Rust.
        let handle = unsafe { tj::tj3Init(tj::TJINIT_TJINIT_DECOMPRESS as i32) };
        let handle = NonNull::new(handle)
            .ok_or_else(|| Error::Unavailable("Cannot allocate camera JPEG decoder".into()))?;
        let decoder = Self(handle);
        for (parameter, value) in [
            (tj::TJPARAM_TJPARAM_STOPONWARNING, 1),
            (tj::TJPARAM_TJPARAM_MAXPIXELS, MAX_INPUT_PIXELS as i32),
            (
                tj::TJPARAM_TJPARAM_MAXMEMORY,
                (MAX_DECODED_BYTES / (1024 * 1024)) as i32,
            ),
            (tj::TJPARAM_TJPARAM_SCANLIMIT, 100),
        ] {
            // SAFETY: live exclusively owned handle, supported integer parameters.
            if unsafe { tj::tj3Set(decoder.0.as_ptr(), parameter as i32, value) } != 0 {
                return Err(decoder.error());
            }
        }
        Ok(decoder)
    }
    fn error(&self) -> Error {
        // SAFETY: the decoder owns a live handle; the API returns its NUL-terminated
        // error text. Copy it before any further call or handle destruction.
        let message = unsafe { tj::tj3GetErrorStr(self.0.as_ptr()) };
        if message.is_null() {
            return invalid("Cannot decode camera JPEG");
        }
        let message = unsafe { CStr::from_ptr(message) }.to_string_lossy();
        invalid(&format!("Cannot decode camera JPEG: {message}"))
    }
}
impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: one non-null handle, destroyed exactly once after all accesses.
        unsafe { tj::tj3Destroy(self.0.as_ptr()) };
    }
}

pub(super) fn decode(format: VideoFormat, input: &[u8]) -> DecodeResult<Vec<u8>> {
    let decoder = Decoder::new()?;
    let length = input.len() as tj::size_t; // The caller caps input at 16MiB.
    // SAFETY: immutable bounded input remains alive for this call and decode.
    if unsafe { tj::tj3DecompressHeader(decoder.0.as_ptr(), input.as_ptr(), length) } != 0 {
        return Err(FrameDecodeError::Damaged(decoder.error()));
    }
    // SAFETY: the same live decoder has successfully parsed its header.
    let (width, height) = unsafe {
        (
            tj::tj3Get(decoder.0.as_ptr(), tj::TJPARAM_TJPARAM_JPEGWIDTH as i32),
            tj::tj3Get(decoder.0.as_ptr(), tj::TJPARAM_TJPARAM_JPEGHEIGHT as i32),
        )
    };
    let width = u32::try_from(width).map_err(|_| invalid("Invalid JPEG width"))?;
    let height = u32::try_from(height).map_err(|_| invalid("Invalid JPEG height"))?;
    let count = pixels(width, height)?;
    if (width, height) != (format.width, format.height) {
        return Err(FrameDecodeError::Damaged(invalid(
            "JPEG dimensions do not match the negotiated camera format",
        )));
    }
    let mut output = buffer(
        count
            .checked_mul(3)
            .ok_or_else(|| invalid("JPEG size overflow"))?,
    )?;
    // SAFETY: checked dimensions are <=4096, RGB pitch fits i32, and output owns
    // exactly width*height*3 writable bytes. No scaling, ROI or buffer reallocation
    // is enabled. The decoder stops on warnings rather than returning filled pixels.
    if unsafe {
        tj::tj3Decompress8(
            decoder.0.as_ptr(),
            input.as_ptr(),
            length,
            output.as_mut_ptr(),
            (width * 3) as i32,
            tj::TJPF_TJPF_RGB,
        )
    } != 0
    {
        return Err(FrameDecodeError::Damaged(decoder.error()));
    }
    Ok(output)
}
