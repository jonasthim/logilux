mod abi;
mod interval;
mod io;
use crate::{
    camera::decode::{
        ColorEncoding, ColorRange, MAX_INPUT_BYTES, PixelFormat, VideoFormat, preview_dimensions,
    },
    error::{Error, Result},
};
use abi::{MJPG, PixFormat, YUYV};
pub use io::NativeStreamIo;

pub(crate) const MAX_PREVIEW_RESOLUTIONS: usize = 512;

/// A capture resolution advertised by the selected V4L2 camera.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(deny_unknown_fields)]
pub struct PreviewResolution {
    pub width: u32,
    pub height: u32,
}
impl PreviewResolution {
    pub fn validate(self) -> Result<()> {
        preview_dimensions(self.width, self.height).map(|_| ())
    }
}

/// Exact V4L2 time per frame, in seconds.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(deny_unknown_fields)]
pub struct PreviewFrameInterval {
    pub numerator: u32,
    pub denominator: u32,
}
impl PreviewFrameInterval {
    pub fn validate(self) -> Result<()> {
        if self.numerator == 0 || self.denominator == 0 {
            return Err(Error::Protocol("Invalid preview frame interval".into()));
        }
        Ok(())
    }
    pub fn frames_per_second(self) -> f64 {
        f64::from(self.denominator) / f64::from(self.numerator)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PreviewSelection {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<PreviewResolution>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_interval: Option<PreviewFrameInterval>,
}
impl PreviewSelection {
    pub fn validate(self) -> Result<()> {
        if let Some(resolution) = self.resolution {
            resolution.validate()?;
        }
        if let Some(interval) = self.frame_interval {
            interval.validate()?;
            if self.resolution.is_none() {
                return Err(Error::Protocol(
                    "Choose a preview resolution before setting a frame rate".into(),
                ));
            }
        }
        Ok(())
    }
}

pub(crate) const MAX_PREVIEW_INTERVALS: usize = 256;

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewInventory {
    pub resolutions: Vec<PreviewResolution>,
    pub intervals: Vec<PreviewFrameInterval>,
}
impl PreviewInventory {
    pub(crate) fn valid_for(&self, resolution: Option<PreviewResolution>) -> bool {
        self.resolutions.len() <= MAX_PREVIEW_RESOLUTIONS
            && self.resolutions.iter().all(|mode| mode.validate().is_ok())
            && self.resolutions.windows(2).all(|pair| pair[0] < pair[1])
            && self.intervals.len() <= MAX_PREVIEW_INTERVALS
            && self
                .intervals
                .iter()
                .all(|interval| interval.validate().is_ok())
            && self.intervals.windows(2).all(|pair| pair[0] < pair[1])
            && (self.intervals.is_empty()
                || resolution.is_some_and(|chosen| self.resolutions.contains(&chosen)))
    }
}

#[derive(Clone, Copy)]
enum SizeSelection {
    Automatic,
    Exact(PreviewResolution),
    Inventory,
}

#[derive(Clone, Copy, Debug)]
struct Mode {
    width: u32,
    height: u32,
    fourcc: u32,
}
fn unavailable(s: &str) -> Error {
    Error::Unavailable(s.into())
}
fn supported_mode(mode: Mode) -> bool {
    preview_dimensions(mode.width, mode.height).is_ok()
        && (mode.fourcc == MJPG || (mode.fourcc == YUYV && mode.width.is_multiple_of(2)))
}
fn ranked_modes(modes: &[Mode]) -> Result<Vec<Mode>> {
    let mut ranked: Vec<_> = modes
        .iter()
        .copied()
        .filter(|m| supported_mode(*m))
        .collect();
    ranked.sort_by_key(|m| {
        (
            m.width.abs_diff(1280) + m.height.abs_diff(720),
            m.fourcc != MJPG,
            m.width,
            m.height,
            m.fourcc,
        )
    });
    ranked.dedup_by_key(|m| (m.width, m.height, m.fourcc));
    ranked.truncate(16);
    if ranked.is_empty() {
        return Err(unavailable(
            "Camera exposes no supported MJPEG/YUYV preview mode",
        ));
    }
    Ok(ranked)
}
fn stepped(target: u32, min: u32, max: u32, step: u32) -> Result<u32> {
    if min == 0 || max < min || step == 0 {
        return Err(unavailable("Camera mode range is invalid"));
    }
    let chosen = target.clamp(min, max);
    Ok(min + (chosen - min) / step * step)
}
fn pixel_format(mut p: PixFormat, extended: bool) -> Result<VideoFormat> {
    // The kernel defines these bytes as undefined unless both conditions hold.
    if !extended || p.private != abi::PRIV_MAGIC {
        p.ycbcr_enc = 0;
        p.quantization = 0;
        p.transfer = 0;
    }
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
        let chosen = super::ranked_modes(&modes).unwrap()[0];
        assert_eq!(
            (chosen.width, chosen.height, chosen.fourcc),
            (1280, 720, MJPG)
        );
        assert!(
            super::ranked_modes(&[super::Mode {
                width: 4097,
                height: 480,
                fourcc: YUYV
            }])
            .is_err()
        );
        let many: Vec<_> = (0..64)
            .flat_map(|i| {
                [super::Mode {
                    width: 1280 + i * 2,
                    height: 720,
                    fourcc: MJPG,
                }; 2]
            })
            .collect();
        assert_eq!(super::ranked_modes(&many).unwrap().len(), 16);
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
            private: 0xfeedcafe,
            flags: 0,
            ycbcr_enc: 0,
            quantization: 0,
            transfer: 0,
        };
        let actual = super::pixel_format(p, true).unwrap();
        assert_eq!(
            (actual.width, actual.height, actual.encoding, actual.range),
            (640, 480, ColorEncoding::Bt709, ColorRange::Limited)
        );
        p.ycbcr_enc = 1;
        p.quantization = 1;
        assert_eq!(
            super::pixel_format(p, true).unwrap().encoding,
            ColorEncoding::Bt601
        );
        assert_eq!(
            super::pixel_format(p, true).unwrap().range,
            ColorRange::Full
        );
        p.pixel_format = MJPG;
        p.stride = 0;
        p.colorspace = 7;
        p.ycbcr_enc = 0;
        p.quantization = 0;
        assert_eq!(
            super::pixel_format(p, true).unwrap().pixel_format,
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
            assert!(super::pixel_format(bad, true).is_err());
        }
    }
    #[test]
    fn undefined_extended_color_fields_use_base_colorspace_defaults() {
        use crate::camera::decode::{ColorEncoding, ColorRange};
        for (colorspace, encoding, range) in [
            (3, ColorEncoding::Bt709, ColorRange::Limited),
            (7, ColorEncoding::Bt601, ColorRange::Full),
        ] {
            for (supported, private) in [(false, 0), (false, 0xfeedcafe), (true, 0)] {
                let pixels = PixFormat {
                    width: 640,
                    height: 480,
                    pixel_format: YUYV,
                    field: 1,
                    stride: 1280,
                    size_image: 614400,
                    colorspace,
                    private,
                    flags: u32::MAX,
                    ycbcr_enc: u32::MAX,
                    quantization: u32::MAX,
                    transfer: u32::MAX,
                };
                let actual = super::pixel_format(pixels, supported)
                    .expect("undefined extension bytes must be ignored");
                assert_eq!((actual.encoding, actual.range), (encoding, range));
                let valid = PixFormat {
                    private: 0xfeedcafe,
                    ..pixels
                };
                assert!(
                    super::pixel_format(valid, true).is_err(),
                    "valid unsupported metadata must still be rejected"
                );
            }
        }
        let explicit = PixFormat {
            width: 640,
            height: 480,
            pixel_format: YUYV,
            field: 1,
            stride: 1280,
            size_image: 614400,
            colorspace: 3,
            private: 0xfeedcafe,
            flags: 0,
            ycbcr_enc: 1,
            quantization: 1,
            transfer: 1,
        };
        let actual = super::pixel_format(explicit, true).unwrap();
        assert_eq!(
            (actual.encoding, actual.range),
            (ColorEncoding::Bt601, ColorRange::Full)
        );
        let unsupported = super::pixel_format(explicit, false).unwrap();
        assert_eq!(
            (unsupported.encoding, unsupported.range),
            (ColorEncoding::Bt709, ColorRange::Limited)
        );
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
            "interval_min":offset_of!(FrameInterval,data),
            "interval_max":offset_of!(FrameInterval,data)+8,
            "interval_step":offset_of!(FrameInterval,data)+16,
            "stream_interval":offset_of!(StreamParm,data)+8,"timeperframe":TIME_PER_FRAME,
            "querycap":crate::camera::QUERY_CAP,"g_fmt":G_FMT,"s_fmt":S_FMT,"reqbufs":REQBUFS,"querybuf":QUERYBUF,
            "qbuf":QBUF,"dqbuf":DQBUF,"streamon":STREAMON,"streamoff":STREAMOFF,
            "enum_fmt":ENUM_FMT,"enum_sizes":ENUM_SIZES,"enum_intervals":ENUM_INTERVALS,
            "g_parm":G_PARM,"s_parm":S_PARM,"ext_pix_format":EXT_PIX_FORMAT,"priv_magic":PRIV_MAGIC
        });
        assert_eq!(actual, expected);
    }
}
