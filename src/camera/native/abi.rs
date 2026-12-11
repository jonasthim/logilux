//! Linux single-planar streaming ABI; checked against the installed C headers.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PixFormat {
    pub width: u32,
    pub height: u32,
    pub pixel_format: u32,
    pub field: u32,
    pub stride: u32,
    pub size_image: u32,
    pub colorspace: u32,
    pub private: u32,
    pub flags: u32,
    pub ycbcr_enc: u32,
    pub quantization: u32,
    pub transfer: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union FormatData {
    pub pixels: PixFormat,
    pub raw: [usize; 200 / std::mem::size_of::<usize>()],
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Format {
    pub kind: u32,
    pub data: FormatData,
}
#[repr(C)]
pub struct RequestBuffers {
    pub count: u32,
    pub kind: u32,
    pub memory: u32,
    pub capabilities: u32,
    pub flags: u8,
    pub reserved: [u8; 3],
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Timecode {
    pub kind: u32,
    pub flags: u32,
    pub frames: u8,
    pub seconds: u8,
    pub minutes: u8,
    pub hours: u8,
    pub userbits: [u8; 4],
}
#[repr(C)]
pub union BufferMemory {
    pub offset: u32,
    pub userptr: usize,
    pub planes: *mut libc::c_void,
    pub fd: i32,
}
#[repr(C)]
pub struct Buffer {
    pub index: u32,
    pub kind: u32,
    pub bytes_used: u32,
    pub flags: u32,
    pub field: u32,
    pub timestamp: libc::timeval,
    pub timecode: Timecode,
    pub sequence: u32,
    pub memory: u32,
    pub m: BufferMemory,
    pub length: u32,
    pub reserved: u32,
    pub request_fd: i32,
}
#[repr(C)]
pub struct FormatDesc {
    pub index: u32,
    pub kind: u32,
    pub flags: u32,
    pub description: [u8; 32],
    pub pixel_format: u32,
    pub mbus_code: u32,
    pub reserved: [u32; 3],
}
#[repr(C)]
pub struct FrameSize {
    pub index: u32,
    pub pixel_format: u32,
    pub kind: u32,
    pub data: [u32; 6],
    pub reserved: [u32; 2],
}
#[repr(C)]
pub struct FrameInterval {
    pub index: u32,
    pub pixel_format: u32,
    pub width: u32,
    pub height: u32,
    pub kind: u32,
    pub data: [u32; 6],
    pub reserved: [u32; 2],
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StreamParm {
    pub kind: u32,
    pub data: [u32; 50],
}

const fn ioc(direction: libc::c_ulong, number: u8, size: usize) -> libc::c_ulong {
    (direction << 30)
        | ((size as libc::c_ulong) << 16)
        | ((b'V' as libc::c_ulong) << 8)
        | number as libc::c_ulong
}
pub const ENUM_FMT: libc::c_ulong = ioc(3, 2, std::mem::size_of::<FormatDesc>());
pub const G_FMT: libc::c_ulong = ioc(3, 4, std::mem::size_of::<Format>());
pub const S_FMT: libc::c_ulong = ioc(3, 5, std::mem::size_of::<Format>());
pub const REQBUFS: libc::c_ulong = ioc(3, 8, std::mem::size_of::<RequestBuffers>());
pub const QUERYBUF: libc::c_ulong = ioc(3, 9, std::mem::size_of::<Buffer>());
pub const QBUF: libc::c_ulong = ioc(3, 15, std::mem::size_of::<Buffer>());
pub const DQBUF: libc::c_ulong = ioc(3, 17, std::mem::size_of::<Buffer>());
pub const STREAMON: libc::c_ulong = ioc(1, 18, std::mem::size_of::<u32>());
pub const STREAMOFF: libc::c_ulong = ioc(1, 19, std::mem::size_of::<u32>());
pub const G_PARM: libc::c_ulong = ioc(3, 21, std::mem::size_of::<StreamParm>());
pub const S_PARM: libc::c_ulong = ioc(3, 22, std::mem::size_of::<StreamParm>());
pub const ENUM_SIZES: libc::c_ulong = ioc(3, 74, std::mem::size_of::<FrameSize>());
pub const ENUM_INTERVALS: libc::c_ulong = ioc(3, 75, std::mem::size_of::<FrameInterval>());
pub const MJPG: u32 = u32::from_le_bytes(*b"MJPG");
pub const YUYV: u32 = u32::from_le_bytes(*b"YUYV");
pub const EXT_PIX_FORMAT: u32 = 0x00200000;
pub const TIME_PER_FRAME: u32 = 0x1000;
pub const PRIV_MAGIC: u32 = 0xfeedcafe;
