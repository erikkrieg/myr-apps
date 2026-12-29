use super::{
    Check, Decoder, FILE_LIMIT, PreviewMode,
    picture::{self, HEADER_LEN},
};
use std::{
    io::{self, Read, Write},
    os::{fd::OwnedFd, unix::net::UnixStream},
    process::{Child, Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};

mod animation;
mod decoder;
mod policy;
#[cfg(test)]
mod process_tests;
#[cfg(test)]
mod tests;

pub const HELPER: &str = "--internal-image-preview";
const DEADLINE: Duration = Duration::from_secs(6);
const CHECK_INTERVAL: Duration = Duration::from_millis(10);
const READY: u8 = 1;
const ANIMATION: u8 = 3;

const UNAVAILABLE: i32 = 10;
const DAMAGED: i32 = 11;
const DIMENSIONS: i32 = 12;
const PIXELS: i32 = 13;
const JPEG_PIXELS: i32 = 14;
const BUFFER: i32 = 15;
const OUT_OF_MEMORY: i32 = 16;
const MOTION_LIMIT: i32 = 17;

pub fn run_helper() -> ! {
    let code = serve().err().unwrap_or(0);
    // SAFETY: No application shutdown hooks run in this single-use helper.
    unsafe { libc::_exit(code) }
}

fn preview_mode(byte: u8) -> Option<PreviewMode> {
    match byte {
        0 => Some(PreviewMode::Metadata),
        1 => Some(PreviewMode::Thumbnail),
        2 => Some(PreviewMode::FullPane),
        _ => None,
    }
}

fn serve() -> Result<(), i32> {
    let mut socket = policy::enter().map_err(|_| UNAVAILABLE)?;
    socket.write_all(&[READY]).map_err(|_| UNAVAILABLE)?;

    let mut header = [0; 9];
    socket.read_exact(&mut header).map_err(|_| DAMAGED)?;
    let [kind, length @ ..] = header;
    let length = u64::from_be_bytes(length);
    if kind == ANIMATION {
        let bytes = read_payload(&mut socket, PreviewMode::FullPane, length)?;
        return animation::send(&bytes, socket);
    }
    let Some(mode) = preview_mode(kind) else {
        #[cfg(test)]
        return process_tests::probe(kind, length, socket);
        #[cfg(not(test))]
        return Err(DAMAGED);
    };
    let bytes = read_payload(&mut socket, mode, length)?;
    let reply = decoder::decode(bytes, mode)?;
    socket.write_all(&reply).map_err(|_| DAMAGED)
}

fn read_payload(input: &mut impl Read, mode: PreviewMode, length: u64) -> Result<Vec<u8>, i32> {
    let limit = if mode != PreviewMode::Metadata {
        FILE_LIMIT
    } else {
        super::PREVIEW_BYTES as u64 + 1
    };
    if length > limit {
        return Err(DAMAGED);
    }
    let length = length as usize;
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(length).map_err(|_| OUT_OF_MEMORY)?;
    bytes.resize(length, 0);
    input.read_exact(&mut bytes).map_err(|_| DAMAGED)?;
    Ok(bytes)
}

fn command(decoder: Decoder) -> io::Result<Command> {
    #[cfg(target_os = "linux")]
    let mut command = Command::new("/proc/self/exe");
    #[cfg(not(target_os = "linux"))]
    let mut command = Command::new(std::env::current_exe()?);
    command.env_clear();
    // Darwin's medium allocator can reserve 128 MiB per CPU against the
    // helper's 384 MiB address-space budget for a buffer just over 32 KiB.
    #[cfg(target_os = "macos")]
    command.env("MallocMediumZone", "0");
    match decoder {
        Decoder::Application => command.arg(HELPER),
        Decoder::TestHarness => command.args([
            "--exact",
            "image_preview_helper",
            "--ignored",
            "--test-threads=1",
        ]),
    };
    Ok(command)
}

pub(super) fn request(
    decoder: Decoder,
    bytes: &[u8],
    mode: PreviewMode,
    check: Check<'_>,
) -> io::Result<Vec<u8>> {
    run(decoder, bytes, mode as u8, DEADLINE, check)
}

fn start<'a>(
    decoder: Decoder,
    bytes: &[u8],
    mode: u8,
    timeout: Duration,
    check: Check<'a>,
) -> io::Result<Helper<'a>> {
    check()?;
    let mut helper = Helper::spawn(decoder, timeout, check)?;

    // Do not release any image data until the child has installed its policy.
    let mut ready = [0];
    if helper.transfer(|socket| socket.read(&mut ready))? != 1 || ready[0] != READY {
        return Err(io::Error::other("Image preview sandbox unavailable."));
    }
    // Waiting for EOF after a socket half-close can stall the decoder on macOS.
    helper.send(&[mode])?;
    helper.send(&(bytes.len() as u64).to_be_bytes())?;
    helper.send(bytes)?;
    Ok(helper)
}

