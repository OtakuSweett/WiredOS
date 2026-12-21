//! Pure Rust Linux V4L2 webcam capture via `ioctl` + `mmap` (zero GStreamer).
//! Supports `YUYV` (fast integer conversion) and `MJPEG` (via `image` crate)
//! and streams `[w:u32][h:u32][len:u32][BGRx]` frames to stdout.

use std::ffi::CString;
use std::io;
use std::ptr;

const V4L2_BUF_TYPE_VIDEO_CAPTURE: u32 = 1;
const V4L2_MEMORY_MMAP: u32 = 1;
const V4L2_CAP_VIDEO_CAPTURE: u32 = 0x0000_0001;
const V4L2_CAP_STREAMING: u32 = 0x0400_0000;

const V4L2_PIX_FMT_YUYV: u32 = u32::from_le_bytes(*b"YUYV");
const V4L2_PIX_FMT_MJPEG: u32 = u32::from_le_bytes(*b"MJPG");

const IOC_NRBITS: u32 = 8;
const IOC_TYPEBITS: u32 = 8;
const IOC_SIZEBITS: u32 = 14;
const IOC_NRSHIFT: u32 = 0;
const IOC_TYPESHIFT: u32 = IOC_NRSHIFT + IOC_NRBITS;
const IOC_SIZESHIFT: u32 = IOC_TYPESHIFT + IOC_TYPEBITS;
const IOC_DIRSHIFT: u32 = IOC_SIZESHIFT + IOC_SIZEBITS;
const IOC_WRITE: u32 = 1;
const IOC_READ: u32 = 2;

const fn ioc(dir: u32, ty: u8, nr: u8, size: usize) -> libc::c_ulong {
    ((dir << IOC_DIRSHIFT)
        | ((ty as u32) << IOC_TYPESHIFT)
        | ((nr as u32) << IOC_NRSHIFT)
        | ((size as u32) << IOC_SIZESHIFT)) as libc::c_ulong
}

const fn ior<T>(ty: u8, nr: u8) -> libc::c_ulong {
    ioc(IOC_READ, ty, nr, std::mem::size_of::<T>())
}

const fn iow<T>(ty: u8, nr: u8) -> libc::c_ulong {
    ioc(IOC_WRITE, ty, nr, std::mem::size_of::<T>())
}

const fn iowr<T>(ty: u8, nr: u8) -> libc::c_ulong {
    ioc(IOC_READ | IOC_WRITE, ty, nr, std::mem::size_of::<T>())
}

#[repr(C)]
struct V4l2Capability {
    driver: [u8; 16],
    card: [u8; 32],
    bus_info: [u8; 32],
    version: u32,
    capabilities: u32,
    device_caps: u32,
    reserved: [u32; 3],
}

#[repr(C)]
struct V4l2PixFormat {
    width: u32,
    height: u32,
    pixelformat: u32,
    field: u32,
    bytesperline: u32,
    sizeimage: u32,
    colorspace: u32,
    private_data: u32,
    flags: u32,
    ycbcr_enc: u32,
    quantization: u32,
    xfer_func: u32,
}

#[repr(C)]
struct V4l2Format {
    ty: u32,
    _pad: u32,
    fmt: [u8; 200],
}

#[repr(C)]
struct V4l2RequestBuffers {
    count: u32,
    ty: u32,
    memory: u32,
    capabilities: u32,
    flags: u8,
    reserved: [u8; 3],
}

#[repr(C)]
struct V4l2Buffer {
    index: u32,
    ty: u32,
    bytesused: u32,
    flags: u32,
    field: u32,
    timestamp: libc::timeval,
    timecode: [u32; 4],
    sequence: u32,
    memory: u32,
    m: u64,
    length: u32,
    reserved2: u32,
    request_fd: i32,
}

const VIDIOC_QUERYCAP: libc::c_ulong = ior::<V4l2Capability>(b'V', 0);
const VIDIOC_S_FMT: libc::c_ulong = iowr::<V4l2Format>(b'V', 5);
const VIDIOC_REQBUFS: libc::c_ulong = iowr::<V4l2RequestBuffers>(b'V', 8);
const VIDIOC_QUERYBUF: libc::c_ulong = iowr::<V4l2Buffer>(b'V', 9);
const VIDIOC_QBUF: libc::c_ulong = iowr::<V4l2Buffer>(b'V', 15);
const VIDIOC_DQBUF: libc::c_ulong = iowr::<V4l2Buffer>(b'V', 17);
const VIDIOC_STREAMON: libc::c_ulong = iow::<u32>(b'V', 18);
const VIDIOC_STREAMOFF: libc::c_ulong = iow::<u32>(b'V', 19);

