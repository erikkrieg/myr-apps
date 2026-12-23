use super::{DEADLINE, run};
use crate::{DECODER, Preview};
use image::{ImageEncoder, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage, codecs::jpeg::JpegEncoder};
use std::{
    fs,
    io::{self, Write},
    net::TcpListener,
    path::Path,
    time::Duration,
};

fn read(path: &Path, graphics: bool) -> io::Result<Preview> {
    DECODER.preview(fs::File::open(path)?, graphics)
}

#[test]
fn photo_contents_are_the_encoded_file_even_when_preview_is_scaled() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("photo");
    RgbImage::new(1600, 900)
        .save_with_format(&file, ImageFormat::Jpeg)
        .unwrap();
    let contents = || DECODER.contents(fs::read(&file).unwrap());
    let myr::clipboard::Content::Jpeg(bytes) = contents().unwrap() else {
        panic!("expected JPEG");
    };
    assert_eq!(bytes, fs::read(&file).unwrap());
    fs::write(&file, b"\xff\xd8\xffbroken").unwrap();
    assert!(contents().is_err());
}

#[cfg(target_os = "macos")]
#[test]
fn trace_preview_transfers() {
    let mut data = Vec::new();
    JpegEncoder::new(&mut data)
        .encode_image(&RgbImage::new(1600, 900))
        .unwrap();
    let mut small = Vec::new();
    JpegEncoder::new(&mut small)
        .encode_image(&RgbImage::new(16, 16))
        .unwrap();
    small.resize(data.len(), 0);
    eprintln!(
        "preview expected checksums: {:?} {:?}",
        data.iter().map(|&v| u64::from(v)).sum::<u64>(),
        small.iter().map(|&v| u64::from(v)).sum::<u64>()
    );
    let mut failures = [0; 4];
    for round in 0..24 {
        for (i, (input, mode, expected)) in [
            (&data, crate::PreviewMode::Thumbnail, 8 + 3 * 1280 * 720),
            (&small, crate::PreviewMode::Thumbnail, 8 + 3 * 16 * 16),
            (&data, crate::PreviewMode::Metadata, 8),
            (&data, crate::PreviewMode::FullPane, 8 + 3 * 1600 * 900),
        ]
        .into_iter()
        .enumerate()
        {
            let result = super::request(DECODER, input, mode).map(|bytes| bytes.len());
            if !matches!(result, Ok(n) if n == expected) {
                failures[i] += 1;
                eprintln!("round {round} case {i}: {result:?}");
            }
        }
    }
    eprintln!("failures in 24 per case: {failures:?}");
    assert_eq!(failures, [0; 4]);
}

#[test]
fn preview_uses_the_signature_and_only_decodes_pixels_on_demand() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("picture");
    let mut source = RgbaImage::new(2, 1);
    source.put_pixel(0, 0, Rgba([12, 34, 56, 255]));
    source.put_pixel(1, 0, Rgba([12, 34, 56, 0]));
    source.save_with_format(&file, ImageFormat::Png).unwrap();

    let Preview::Picture(summary) = read(&file, false).unwrap() else {
        panic!("expected image metadata");
    };
    assert_eq!(summary.label, "PNG · 2 × 1");
    assert!(summary.pixels.is_none());
    let Preview::Picture(preview) = read(&file, true).unwrap() else {
        panic!("expected a picture");
    };
    assert_eq!(preview.label, summary.label);
    assert_eq!(preview.pixels.unwrap().pixels(), &[[12, 34, 56], [212; 3]]);

    let text = dir.path().join("notes.png");
    fs::write(&text, "read me").unwrap();
    assert!(matches!(read(&text, true).unwrap(), Preview::Other(_)));
}

