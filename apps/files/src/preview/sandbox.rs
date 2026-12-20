use super::{
    FILE_LIMIT,
    picture::{self, HEADER_LEN, THUMBNAIL_EDGE},
};
use std::{
    io::{self, Read, Write},
    net::Shutdown,
    os::{fd::OwnedFd, unix::net::UnixStream},
    process::{Child, Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};

mod decoder;
mod policy;
#[cfg(test)]
mod process_tests;
#[cfg(test)]
#[path = "tests.rs"]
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

fn serve() -> Result<(), i32> {
    let mut socket = policy::enter().map_err(|_| UNAVAILABLE)?;
    socket.write_all(&[READY]).map_err(|_| UNAVAILABLE)?;

    let mut mode = [0];
    socket.read_exact(&mut mode).map_err(|_| DAMAGED)?;
    let graphics = match mode[0] {
        0 => false,
        1 => true,
        #[cfg(test)]
        test => return process_tests::probe(test, socket),
        #[cfg(not(test))]
        _ => return Err(DAMAGED),
    };
    let limit = if graphics {
        FILE_LIMIT
    } else {
        super::PREVIEW_BYTES as u64 + 1
    };
    let mut bytes = Vec::new();
    (&mut socket)
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| DAMAGED)?;
    if bytes.len() as u64 > limit {
        return Err(DAMAGED);
    }
    let reply = decoder::decode(bytes, graphics)?;
    socket.write_all(&reply).map_err(|_| DAMAGED)
}

fn command() -> io::Result<Command> {
    #[cfg(target_os = "linux")]
    let mut command = Command::new("/proc/self/exe");
    #[cfg(not(target_os = "linux"))]
    let mut command = Command::new(std::env::current_exe()?);
    #[cfg(not(test))]
    command.arg(HELPER);
    #[cfg(test)]
    command.args([
        "--exact",
        "preview::sandbox::helper_entry",
        "--ignored",
        "--test-threads=1",
    ]);
    Ok(command)
}

// The Rust unit-test executable has a test runner in place of main.
#[test]
#[ignore = "subprocess entry point"]
fn helper_entry() {
    if std::env::args().nth(2).as_deref() == Some("preview::sandbox::helper_entry") {
        run_helper();
    }
}

pub(super) fn request(bytes: &[u8], graphics: bool) -> io::Result<Vec<u8>> {
    run(bytes, u8::from(graphics), DEADLINE)
}

fn run(bytes: &[u8], mode: u8, timeout: Duration) -> io::Result<Vec<u8>> {
    let mut helper = Helper::spawn(timeout)?;

    // Do not release any image data until the child has installed its policy.
    let mut ready = [0];
    if helper.transfer(|socket| socket.read(&mut ready))? != 1 || ready[0] != READY {
        return Err(io::Error::other("Image preview sandbox unavailable."));
    }
    helper.send(&[mode])?;
    helper.send(bytes)?;
    helper.socket.shutdown(Shutdown::Write)?;

    let limit = if mode == 1 {
        HEADER_LEN + 3 * (THUMBNAIL_EDGE as usize).pow(2)
    } else {
        HEADER_LEN
    };
    let reply = helper.receive(limit)?;
    let status = helper.finish()?;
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
    fn spawn(timeout: Duration) -> io::Result<Self> {
        let deadline = Instant::now() + timeout;
        let (socket, peer) = UnixStream::pair()?;
        socket.set_write_timeout(Some(CHECK_INTERVAL))?;
        socket.set_read_timeout(Some(CHECK_INTERVAL))?;
        let child = command()?
            .env_clear()
            .current_dir("/")
            .stdin(OwnedFd::from(peer))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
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
                Err(_) => return Err(stopped()),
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
