mod abi;
mod io;
use crate::{
    camera::decode::{
        ColorEncoding, ColorRange, MAX_INPUT_BYTES, PixelFormat, VideoFormat, preview_dimensions,
    },
    error::{Error, Result},
};
use abi::{MJPG, PixFormat, YUYV};
pub use io::NativeStreamIo;

#[derive(Clone, Copy, Debug)]
struct Mode {
    width: u32,
    height: u32,
    fourcc: u32,
}
fn unavailable(s: &str) -> Error {
    Error::Unavailable(s.into())
}
fn choose_mode(modes: &[Mode]) -> Result<Mode> {
    modes
        .iter()
        .copied()
        .filter(|m| {
            preview_dimensions(m.width, m.height).is_ok()
                && (m.fourcc == MJPG || (m.fourcc == YUYV && m.width.is_multiple_of(2)))
        })
        .min_by_key(|m| {
            (
                m.width.abs_diff(1280) + m.height.abs_diff(720),
                m.fourcc != MJPG,
            )
        })
        .ok_or_else(|| unavailable("Camera exposes no supported MJPEG/YUYV preview mode"))
}
fn stepped(target: u32, min: u32, max: u32, step: u32) -> Result<u32> {
    if min == 0 || max < min || step == 0 {
        return Err(unavailable("Camera mode range is invalid"));
    }
    let chosen = target.clamp(min, max);
    Ok(min + (chosen - min) / step * step)
}
fn pixel_format(p: PixFormat) -> Result<VideoFormat> {
    if p.field != 1
        || p.size_image == 0
        || p.size_image as usize > MAX_INPUT_BYTES
        || p.transfer > 2
    {
        return Err(unavailable(
            "Camera negotiated an unsupported field or image size",
        ));
    }
    let pixel_format = match p.pixel_format {
        MJPG => PixelFormat::Mjpeg,
        YUYV => PixelFormat::Yuyv,
        _ => return Err(unavailable("Camera negotiated an unsupported pixel format")),
    };
    // Resolve only the common encodings supported by the RGB converter.
    let encoding = if pixel_format == PixelFormat::Mjpeg {
        ColorEncoding::Bt601
    } else {
        if !matches!(p.colorspace, 0 | 1 | 3 | 7 | 8) {
            return Err(unavailable("Camera color space is unsupported"));
        }
        match p.ycbcr_enc {
            0 if p.colorspace == 3 => ColorEncoding::Bt709,
            0 | 1 => ColorEncoding::Bt601,
            2 => ColorEncoding::Bt709,
            _ => return Err(unavailable("Camera YCbCr encoding is unsupported")),
        }
    };
    let range = match p.quantization {
        0 if p.colorspace == 7 => ColorRange::Full,
        0 | 2 => ColorRange::Limited,
        1 => ColorRange::Full,
        _ => return Err(unavailable("Camera quantization is unsupported")),
    };
    let f = VideoFormat {
        width: p.width,
        height: p.height,
        stride: p.stride,
        pixel_format,
        encoding,
        range,
    };
    f.validate()?;
    if pixel_format == PixelFormat::Yuyv && (p.size_image as usize) < f.required_bytes()? {
        return Err(unavailable(
            "Camera image size is shorter than its row layout",
        ));
    }
    Ok(f)
}

