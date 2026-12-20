use std::{
    fs::File,
    io,
    os::{fd::AsFd, unix::fs::FileTypeExt},
    process::Child,
};

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod platform;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod platform;

const MEMORY: u64 = 384 * 1024 * 1024;
const CPU_SECONDS: u64 = 4;

pub(super) fn enter() -> io::Result<File> {
    platform::close_inherited()?;
    let channel = File::from(io::stdin().as_fd().try_clone_to_owned()?);
    if !channel.metadata()?.file_type().is_socket() {
        return Err(io::Error::other("Expected a private preview socket."));
    }
    // Keep a backstop if the browser exits before its watchdog can reap us.
    unsafe { libc::alarm(super::DEADLINE.as_secs() as u32 + 1) };
    limit_resources()?;
    platform::confine()?;
    Ok(channel)
}

fn limit_resources() -> io::Result<()> {
    // Never raise a stricter limit inherited from the launching shell.
    for (resource, maximum) in [
        (libc::RLIMIT_CORE, 0),
        (libc::RLIMIT_CPU, CPU_SECONDS),
        (libc::RLIMIT_AS, platform::address_limit()?),
    ] {
        let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: These calls use valid rlimit storage and affect only this helper.
        if unsafe { libc::getrlimit(resource, &mut limit) } != 0 {
            return Err(io::Error::last_os_error());
        }
        limit.rlim_cur = limit.rlim_cur.min(maximum);
        limit.rlim_max = limit.rlim_cur;
        if unsafe { libc::setrlimit(resource, &limit) } != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

pub(super) fn check_memory(child: &mut Child) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    match platform::usage(child.id()) {
        Ok(bytes) if bytes > MEMORY => {
            return Err(io::Error::other("Image preview exceeded the memory limit."));
        }
        Err(error) if child.try_wait()?.is_none() => return Err(error),
        _ => {}
    }
    #[cfg(target_os = "linux")]
    let _ = child;
    Ok(())
}