pub(super) fn animation(
    decoder: Decoder,
    bytes: &[u8],
    emit: impl FnMut(crate::AnimationFrame) -> io::Result<()>,
) -> io::Result<()> {
    let mut helper = start(decoder, bytes, ANIMATION, DEADLINE, &|| Ok(()))?;
    let result = animation::receive(&mut helper, emit);
    if let Err(e) = &result
        && e.kind() != io::ErrorKind::UnexpectedEof
    {
        return result;
    }
    let status = helper.finish()?;
    if status.success() {
        result
    } else {
        Err(helper_error(status))
    }
}

fn run(
    decoder: Decoder,
    bytes: &[u8],
    mode: u8,
    timeout: Duration,
    check: Check<'_>,
) -> io::Result<Vec<u8>> {
    let mut helper = start(decoder, bytes, mode, timeout, check)?;

    let edge = preview_mode(mode).map_or(0, PreviewMode::edge) as usize;
    let limit = HEADER_LEN + 3 * edge.pow(2);
    let reply = helper.receive(limit)?;
    let status = helper.finish()?;
    if status.success() {
        return Ok(reply);
    }
    Err(helper_error(status))
}

fn helper_error(status: ExitStatus) -> io::Error {
    match status.code() {
        Some(UNAVAILABLE) => io::Error::other("Image preview sandbox unavailable."),
        Some(DAMAGED) => {
            io::Error::other("Cannot decode this image. It may be incomplete or damaged.")
        }
        Some(DIMENSIONS) => picture::too_large("16,384 px per side"),
        Some(PIXELS) => picture::too_large("24 MP full-resolution image"),
        Some(JPEG_PIXELS) => picture::too_large("64 MP JPEG source"),
        Some(BUFFER) => picture::too_large("96 MiB decoded pixels"),
        Some(MOTION_LIMIT) => picture::too_large("GIF animation budget"),
        Some(OUT_OF_MEMORY) => io::Error::new(
            io::ErrorKind::OutOfMemory,
            "Image preview ran out of memory.",
        ),
        _ => stopped(),
    }
}

struct Helper<'a> {
    child: Child,
    socket: UnixStream,
    deadline: Instant,
    check_cancelled: Check<'a>,
}

impl<'a> Helper<'a> {
    fn spawn(decoder: Decoder, timeout: Duration, check_cancelled: Check<'a>) -> io::Result<Self> {
        let deadline = Instant::now() + timeout;
        let (socket, peer) = UnixStream::pair()?;
        socket.set_write_timeout(Some(CHECK_INTERVAL))?;
        socket.set_read_timeout(Some(CHECK_INTERVAL))?;
        let child = command(decoder)?
            .current_dir("/")
            .stdin(OwnedFd::from(peer))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(Self {
            child,
            socket,
            deadline,
            check_cancelled,
        })
    }

    fn check(&mut self) -> io::Result<()> {
        (self.check_cancelled)()?;
        if Instant::now() >= self.deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Image preview timed out.",
            ));
        }
        policy::check_memory(&mut self.child)
    }

    // One deadline covers startup, a blocked write, slow replies and process exit.
    fn transfer(
        &mut self,
        mut operation: impl FnMut(&mut UnixStream) -> io::Result<usize>,
    ) -> io::Result<usize> {
        loop {
            self.check()?;
            match operation(&mut self.socket) {
                Ok(n) => return Ok(n),
                Err(error) => match error.kind() {
                    io::ErrorKind::WouldBlock
                    | io::ErrorKind::TimedOut
                    | io::ErrorKind::Interrupted => continue,
                    // A helper that cannot allocate its input exits while we are still sending.
                    io::ErrorKind::BrokenPipe | io::ErrorKind::ConnectionReset => {
                        return Err(helper_error(self.finish()?));
                    }
                    _ => return Err(stopped()),
                },
            }
        }
    }

    fn send(&mut self, mut bytes: &[u8]) -> io::Result<()> {
        while !bytes.is_empty() {
            let n = self.transfer(|socket| socket.write(&bytes[..bytes.len().min(64 * 1024)]))?;
            if n == 0 {
                return Err(stopped());
            }
            bytes = &bytes[n..];
        }
        Ok(())
    }

    fn receive(&mut self, limit: usize) -> io::Result<Vec<u8>> {
        let mut reply = Vec::new();
        let mut chunk = [0; 32 * 1024];
        loop {
            let n = self.transfer(|socket| socket.read(&mut chunk))?;
            if n == 0 {
                return Ok(reply);
            }
            if reply.len() + n > limit {
                return Err(io::Error::other("Oversized image preview response."));
            }
            reply.extend_from_slice(&chunk[..n]);
        }
    }

    fn finish(&mut self) -> io::Result<ExitStatus> {
        loop {
            self.check()?;
            if let Some(status) = self.child.try_wait()? {
                return Ok(status);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

impl Read for Helper<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.transfer(|socket| socket.read(buffer))
    }
}

impl Drop for Helper<'_> {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn stopped() -> io::Error {
    io::Error::other("Image preview stopped. The decoder failed or exceeded a resource limit.")
}