#[cfg(test)]
mod tests {
    use super::abi::*;
    #[test]
    fn modes_respect_advertised_bounds_and_prefer_720p() {
        let modes = [
            super::Mode {
                width: 640,
                height: 480,
                fourcc: YUYV,
            },
            super::Mode {
                width: 1280,
                height: 720,
                fourcc: YUYV,
            },
            super::Mode {
                width: 1280,
                height: 720,
                fourcc: MJPG,
            },
        ];
        let chosen = super::choose_mode(&modes).unwrap();
        assert_eq!(
            (chosen.width, chosen.height, chosen.fourcc),
            (1280, 720, MJPG)
        );
        assert!(
            super::choose_mode(&[super::Mode {
                width: 4097,
                height: 480,
                fourcc: YUYV
            }])
            .is_err()
        );
        assert_eq!(super::stepped(1280, 640, 1920, 256).unwrap(), 1152);
        assert!(super::stepped(1280, 640, 1920, 0).is_err());
    }
    #[test]
    fn negotiated_format_uses_actual_dimensions_and_explicit_color_metadata() {
        use crate::camera::decode::{ColorEncoding, ColorRange, PixelFormat};
        let mut p = PixFormat {
            width: 640,
            height: 480,
            pixel_format: YUYV,
            field: 1,
            stride: 1280,
            size_image: 614400,
            colorspace: 3,
            private: 0,
            flags: 0,
            ycbcr_enc: 0,
            quantization: 0,
            transfer: 0,
        };
        let actual = super::pixel_format(p).unwrap();
        assert_eq!(
            (actual.width, actual.height, actual.encoding, actual.range),
            (640, 480, ColorEncoding::Bt709, ColorRange::Limited)
        );
        p.ycbcr_enc = 1;
        p.quantization = 1;
        assert_eq!(
            super::pixel_format(p).unwrap().encoding,
            ColorEncoding::Bt601
        );
        assert_eq!(super::pixel_format(p).unwrap().range, ColorRange::Full);
        p.pixel_format = MJPG;
        p.stride = 0;
        p.colorspace = 7;
        p.ycbcr_enc = 0;
        p.quantization = 0;
        assert_eq!(
            super::pixel_format(p).unwrap().pixel_format,
            PixelFormat::Mjpeg
        );
        for bad in [
            PixFormat {
                pixel_format: 0,
                ..p
            },
            PixFormat { field: 2, ..p },
            PixFormat { size_image: 0, ..p },
            PixFormat {
                size_image: 16 * 1024 * 1024 + 1,
                ..p
            },
            PixFormat { width: 4097, ..p },
            PixFormat {
                transfer: u32::MAX,
                ..p
            },
            PixFormat {
                pixel_format: YUYV,
                stride: 1280,
                colorspace: 10,
                ..p
            },
            PixFormat {
                pixel_format: YUYV,
                stride: 1280,
                ycbcr_enc: 6,
                ..p
            },
            PixFormat {
                pixel_format: YUYV,
                stride: 1280,
                quantization: 3,
                ..p
            },
        ] {
            assert!(super::pixel_format(bad).is_err());
        }
    }
    #[test]
    fn streaming_abi_matches_installed_linux_headers() {
        use std::{
            mem::{offset_of, size_of},
            process::Command,
        };
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("v4l2-abi");
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/v4l2_preview_abi.c");
        assert!(
            Command::new("cc")
                .args(["-Wall", "-Werror"])
                .arg(source)
                .arg("-o")
                .arg(&output)
                .status()
                .unwrap()
                .success()
        );
        let run = Command::new(output).output().unwrap();
        assert!(run.status.success());
        let expected: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
        let actual = serde_json::json!({
            "format":size_of::<Format>(),"fmt_offset":offset_of!(Format,data),"pix_format":size_of::<PixFormat>(),
            "buffer":size_of::<Buffer>(),"buffer_memory_offset":offset_of!(Buffer,memory),
            "buffer_m_offset":offset_of!(Buffer,m),"buffer_length_offset":offset_of!(Buffer,length),
            "requestbuffers":size_of::<RequestBuffers>(),"capability":size_of::<crate::camera::Capability>(),
            "fmtdesc":size_of::<FormatDesc>(),"frmsizeenum":size_of::<FrameSize>(),
            "frmivalenum":size_of::<FrameInterval>(),"streamparm":size_of::<StreamParm>(),
            "querycap":crate::camera::QUERY_CAP,"g_fmt":G_FMT,"s_fmt":S_FMT,"reqbufs":REQBUFS,"querybuf":QUERYBUF,
            "qbuf":QBUF,"dqbuf":DQBUF,"streamon":STREAMON,"streamoff":STREAMOFF,
            "enum_fmt":ENUM_FMT,"enum_sizes":ENUM_SIZES,"enum_intervals":ENUM_INTERVALS,
            "g_parm":G_PARM,"s_parm":S_PARM
        });
        assert_eq!(actual, expected);
    }
}
