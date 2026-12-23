use super::{
    Decoder, FILE_LIMIT, PreviewMode,
    picture::{self, HEADER_LEN},
};
use std::{
    io::{self, Read, Write},
    os::{fd::OwnedFd, unix::net::UnixStream},
    process::{Child, Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};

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

const UNAVAILABLE: i32 = 10;
const DAMAGED: i32 = 11;
const DIMENSIONS: i32 = 12;
const PIXELS: i32 = 13;
const JPEG_PIXELS: i32 = 14;
const BUFFER: i32 = 15;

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
    if cfg!(test) && std::env::var_os("PICTURE_PRIME").is_some() {
        std::hint::black_box(vec![1u8; 65_536]);
    }
    let mut socket = policy::enter().map_err(|_| UNAVAILABLE)?;
    socket.write_all(&[READY]).map_err(|_| UNAVAILABLE)?;

    let mut header = [0; 9];
    socket.read_exact(&mut header).map_err(|_| 21)?;
    let [kind, length @ ..] = header;
    let Some(mode) = preview_mode(kind) else {
        #[cfg(test)]
        return process_tests::probe(kind, socket);
        #[cfg(not(test))]
        return Err(DAMAGED);
    };
    let bytes = read_payload(&mut socket, mode, u64::from_be_bytes(length)).map_err(|_| 22)?;
    if cfg!(test) && bytes.len() == 40177 {
        let sum: u64 = bytes.iter().map(|&v| u64::from(v)).sum();
        eprintln!("preview input mode={kind} sum={sum}");
    }
    let reply = decoder::decode(bytes, mode)?;
    socket
        .write_all(&reply)
        .map_err(|error| 100 + error.raw_os_error().unwrap_or(0))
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
    let mut bytes = vec![0; length as usize];
    input.read_exact(&mut bytes).map_err(|_| DAMAGED)?;
    Ok(bytes)
}

fn command(decoder: Decoder) -> io::Result<Command> {
    #[cfg(target_os = "linux")]
    let mut command = Command::new("/proc/self/exe");
    #[cfg(not(target_os = "linux"))]
    let mut command = Command::new(std::env::current_exe()?);
    match decoder {
        Decoder::Application => command.arg(HELPER),
        Decoder::TestHarness => command.args([
            "--exact",
            "image_preview_helper",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ]),
    };
    Ok(command)
}

pub(super) fn request(decoder: Decoder, bytes: &[u8], mode: PreviewMode) -> io::Result<Vec<u8>> {
    run(decoder, bytes, mode as u8, DEADLINE)
}

fn run(decoder: Decoder, bytes: &[u8], mode: u8, timeout: Duration) -> io::Result<Vec<u8>> {
    let mut helper = Helper::spawn(decoder, timeout)?;

    // Do not release any image data until the child has installed its policy.
    let mut ready = [0];
    if helper.transfer(|socket| socket.read(&mut ready))? != 1 || ready[0] != READY {
        return Err(io::Error::other("Image preview sandbox unavailable."));
    }
    // Waiting for EOF after a socket half-close can stall the decoder on macOS.
    helper.send(&[mode])?;
    helper.send(&(bytes.len() as u64).to_be_bytes())?;
    helper.send(bytes).inspect_err(|error| {
        eprintln!("preview sending {} bytes: {error:?}", bytes.len());
    })?;

    let edge = preview_mode(mode).map_or(0, PreviewMode::edge) as usize;
    let limit = HEADER_LEN + 3 * edge.pow(2);
    let reply = helper.receive(limit)?;
    let status = helper.finish()?;
    if !status.success() {
        eprintln!("preview received {} bytes from {status}", reply.len());
    }
    match status.code() {
        Some(0) => Ok(reply),
        Some(UNAVAILABLE) => Err(io::Error::other("Image preview sandbox unavailable.")),
        Some(DAMAGED) => Err(io::Error::other(
            "Cannot decode this image. It may be incomplete or damaged.",
        )),
        Some(DIMENSIONS) => Err(picture::too_large("16,384 px per side")),
        Some(PIXELS) => Err(picture::too_large("24 MP full-resolution image")),
        Some(JPEG_PIXELS) => Err(picture::too_large("64 MP JPEG source")),
        Some(BUFFER) => Err(picture::too_large("96 MiB decoded pixels")),
        _ => Err(stopped()),
    }
}

struct Helper {
    child: Child,
    socket: UnixStream,
    deadline: Instant,
}

impl Helper {
    fn spawn(decoder: Decoder, timeout: Duration) -> io::Result<Self> {
        let deadline = Instant::now() + timeout;
        let (socket, peer) = UnixStream::pair()?;
        socket.set_write_timeout(Some(CHECK_INTERVAL))?;
        socket.set_read_timeout(Some(CHECK_INTERVAL))?;
        let mut command = command(decoder)?;
        command.env_clear();
        if cfg!(test) && cfg!(target_os = "macos") {
            command.stderr(Stdio::inherit());
            match std::env::var("PICTURE_TEST").as_deref() {
                Ok("small") => command.env("MallocMediumZone", "0"),
                Ok("single") => command.env("MallocMaxMediumMagazines", "1"),
                Ok("one") => command.env("MallocMaxMagazines", "1"),
                Ok("nano") => command.env("MallocNanoZone", "0"),
                Ok("compact") => command.env("MallocSpaceEfficient", "1"),
                Ok("prime") => command.env("PICTURE_PRIME", "1"),
                _ => &mut command,
            };
        } else {
            command.stderr(Stdio::null());
        }
        let child = command
            .current_dir("/")
            .stdin(OwnedFd::from(peer))
            .stdout(Stdio::null())
            .spawn()?;
        Ok(Self {
            child,
            socket,
            deadline,
        })
    }

    fn check(&mut self) -> io::Result<()> {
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
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock
                            | io::ErrorKind::TimedOut
                            | io::ErrorKind::Interrupted
                    ) =>
                {
                    continue;
                }
                Err(error) => {
                    eprintln!("preview transfer: {error:?}");
                    return Err(stopped());
                }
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
            let n = self
                .transfer(|socket| socket.read(&mut chunk))
                .inspect_err(|error| {
                    eprintln!("preview receiving after {} bytes: {error:?}", reply.len());
                })?;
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

impl Drop for Helper {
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
