use std::{io, mem::MaybeUninit, ptr};

pub(super) fn close_inherited() -> io::Result<()> {
    // Seatbelt restricts acquiring resources. An already open descriptor still works.
    let mut fds = [libc::proc_fdinfo {
        proc_fd: 0,
        proc_fdtype: 0,
    }; 256];
    let size = size_of_val(&fds) as i32;
    // SAFETY: The output buffer has room for exactly size bytes of proc_fdinfo.
    let bytes = unsafe {
        libc::proc_pidinfo(
            libc::getpid(),
            libc::PROC_PIDLISTFDS,
            0,
            fds.as_mut_ptr().cast(),
            size,
        )
    };
    if bytes <= 0 || bytes >= size {
        return Err(io::Error::other(
            "Cannot enumerate inherited file descriptors.",
        ));
    }
    for fd in &fds[..bytes as usize / size_of::<libc::proc_fdinfo>()] {
        // SAFETY: This is the private helper before any decoder or app resources exist.
        if fd.proc_fd > 2 && unsafe { libc::close(fd.proc_fd) } != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

pub(super) fn address_limit() -> io::Result<u64> {
    // Darwin counts the shared cache and reserved mappings against RLIMIT_AS.
    let mut info = MaybeUninit::<libc::proc_taskinfo>::uninit();
    let size = size_of::<libc::proc_taskinfo>() as i32;
    // SAFETY: PROC_PIDTASKINFO fills one proc_taskinfo. Check its size before use.
    unsafe {
        if libc::proc_pidinfo(
            libc::getpid(),
            libc::PROC_PIDTASKINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        ) != size
        {
            return Err(io::Error::last_os_error());
        }
        Ok(info.assume_init().pti_virtual_size + super::MEMORY)
    }
}

pub(super) fn usage(pid: u32) -> io::Result<u64> {
    let mut info = MaybeUninit::<libc::rusage_info_v0>::uninit();
    // SAFETY: The flavor selects this exact output layout, valid only on success.
    unsafe {
        if libc::proc_pid_rusage(pid as i32, libc::RUSAGE_INFO_V0, info.as_mut_ptr().cast()) != 0 {
            return Err(io::Error::last_os_error());
        }
        let info = info.assume_init();
        Ok(info.ri_phys_footprint.max(info.ri_resident_size))
    }
}

pub(super) fn confine() -> io::Result<()> {
    unsafe extern "C" {
        fn sandbox_init(
            profile: *const libc::c_char,
            flags: u64,
            error: *mut *mut libc::c_char,
        ) -> i32;
    }
    let profile = c"(version 1)(deny default (with no-log))";
    // SAFETY: The static profile is NUL-terminated and the optional error buffer is unused.
    if unsafe { sandbox_init(profile.as_ptr(), 0, ptr::null_mut()) } != 0 {
        return Err(io::Error::other("Cannot start the macOS sandbox."));
    }
    Ok(())
}