#[test]
fn reduced_jpeg_keeps_the_original_label_and_rotates_the_thumbnail() {
    let source = RgbImage::from_fn(5120, 32, |x, _| {
        if x < 2560 {
            Rgb([255, 0, 0])
        } else {
            Rgb([0, 0, 255])
        }
    });
    let mut bytes = Vec::new();
    let mut encoder = JpegEncoder::new(&mut bytes);
    // Little-endian EXIF with a single orientation entry (90° clockwise).
    let exif = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
    encoder.set_exif_metadata(exif.to_vec()).unwrap();
    encoder.encode_image(&source).unwrap();
    let file = tempfile::NamedTempFile::new().unwrap();
    fs::write(file.path(), &bytes).unwrap();
    let Preview::Picture(summary) = read(file.path(), false).unwrap() else {
        panic!("expected image metadata");
    };
    assert_eq!(summary.label, "JPEG · 32 × 5120");
    assert!(summary.pixels.is_none());
    let Preview::Picture(preview) = read(file.path(), true).unwrap() else {
        panic!("expected a picture");
    };
    assert_eq!(preview.label, summary.label);
    let image = preview.pixels.unwrap();
    assert_eq!(image.size(), [8, 1280]);
    assert!(image.pixels().first().unwrap()[0] > 240);
    assert!(image.pixels().last().unwrap()[2] > 240);

    let Preview::Picture(large) = DECODER
        .large_preview(fs::File::open(file.path()).unwrap())
        .unwrap()
    else {
        panic!("expected a larger picture");
    };
    assert_eq!(large.label, summary.label);
    assert_eq!(large.pixels.unwrap().size(), [15, 2400]);
}

#[test]
fn oversized_and_broken_pictures_have_bounded_error_states() {
    let file = tempfile::NamedTempFile::new().unwrap();
    fs::write(file.path(), b"\x89PNG\r\n\x1a\n").unwrap();
    let error = read(file.path(), true).err().unwrap();
    assert!(error.to_string().contains("Cannot decode"));
    file.as_file().set_len(16 * 1024 * 1024 + 1).unwrap();
    let error = read(file.path(), true).err().unwrap();
    assert!(error.to_string().contains("16 MiB file"));
}

// Only the test executable understands these extra requests.
pub(super) fn probe(mode: u8, mut socket: fs::File) -> Result<(), i32> {
    match mode {
        #[cfg(target_os = "macos")]
        b'A' => allocation_probe(socket),
        #[cfg(target_os = "macos")]
        b'M' => {
            let reserved = unsafe {
                libc::mmap(
                    std::ptr::null_mut(),
                    288 << 20,
                    libc::PROT_NONE,
                    libc::MAP_ANON | libc::MAP_PRIVATE,
                    -1,
                    0,
                )
            };
            let mut buffer = Vec::<u8>::new();
            let result = [
                reserved != libc::MAP_FAILED,
                buffer.try_reserve_exact(40 * 1024).is_ok(),
            ];
            socket.write_all(&result.map(u8::from)).map_err(|_| 1)
        }
        b'P' => {
            let file_denied = fs::File::open("/dev/null")
                .is_err_and(|e| e.kind() == io::ErrorKind::PermissionDenied);
            let network_denied = TcpListener::bind(("127.0.0.1", 0))
                .is_err_and(|e| e.kind() == io::ErrorKind::PermissionDenied);
            // Reserve address space without touching pages, even if the limit is broken.
            let mapping = unsafe {
                libc::mmap(
                    std::ptr::null_mut(),
                    512 << 20,
                    libc::PROT_READ | libc::PROT_WRITE,
                    libc::MAP_ANON | libc::MAP_PRIVATE,
                    -1,
                    0,
                )
            };
            let denied = [file_denied, network_denied, mapping == libc::MAP_FAILED];
            socket.write_all(&denied.map(u8::from)).map_err(|_| 1)
        }
        b'S' => loop {
            std::hint::spin_loop()
        },
        b'L' => socket.write_all(&[0; 9]).map_err(|_| 1),
        _ => Err(77),
    }
}

#[cfg(target_os = "macos")]
const SIZES: [usize; 10] = [
    32_768, 32_769, 40_177, 40_177, 4_320_000, 2_764_800, 2_764_808, 65_537, 524_288, 4_194_304,
];