struct MmapBuf {
    ptr: *mut libc::c_void,
    len: usize,
}

impl Drop for MmapBuf {
    fn drop(&mut self) {
        if !self.ptr.is_null() && self.ptr != libc::MAP_FAILED && self.len > 0 {
            unsafe {
                libc::munmap(self.ptr, self.len);
            }
        }
    }
}

struct Fd(libc::c_int);

impl Drop for Fd {
    fn drop(&mut self) {
        if self.0 >= 0 {
            unsafe {
                libc::close(self.0);
            }
        }
    }
}

fn clamp_u8(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

fn yuyv_to_bgrx(src: &[u8], w: u32, h: u32, out: &mut Vec<u8>) {
    let pixels = (w as usize) * (h as usize);
    out.resize(pixels * 4, 255);
    let pairs = (pixels / 2).min(src.len() / 4);
    for i in 0..pairs {
        let s = i * 4;
        let y0 = i32::from(src[s]);
        let u = i32::from(src[s + 1]) - 128;
        let y1 = i32::from(src[s + 2]);
        let v = i32::from(src[s + 3]) - 128;

        let r_off = (359 * v) >> 8;
        let g_off = (88 * u + 183 * v) >> 8;
        let b_off = (454 * u) >> 8;

        let d = i * 8;
        out[d] = clamp_u8(y0 + b_off);
        out[d + 1] = clamp_u8(y0 - g_off);
        out[d + 2] = clamp_u8(y0 + r_off);
        out[d + 3] = 255;

        out[d + 4] = clamp_u8(y1 + b_off);
        out[d + 5] = clamp_u8(y1 - g_off);
        out[d + 6] = clamp_u8(y1 + r_off);
        out[d + 7] = 255;
    }
}

fn try_set_format(fd: libc::c_int, pixfmt: u32) -> Option<(u32, u32, u32)> {
    let mut fmt = V4l2Format {
        ty: V4L2_BUF_TYPE_VIDEO_CAPTURE,
        _pad: 0,
        fmt: [0u8; 200],
    };
    let pix = V4l2PixFormat {
        width: 1280,
        height: 720,
        pixelformat: pixfmt,
        field: 0,
        bytesperline: 0,
        sizeimage: 0,
        colorspace: 0,
        private_data: 0,
        flags: 0,
        ycbcr_enc: 0,
        quantization: 0,
        xfer_func: 0,
    };
    unsafe {
        ptr::copy_nonoverlapping(
            (&raw const pix).cast::<u8>(),
            fmt.fmt.as_mut_ptr(),
            std::mem::size_of::<V4l2PixFormat>(),
        );
        if libc::ioctl(fd, VIDIOC_S_FMT, &mut fmt) < 0 {
            return None;
        }
        let got = ptr::read_unaligned(fmt.fmt.as_ptr().cast::<V4l2PixFormat>());
        if got.width == 0 || got.height == 0 {
            return None;
        }
        if got.pixelformat == V4L2_PIX_FMT_YUYV || got.pixelformat == V4L2_PIX_FMT_MJPEG {
            Some((got.width, got.height, got.pixelformat))
        } else {
            None
        }
    }
}

fn stream_device<F>(path: &str, mut on_frame: F) -> io::Result<()>
where
    F: FnMut(u32, u32, &[u8]) -> io::Result<()>,
{
    let cpath = CString::new(path).map_err(|_| io::Error::other("invalid device path"))?;
    let raw_fd = unsafe { libc::open(cpath.as_ptr(), libc::O_RDWR | libc::O_NONBLOCK) };
    if raw_fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let fd = Fd(raw_fd);

    let mut cap: V4l2Capability = unsafe { std::mem::zeroed() };
    if unsafe { libc::ioctl(fd.0, VIDIOC_QUERYCAP, &mut cap) } < 0 {
        return Err(io::Error::last_os_error());
    }
    let caps = if cap.device_caps != 0 {
        cap.device_caps
    } else {
        cap.capabilities
    };
    if (caps & V4L2_CAP_VIDEO_CAPTURE) == 0 || (caps & V4L2_CAP_STREAMING) == 0 {
        return Err(io::Error::other("device does not support V4L2 streaming"));
    }

    let (w, h, pixfmt) = try_set_format(fd.0, V4L2_PIX_FMT_YUYV)
        .or_else(|| try_set_format(fd.0, V4L2_PIX_FMT_MJPEG))
        .ok_or_else(|| io::Error::other("no supported V4L2 pixel format (YUYV/MJPEG)"))?;

    let mut req = V4l2RequestBuffers {
        count: 2,
        ty: V4L2_BUF_TYPE_VIDEO_CAPTURE,
        memory: V4L2_MEMORY_MMAP,
        capabilities: 0,
        flags: 0,
        reserved: [0; 3],
    };
    if unsafe { libc::ioctl(fd.0, VIDIOC_REQBUFS, &mut req) } < 0 || req.count == 0 {
        return Err(io::Error::other("VIDIOC_REQBUFS failed"));
    }

    let mut bufs: Vec<MmapBuf> = Vec::with_capacity(req.count as usize);
    for i in 0..req.count {
        let mut buf: V4l2Buffer = unsafe { std::mem::zeroed() };
        buf.ty = V4L2_BUF_TYPE_VIDEO_CAPTURE;
        buf.memory = V4L2_MEMORY_MMAP;
        buf.index = i;
        if unsafe { libc::ioctl(fd.0, VIDIOC_QUERYBUF, &mut buf) } < 0 {
            return Err(io::Error::other("VIDIOC_QUERYBUF failed"));
        }
        let ptr = unsafe {
            libc::mmap(
                ptr::null_mut(),
                buf.length as usize,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd.0,
                buf.m as libc::off_t,
            )
        };
        if ptr == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        bufs.push(MmapBuf {
            ptr,
            len: buf.length as usize,
        });
        if unsafe { libc::ioctl(fd.0, VIDIOC_QBUF, &mut buf) } < 0 {
            return Err(io::Error::other("VIDIOC_QBUF failed"));
        }
    }

    let mut ty = V4L2_BUF_TYPE_VIDEO_CAPTURE;
    if unsafe { libc::ioctl(fd.0, VIDIOC_STREAMON, &mut ty) } < 0 {
        return Err(io::Error::other("VIDIOC_STREAMON failed"));
    }

    let mut bgrx = Vec::with_capacity((w as usize) * (h as usize) * 4);
    let mut pfd = libc::pollfd {
        fd: fd.0,
        events: libc::POLLIN,
        revents: 0,
    };

    let result = loop {
        let pr = unsafe { libc::poll(&mut pfd, 1, 2000) };
        if pr < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            break Err(err);
        }
        if pr == 0 {
            continue;
        }
        let mut buf: V4l2Buffer = unsafe { std::mem::zeroed() };
        buf.ty = V4L2_BUF_TYPE_VIDEO_CAPTURE;
        buf.memory = V4L2_MEMORY_MMAP;
        if unsafe { libc::ioctl(fd.0, VIDIOC_DQBUF, &mut buf) } < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::WouldBlock {
                continue;
            }
            break Err(err);
        }
        let idx = buf.index as usize;
        if let Some(mb) = bufs.get(idx) {
            let used = (buf.bytesused as usize).min(mb.len);
            let slice = unsafe { std::slice::from_raw_parts(mb.ptr.cast::<u8>(), used) };
            let write_res = if pixfmt == V4L2_PIX_FMT_YUYV {
                yuyv_to_bgrx(slice, w, h, &mut bgrx);
                on_frame(w, h, &bgrx)
            } else if let Ok(img) =
                image::load_from_memory_with_format(slice, image::ImageFormat::Jpeg)
            {
                let rgba = img.to_rgba8();
                let (iw, ih) = rgba.dimensions();
                bgrx.clear();
                bgrx.reserve((iw as usize) * (ih as usize) * 4);
                for px in rgba.pixels() {
                    bgrx.extend_from_slice(&[px[2], px[1], px[0], 255]);
                }
                on_frame(iw, ih, &bgrx)
            } else {
                Ok(())
            };
            if write_res.is_err() {
                let _ = unsafe { libc::ioctl(fd.0, VIDIOC_QBUF, &mut buf) };
                break Ok(());
            }
        }
        if unsafe { libc::ioctl(fd.0, VIDIOC_QBUF, &mut buf) } < 0 {
            break Err(io::Error::other("VIDIOC_QBUF failed"));
        }
    };

    unsafe {
        let _ = libc::ioctl(fd.0, VIDIOC_STREAMOFF, &mut ty);
    }
    result
}

pub fn run_camera_feed<F>(mut on_frame: F) -> io::Result<()>
where
    F: FnMut(u32, u32, &[u8]) -> io::Result<()>,
{
    let mut last_err = io::Error::new(io::ErrorKind::NotFound, "no /dev/video* capture device");
    for idx in 0..10 {
        let path = format!("/dev/video{idx}");
        if !std::path::Path::new(&path).exists() {
            continue;
        }
        match stream_device(&path, &mut on_frame) {
            Ok(()) => return Ok(()),
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}
