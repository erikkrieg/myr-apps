use std::{io, mem::offset_of};

pub(super) fn close_inherited() -> io::Result<()> {
    // SAFETY: The helper owns its descriptor table. Only stdin and null output remain.
    if unsafe { libc::syscall(libc::SYS_close_range, 3_u32, u32::MAX, 0_u32) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub(super) fn address_limit() -> io::Result<u64> {
    Ok(super::MEMORY)
}

pub(super) fn confine() -> io::Result<()> {
    use libc::{BPF_ABS, BPF_JEQ, BPF_JMP, BPF_K, BPF_LD, BPF_RET, BPF_W, seccomp_data};
    #[cfg(target_arch = "x86_64")]
    const ARCH: u32 = 0xc000_003e; // AUDIT_ARCH_X86_64
    #[cfg(target_arch = "aarch64")]
    const ARCH: u32 = 0xc000_00b7; // AUDIT_ARCH_AARCH64

    let instruction = |code: u32, k, jt, jf| libc::sock_filter {
        code: code as u16,
        jt,
        jf,
        k,
    };
    let load = |offset| instruction(BPF_LD | BPF_W | BPF_ABS, offset as u32, 0, 0);
    let ret = |action| instruction(BPF_RET | BPF_K, action, 0, 0);
    let mut filter = vec![
        load(offset_of!(seccomp_data, arch)),
        instruction(BPF_JMP | BPF_JEQ | BPF_K, ARCH, 1, 0),
        ret(libc::SECCOMP_RET_KILL_PROCESS),
        load(offset_of!(seccomp_data, nr)),
    ];
    for syscall in [
        libc::SYS_read,
        libc::SYS_write,
        libc::SYS_close,
        libc::SYS_brk,
        libc::SYS_mmap,
        libc::SYS_munmap,
        libc::SYS_mremap,
        libc::SYS_mprotect,
        libc::SYS_madvise,
        libc::SYS_futex,
        libc::SYS_clock_gettime,
        libc::SYS_rt_sigreturn,
        libc::SYS_exit,
        libc::SYS_exit_group,
    ] {
        filter.push(instruction(BPF_JMP | BPF_JEQ | BPF_K, syscall as u32, 0, 1));
        filter.push(ret(libc::SECCOMP_RET_ALLOW));
    }
    filter.push(ret(libc::SECCOMP_RET_ERRNO | libc::EPERM as u32));

    let program = libc::sock_fprog {
        len: filter.len() as u16,
        filter: filter.as_mut_ptr(),
    };
    // SAFETY: The kernel copies the filter synchronously. TSYNC covers all helper threads.
    unsafe {
        if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0
            || libc::syscall(
                libc::SYS_seccomp,
                libc::SECCOMP_SET_MODE_FILTER,
                libc::SECCOMP_FILTER_FLAG_TSYNC,
                &program,
            ) != 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}
