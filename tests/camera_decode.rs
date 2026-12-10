use image::{ExtendedColorType, codecs::jpeg::JpegEncoder};
use logilux::camera::decode::{
    ColorEncoding, ColorRange, MAX_INPUT_BYTES, PixelFormat, VideoFormat, decode,
    preview_dimensions,
};
use uuid::Uuid;

fn format(width: u32, height: u32) -> VideoFormat {
    VideoFormat {
        width,
        height,
        stride: width.saturating_mul(2),
        pixel_format: PixelFormat::Yuyv,
        encoding: ColorEncoding::Bt601,
        range: ColorRange::Limited,
    }
}
fn jpeg(width: u32, height: u32, pixels: &[u8], color: ExtendedColorType) -> Vec<u8> {
    let mut bytes = vec![];
    JpegEncoder::new_with_quality(&mut bytes, 100)
        .encode(pixels, width, height, color)
        .unwrap();
    bytes
}
fn run(
    format: VideoFormat,
    input: &[u8],
) -> logilux::error::Result<logilux::camera::frame::RgbFrame> {
    decode(format, input, Uuid::from_u128(42), 7)
}

#[test]
fn yuyv_601_709_full_limited_match_color_goldens() {
    // Independent literals from the kernel's 601/709 Y'CbCr equations.
    for (encoding, range, expected) in [
        (
            ColorEncoding::Bt601,
            ColorRange::Full,
            [173, 90, 0, 255, 190, 62],
        ),
        (
            ColorEncoding::Bt601,
            ColorRange::Limited,
            [181, 86, 0, 255, 203, 57],
        ),
        (
            ColorEncoding::Bt709,
            ColorRange::Full,
            [182, 90, 0, 255, 190, 55],
        ),
        (
            ColorEncoding::Bt709,
            ColorRange::Limited,
            [191, 87, 0, 255, 203, 49],
        ),
    ] {
        let frame = run(
            VideoFormat {
                encoding,
                range,
                ..format(2, 1)
            },
            &[100, 50, 200, 180],
        )
        .unwrap();
        assert_eq!(frame.rgb, expected, "{encoding:?}/{range:?}");
        assert_eq!((frame.session_id, frame.sequence), (Uuid::from_u128(42), 7));
    }
}

#[test]
fn yuyv_black_white_and_padding_do_not_become_pixels() {
    for encoding in [ColorEncoding::Bt601, ColorEncoding::Bt709] {
        for (range, black, white) in [(ColorRange::Limited, 16, 235), (ColorRange::Full, 0, 255)] {
            let f = VideoFormat {
                stride: 8,
                encoding,
                range,
                ..format(2, 2)
            };
            // Last-row padding is not required by bytesused.
            let data = [
                black, 128, white, 128, 99, 1, 200, 7, white, 128, black, 128,
            ];
            assert_eq!(
                run(f, &data).unwrap().rgb,
                [0, 0, 0, 255, 255, 255, 255, 255, 255, 0, 0, 0]
            );
        }
    }
}

#[test]
fn invalid_sizes_stride_input_and_identity_fail_without_panicking() {
    for f in [
        format(0, 2),
        format(2, 0),
        format(3, 1),
        format(4097, 2),
        format(4096, 4096),
        VideoFormat {
            stride: 3,
            ..format(2, 1)
        },
        VideoFormat {
            stride: u32::MAX,
            ..format(2, 2)
        },
        VideoFormat {
            stride: u32::MAX,
            ..format(2, 1)
        },
    ] {
        assert!(run(f, &[16, 128, 235, 128]).is_err(), "{f:?}");
    }
    assert!(run(format(2, 1), &[16, 128, 235]).is_err());
    assert!(run(format(2, 1), &vec![0; MAX_INPUT_BYTES + 1]).is_err());
    assert!(decode(format(2, 1), &[16, 128, 235, 128], Uuid::nil(), 1).is_err());
    assert!(decode(format(2, 1), &[16, 128, 235, 128], Uuid::from_u128(42), 0).is_err());
}

