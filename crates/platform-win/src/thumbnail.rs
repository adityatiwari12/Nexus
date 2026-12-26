#![expect(unsafe_code, reason = "Windows shell, GDI and imaging APIs")]

use std::{
    ffi::c_void, io, marker::PhantomData, os::windows::ffi::OsStrExt, path::Path, ptr::null,
};

use windows::{
    Win32::{
        Foundation::SIZE,
        Graphics::{
            Gdi::{
                BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS,
                DeleteDC, DeleteObject, GetDIBits, GetObjectW, HBITMAP,
            },
            Imaging::{
                CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_ContainerFormatPng,
                GUID_WICPixelFormat24bppBGR, GUID_WICPixelFormat32bppBGRA, IWICImagingFactory,
                WICBitmapEncoderNoCache,
            },
        },
        Storage::EnhancedStorage::PKEY_Media_Duration,
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
            CoCreateInstance, CoInitializeEx, CoUninitialize, STREAM_SEEK_END, STREAM_SEEK_SET,
        },
        UI::Shell::{
            IShellItem2, IShellItemImageFactory, SHCreateItemFromParsingName, SHCreateMemStream,
            SIIGBF, SIIGBF_INCACHEONLY, SIIGBF_THUMBNAILONLY,
        },
    },
    core::{Interface, PCWSTR},
};

/// Larger than any size Nexus asks for.
const MAX_SIDE: u32 = 2048;
/// Ticks of 100 nanoseconds.
const TICKS_PER_MS: u64 = 10_000;

/// Prepares this thread for the shell, until dropped.
pub struct Apartment {
    initialized: bool,
    /// Belongs to the thread that made it.
    _thread: PhantomData<*const ()>,
}

impl Apartment {
    pub fn enter() -> Self {
        // SAFETY: a successful call is balanced on the same thread by `drop`,
        // which `_thread` guarantees.
        let result =
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        Self {
            initialized: result.is_ok(),
            _thread: PhantomData,
        }
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.initialized {
            // SAFETY: balances the successful call in `enter`.
            unsafe { CoUninitialize() };
        }
    }
}

/// The thumbnail Windows already has, as a JPEG or PNG file. Never opens the
/// file's content. `size` is the longest side in pixels.
pub fn cached_thumbnail(_: &Apartment, path: &Path, size: u32) -> io::Result<Vec<u8>> {
    encode(&picture(
        path,
        size,
        SIIGBF_THUMBNAILONLY | SIIGBF_INCACHEONLY,
    )?)
}

/// Lets Windows read the file to make a thumbnail. The code that does it may
/// come from other programs, so call this only in a restricted process.
pub fn make_thumbnail(_: &Apartment, path: &Path, size: u32) -> io::Result<Vec<u8>> {
    encode(&picture(path, size, SIIGBF_THUMBNAILONLY)?)
}

/// How long a video or a recording is, if it says so. Reads the file, so call
/// this only in a restricted process.
pub fn media_duration_ms(_: &Apartment, path: &Path) -> io::Result<u64> {
    let item: IShellItem2 = shell_item(path)?;
    // SAFETY: the key is a constant that outlives the call.
    let ticks = unsafe { item.GetUInt64(&PKEY_Media_Duration) }?;
    Ok(ticks / TICKS_PER_MS)
}

fn shell_item<T: Interface>(path: &Path) -> io::Result<T> {
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    if wide.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    wide.push(0);
    // SAFETY: the string is NUL-terminated and outlives the call.
    Ok(unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) }?)
}

