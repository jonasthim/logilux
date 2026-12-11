//! SPA chunk offset is modulo capacity; size is clamped before any mapped read.
//! Buffer ABI is shared by0.3.48 and current headers. The newer EMPTY flag uses
//! the previously unused bit1; refer to SPA's buffer.h, not a newer binding field.
use logilux::error::{Error, Result};
pub struct Span {
    pub offset: usize,
    pub size: usize,
    pub silence: bool,
}
pub fn span(
    capacity: u32,
    offset: u32,
    size: u32,
    stride: i32,
    flags: i32,
    frame_bytes: usize,
) -> Result<Span> {
    if capacity == 0
        || !matches!(frame_bytes, 4 | 8 | 24 | 32)
        || flags & 1 != 0
        || stride != 0 && stride != frame_bytes as i32
    {
        return Err(Error::Protocol(
            "Capture chunk layout or flags are invalid".into(),
        ));
    }
    let offset = (offset % capacity) as usize;
    let size = (size as usize).min(capacity as usize - offset);
    if size > 65536 || !size.is_multiple_of(frame_bytes) {
        return Err(Error::Protocol(
            "Capture chunk size is oversized or incomplete".into(),
        ));
    }
    Ok(Span {
        offset,
        size,
        silence: flags & 2 != 0,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wrapped_offsets_and_clamped_sizes_follow_the_spa_contract() {
        let a = span(16, 18, 4, 4, 0, 4).unwrap();
        assert_eq!((a.offset, a.size, a.silence), (2, 4, false));
        let b = span(16, 20, 200, 0, 0, 4).unwrap();
        assert_eq!((b.offset, b.size), (4, 12));
    }
    #[test]
    fn corrupted_unaligned_oversized_and_wrong_stride_chunks_reject() {
        for (capacity, offset, size, stride, flags) in [
            (0, 0, 0, 4, 0),
            (131072, 0, 65540, 4, 0),
            (16, 0, 3, 4, 0),
            (16, 0, 8, 8, 0),
            (16, 0, 8, 4, 1),
        ] {
            assert!(span(capacity, offset, size, stride, flags, 4).is_err());
        }
    }
    #[test]
    fn empty_chunk_flag_is_neutral_audio_without_reading_mapped_contents() {
        assert!(span(16, 0, 8, 4, 2, 4).unwrap().silence);
    }
}