#[test]
fn downsampling_blends_adjacent_pixels_instead_of_aliasing() {
    let data = [16, 128, 235, 128].repeat(3840);
    let frame = run(format(3840, 2), &data).unwrap();
    assert_eq!((frame.width, frame.height), (1920, 1));
    assert!(frame.rgb.iter().all(|v| *v == 128));
}

#[test]
fn jpeg_rgb_and_grayscale_produce_tight_rgb() {
    for (color, pixel, components) in [
        (ExtendedColorType::Rgb8, vec![28, 91, 183], 3),
        (ExtendedColorType::L8, vec![123], 1),
    ] {
        let pixels = pixel.repeat(64);
        let bytes = jpeg(8, 8, &pixels, color);
        let f = VideoFormat {
            pixel_format: PixelFormat::Mjpeg,
            stride: 0,
            ..format(8, 8)
        };
        let frame = run(f, &bytes).unwrap();
        assert_eq!((frame.width, frame.height, frame.rgb.len()), (8, 8, 192));
        for actual in frame.rgb.as_chunks::<3>().0 {
            for (c, value) in actual.iter().enumerate() {
                let expected = pixel[if components == 1 { 0 } else { c }];
                assert!(value.abs_diff(expected) <= 3, "{actual:?}/{pixel:?}");
            }
        }
    }
}

#[test]
fn jpeg_negotiation_corruption_and_oversized_headers_are_rejected() {
    let f = VideoFormat {
        pixel_format: PixelFormat::Mjpeg,
        stride: 0,
        ..format(8, 8)
    };
    let good = jpeg(8, 8, &[128; 8 * 8 * 3], ExtendedColorType::Rgb8);
    for bytes in [&[][..], b"not a jpeg", &good[..20]] {
        assert!(run(f, bytes).is_err());
    }
    assert!(run(VideoFormat { width: 10, ..f }, &good).is_err());
    // Rewrite dimensions in a generated baseline header; rejection must precede pixel decoding.
    let mut oversized = good.clone();
    let sof = oversized
        .windows(2)
        .position(|w| w == [0xff, 0xc0])
        .unwrap();
    oversized[sof + 5..sof + 7].copy_from_slice(&u16::MAX.to_be_bytes());
    oversized[sof + 7..sof + 9].copy_from_slice(&u16::MAX.to_be_bytes());
    assert!(run(f, &oversized).is_err());
    assert!(run(f, &vec![0; MAX_INPUT_BYTES + 1]).is_err());
}

#[test]
fn jpeg_scan_truncation_is_rejected_but_complete_frames_allow_buffer_padding() {
    let f = VideoFormat {
        pixel_format: PixelFormat::Mjpeg,
        stride: 0,
        ..format(64, 64)
    };
    let mut pixels = Vec::new();
    for y in 0..64_u8 {
        for x in 0..64_u8 {
            pixels.extend_from_slice(&[
                x.wrapping_mul(17).wrapping_add(y.wrapping_mul(3)),
                y.wrapping_mul(19).wrapping_add(x.wrapping_mul(5)),
                x.wrapping_mul(7).wrapping_add(y.wrapping_mul(11)),
            ]);
        }
    }
    let good = jpeg(64, 64, &pixels, ExtendedColorType::Rgb8);
    let expected = run(f, &good).unwrap().rgb;
    let mut padded = good.clone();
    padded.extend_from_slice(&[0; 32]);
    assert_eq!(run(f, &padded).unwrap().rgb, expected);
    let sos = good.windows(2).position(|w| w == [0xff, 0xda]).unwrap();
    let scan = sos + 2 + usize::from(u16::from_be_bytes([good[sos + 2], good[sos + 3]]));
    assert!(good.len() > scan + 16);
    let mut accepted = Vec::new();
    for cut in [scan + 1, scan + (good.len() - scan) / 2, good.len() - 2] {
        for append_eoi in [false, true] {
            // Replacing an already complete final EOI is a valid JPEG.
            if append_eoi && cut == good.len() - 2 {
                continue;
            }
            let mut truncated = good[..cut].to_vec();
            if append_eoi {
                truncated.extend_from_slice(&[0xff, 0xd9]);
            }
            if run(f, &truncated).is_ok() {
                accepted.push((cut, append_eoi));
            }
        }
    }
    assert!(
        accepted.is_empty(),
        "Accepted truncated JPEG scans: {accepted:?}"
    );
}