#[cfg(target_os = "macos")]
fn allocation_probe(mut socket: fs::File) -> Result<(), i32> {
    use std::io::Read;

    let mut buffers: [Vec<u8>; SIZES.len()] = std::array::from_fn(|_| Vec::new());
    let mut cap = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    if unsafe { libc::getrlimit(libc::RLIMIT_AS, &mut cap) } != 0 {
        cap.rlim_cur = 0;
    }
    socket
        .write_all(&cap.rlim_cur.to_le_bytes())
        .map_err(|_| 81)?;
    for (buf, n) in buffers.iter_mut().zip(SIZES) {
        let mut signal = [0u8];
        socket.read_exact(&mut signal).map_err(|_| 82)?;
        let len = if buf.try_reserve_exact(n).is_ok() {
            unsafe { libc::malloc_size(buf.as_mut_ptr().cast()) }
        } else {
            0
        };
        socket.write_all(&len.to_le_bytes()).map_err(|_| 83)?;
    }
    socket.read_exact(&mut [0]).map_err(|_| 84)?;
    std::hint::black_box(buffers);
    Ok(())
}

#[test]
#[cfg(target_os = "macos")]
fn measure_preview_allocations() {
    use std::{io::Read, mem::MaybeUninit};

    let virtual_kib = |helper: &super::Helper| {
        let mut info = MaybeUninit::<libc::proc_taskinfo>::uninit();
        let size = size_of::<libc::proc_taskinfo>() as i32;
        unsafe {
            assert_eq!(
                libc::proc_pidinfo(
                    helper.child.id() as i32,
                    libc::PROC_PIDTASKINFO,
                    0,
                    info.as_mut_ptr().cast(),
                    size
                ),
                size
            );
            (info.assume_init().pti_virtual_size / 1024) as i64
        }
    };
    fn number(helper: &mut super::Helper) -> u64 {
        let mut bytes = [0; 8];
        let mut off = 0;
        while off < bytes.len() {
            let n = helper.transfer(|s| s.read(&mut bytes[off..])).unwrap();
            assert_ne!(n, 0);
            off += n;
        }
        u64::from_le_bytes(bytes)
    }
    let mut failures = [0; SIZES.len()];
    for trial in 0..20 {
        let mut helper = super::Helper::spawn(DECODER, DEADLINE).unwrap();
        let mut ready = [0];
        assert_eq!(helper.transfer(|s| s.read(&mut ready)).unwrap(), 1);
        assert_eq!(ready, [super::READY]);
        helper.send(&[b'A', 0, 0, 0, 0, 0, 0, 0, 0]).unwrap();
        let cap = (number(&mut helper) / 1024) as i64;
        let initial = virtual_kib(&helper);
        let mut delta = vec![];
        for failed in &mut failures {
            helper.send(&[1]).unwrap();
            let reserved = number(&mut helper) / 1024;
            if reserved == 0 {
                *failed += 1;
            }
            delta.push((reserved, virtual_kib(&helper) - initial));
        }
        helper.send(&[1]).unwrap();
        assert!(helper.finish().unwrap().success());
        eprintln!(
            "ALLOC {trial} available_kib={} sizes_kib_and_growth={delta:?}",
            cap - initial
        );
    }
    eprintln!("ALLOC failures for {SIZES:?}: {failures:?}");
}

#[test]
#[cfg(target_os = "macos")]
fn bounded_jpeg_allocation() {
    for _ in 0..8 {
        let result = run(DECODER, &[], b'M', DEADLINE).unwrap();
        eprintln!("BOUND result={result:?}");
    }
}

#[test]
fn sandbox_blocks_files_network_and_excess_memory() {
    assert_eq!(run(DECODER, &[], b'P', DEADLINE).unwrap(), [1, 1, 1]);
}

#[test]
fn stalled_failed_and_oversized_helpers_leave_the_next_preview_working() {
    for input in [&[][..], &vec![0; 2 << 20]] {
        let error = run(DECODER, input, b'S', Duration::from_millis(150)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }
    assert!(run(DECODER, &[], b'X', DEADLINE).is_err());
    assert!(
        run(DECODER, &[], b'L', DEADLINE)
            .unwrap_err()
            .to_string()
            .contains("Oversized")
    );
    let mut image = io::Cursor::new(Vec::new());
    RgbImage::new(2, 2)
        .write_to(&mut image, ImageFormat::Png)
        .unwrap();
    assert!(
        super::request(DECODER, image.get_ref(), crate::PreviewMode::Thumbnail)
            .unwrap()
            .len()
            > 8
    );
}