/// Rows from the top, four bytes per pixel: blue, green, red, alpha. Colors
/// are multiplied by alpha.
#[derive(Debug)]
struct Picture {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

/// Deleted when dropped.
struct Bitmap(HBITMAP);

impl Drop for Bitmap {
    fn drop(&mut self) {
        // SAFETY: the bitmap is owned and not selected into any device.
        let _ = unsafe { DeleteObject(self.0.into()) };
    }
}

fn picture(path: &Path, size: u32, flags: SIIGBF) -> io::Result<Picture> {
    let factory: IShellItemImageFactory = shell_item(path)?;
    let side = size.min(MAX_SIDE) as i32;
    // SAFETY: takes no pointers; the bitmap it returns is owned from here on.
    let bitmap = Bitmap(unsafe { factory.GetImage(SIZE { cx: side, cy: side }, flags) }?);
    read_pixels(&bitmap)
}

fn read_pixels(bitmap: &Bitmap) -> io::Result<Picture> {
    let mut about = BITMAP::default();
    // SAFETY: the bitmap is valid, and the buffer has the size given.
    let known = unsafe {
        GetObjectW(
            bitmap.0.into(),
            size_of::<BITMAP>() as i32,
            Some((&raw mut about).cast::<c_void>()),
        )
    };
    let (width, height) = (about.bmWidth.unsigned_abs(), about.bmHeight.unsigned_abs());
    if known == 0 || width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            // Negative: the first row is the top one.
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0; (width * height * 4) as usize];
    // SAFETY: the buffer holds exactly the rows that `info` describes, and the
    // device exists until it is deleted, once.
    let rows = unsafe {
        let device = CreateCompatibleDC(None);
        let rows = GetDIBits(
            device,
            bitmap.0,
            0,
            height,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(device);
        rows
    };
    if rows.unsigned_abs() != height {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(Picture {
        width,
        height,
        pixels,
    })
}

/// A PNG if anything shows through, and a much smaller JPEG otherwise.
fn encode(picture: &Picture) -> io::Result<Vec<u8>> {
    let alphas = || {
        picture
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|pixel| pixel[3])
    };
    // Some sources leave alpha empty and mean opaque.
    let opaque = alphas().all(|alpha| alpha == 255) || alphas().all(|alpha| alpha == 0);
    let (container, mut format, bytes, rows) = if opaque {
        let stride = (picture.width as usize * 3).next_multiple_of(4);
        let mut rows = vec![0; stride * picture.height as usize];
        let from = picture.pixels.chunks_exact(picture.width as usize * 4);
        for (to, from) in rows.chunks_exact_mut(stride).zip(from) {
            for (to, from) in to
                .as_chunks_mut::<3>()
                .0
                .iter_mut()
                .zip(from.as_chunks::<4>().0)
            {
                to.copy_from_slice(&from[..3]);
            }
        }
        (
            GUID_ContainerFormatJpeg,
            GUID_WICPixelFormat24bppBGR,
            stride,
            rows,
        )
    } else {
        let mut rows = picture.pixels.clone();
        for pixel in rows.as_chunks_mut::<4>().0 {
            let alpha = u32::from(pixel[3]);
            for color in &mut pixel[..3] {
                *color = (u32::from(*color) * 255)
                    .checked_div(alpha)
                    .map_or(0, |value| value.min(255) as u8);
            }
        }
        (
            GUID_ContainerFormatPng,
            GUID_WICPixelFormat32bppBGRA,
            picture.width as usize * 4,
            rows,
        )
    };
    let wanted = format;
    // SAFETY: every pointer is to a local that outlives the call it is passed
    // to, and the rows have the size and stride given.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = SHCreateMemStream(None).ok_or(io::ErrorKind::OutOfMemory)?;
        let encoder = factory.CreateEncoder(&container, null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or(io::ErrorKind::InvalidData)?;
        frame.Initialize(None)?;
        frame.SetSize(picture.width, picture.height)?;
        frame.SetPixelFormat(&mut format)?;
        if format != wanted {
            return Err(io::ErrorKind::Unsupported.into());
        }
        frame.WritePixels(picture.height, bytes as u32, &rows)?;
        frame.Commit()?;
        encoder.Commit()?;
        let mut length = 0;
        stream.Seek(0, STREAM_SEEK_END, Some(&mut length))?;
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut file = vec![0; usize::try_from(length).map_err(io::Error::other)?];
        let mut read = 0;
        stream
            .Read(file.as_mut_ptr().cast(), file.len() as u32, Some(&mut read))
            .ok()?;
        file.truncate(read as usize);
        Ok(file)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const RED: [u8; 3] = [0, 0, 255];
    const BLUE: [u8; 3] = [255, 0, 0];

    /// An uncompressed image: one color above, another below.
    fn bmp(width: u32, height: u32, above: [u8; 3], below: [u8; 3]) -> Vec<u8> {
        let stride = (width * 3).next_multiple_of(4);
        let mut file = b"BM".to_vec();
        for number in [54 + stride * height, 0, 54, 40, width, height, 1 | 24 << 16] {
            file.extend(number.to_le_bytes());
        }
        file.resize(54, 0);
        // The last row comes first.
        for row in 0..height {
            let color = if row < height / 2 { below } else { above };
            let start = file.len();
            for _ in 0..width {
                file.extend(color);
            }
            file.resize(start + stride as usize, 0);
        }
        file
    }

    /// Two seconds of silence.
    fn wav() -> Vec<u8> {
        let rate = 8000u32;
        let data = rate * 2;
        let mut file = b"RIFF".to_vec();
        file.extend((36 + data).to_le_bytes());
        file.extend(b"WAVEfmt ");
        file.extend(16u32.to_le_bytes());
        file.extend([1, 0, 1, 0]);
        file.extend(rate.to_le_bytes());
        file.extend(rate.to_le_bytes());
        file.extend([1, 0, 8, 0]);
        file.extend(b"data");
        file.extend(data.to_le_bytes());
        file.resize(file.len() + data as usize, 128);
        file
    }

    fn close(pixel: &[u8], color: [u8; 3]) -> bool {
        pixel.iter().zip(color).all(|(a, b)| a.abs_diff(b) < 40)
    }

    #[test]
    fn thumbnails_keep_their_shape_and_are_the_right_way_up() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wide.bmp");
        fs::write(&path, bmp(800, 400, RED, BLUE)).unwrap();
        let apartment = Apartment::enter();
        let made = picture(&path, 96, SIIGBF_THUMBNAILONLY).unwrap();
        assert_eq!((made.width, made.height), (96, 48));
        let last = made.pixels.len() - 4;
        assert!(close(&made.pixels[..3], RED), "{:?}", &made.pixels[..4]);
        assert!(close(&made.pixels[last..last + 3], BLUE));
        let file = make_thumbnail(&apartment, &path, 96).unwrap();
        assert_eq!(file[..3], [0xff, 0xd8, 0xff]);
    }

    #[test]
    fn a_changed_file_never_shows_its_old_thumbnail() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("photo.bmp");
        fs::write(&path, bmp(600, 600, RED, RED)).unwrap();
        let _apartment = Apartment::enter();
        let cached = || picture(&path, 96, SIIGBF_THUMBNAILONLY | SIIGBF_INCACHEONLY);
        assert!(cached().is_err());
        picture(&path, 96, SIIGBF_THUMBNAILONLY).unwrap();
        // Windows may be set not to keep any.
        if let Ok(kept) = cached() {
            assert!(close(&kept.pixels[..3], RED));
        }
        fs::write(&path, bmp(640, 640, BLUE, BLUE)).unwrap();
        if let Ok(kept) = cached() {
            assert!(close(&kept.pixels[..3], BLUE));
        }
    }