#[test]
fn small_rgb_jpegs_do_not_accept_a_single_byte_as_a_complete_scan() {
    for size in [1, 8] {
        let f = VideoFormat {
            pixel_format: PixelFormat::Mjpeg,
            stride: 0,
            ..format(size, size)
        };
        let good = jpeg(
            size,
            size,
            &[30, 90, 160].repeat((size * size) as usize),
            ExtendedColorType::Rgb8,
        );
        assert_eq!(run(f, &good).unwrap().rgb.len(), (size * size * 3) as usize);
        let sos = good.windows(2).position(|w| w == [0xff, 0xda]).unwrap();
        let scan = sos + 2 + usize::from(u16::from_be_bytes([good[sos + 2], good[sos + 3]]));
        let mut truncated = good[..scan + 1].to_vec();
        truncated.extend_from_slice(&[0xff, 0xd9]);
        assert!(
            run(f, &truncated).is_err(),
            "Accepted {size}x{size} truncated scan"
        );
    }
}

#[test]
fn mjpeg_standard_huffman_tables_may_be_omitted() {
    let f = VideoFormat {
        pixel_format: PixelFormat::Mjpeg,
        stride: 0,
        ..format(8, 8)
    };
    let good = jpeg(8, 8, &[30, 90, 160].repeat(64), ExtendedColorType::Rgb8);
    let mut without_tables = good[..2].to_vec();
    let mut cursor = 2;
    let mut removed = 0;
    loop {
        assert_eq!(good[cursor], 0xff);
        if good[cursor + 1] == 0xda {
            without_tables.extend_from_slice(&good[cursor..]);
            break;
        }
        let length = usize::from(u16::from_be_bytes([good[cursor + 2], good[cursor + 3]]));
        let end = cursor + 2 + length;
        if good[cursor + 1] == 0xc4 {
            removed += 1;
        } else {
            without_tables.extend_from_slice(&good[cursor..end]);
        }
        cursor = end;
    }
    assert!(removed > 0);
    assert_eq!(
        run(f, &good).unwrap().rgb,
        run(f, &without_tables).unwrap().rgb
    );
}

#[test]
fn resize_preserves_aspect_bounds_and_generated_image() {
    for (input, expected) in [
        ((3840, 2160), (1920, 1080)),
        ((4096, 2160), (1920, 1012)),
        ((2160, 4096), (569, 1080)),
        ((640, 480), (640, 480)),
    ] {
        assert_eq!(preview_dimensions(input.0, input.1).unwrap(), expected);
    }
    for (w, h) in [(0, 1), (4097, 1), (4096, 4096), (u32::MAX, u32::MAX)] {
        assert!(preview_dimensions(w, h).is_err());
    }
    let bytes = jpeg(
        2048,
        16,
        &[40, 90, 160].repeat(2048 * 16),
        ExtendedColorType::Rgb8,
    );
    let f = VideoFormat {
        pixel_format: PixelFormat::Mjpeg,
        stride: 0,
        ..format(2048, 16)
    };
    let frame = run(f, &bytes).unwrap();
    assert_eq!(
        (frame.width, frame.height, frame.rgb.len()),
        (1920, 15, 1920 * 15 * 3)
    );
    assert!(
        frame
            .rgb
            .as_chunks::<3>()
            .0
            .iter()
            .all(|p| p[0].abs_diff(40) <= 3 && p[1].abs_diff(90) <= 3 && p[2].abs_diff(160) <= 3)
    );
}