    #[test]
    fn files_without_a_picture_have_no_thumbnail() {
        let dir = tempfile::tempdir().unwrap();
        let apartment = Apartment::enter();
        for (name, bytes) in [("a.jpg", b"nonsense".as_slice()), ("a.txt", b"text")] {
            let path = dir.path().join(name);
            fs::write(&path, bytes).unwrap();
            assert!(make_thumbnail(&apartment, &path, 96).is_err(), "{name}");
            assert!(media_duration_ms(&apartment, &path).is_err(), "{name}");
        }
        assert!(make_thumbnail(&apartment, &dir.path().join("gone.jpg"), 96).is_err());
    }

    #[test]
    fn transparency_survives() {
        let _apartment = Apartment::enter();
        let picture = |alpha: [u8; 2]| Picture {
            width: 2,
            height: 1,
            pixels: vec![10, 20, 30, alpha[0], 10, 20, 30, alpha[1]],
        };
        assert_eq!(encode(&picture([255, 128])).unwrap()[..4], *b"\x89PNG");
        for opaque in [[255, 255], [0, 0]] {
            assert_eq!(encode(&picture(opaque)).unwrap()[..2], [0xff, 0xd8]);
        }
    }

    #[test]
    fn recordings_know_their_length() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("silence.wav");
        fs::write(&path, wav()).unwrap();
        assert_eq!(media_duration_ms(&Apartment::enter(), &path).unwrap(), 2000);
    }
}
