// On Linux, glibc's malloc: a run is short and has many threads, and mimalloc keeps pages for each
// size on each thread, which was over half of the memory of `format`.
#[cfg(any(feature = "metrics", not(all(target_os = "linux", target_env = "gnu"))))]
#[global_allocator]
static ALLOCATOR: rsvelte_command_line::Allocator = rsvelte_command_line::Allocator;

fn main() -> std::process::ExitCode {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    share_heaps();
    let code = rsvelte_command_line::release();
    #[cfg(target_os = "linux")]
    if std::env::var_os("RSVELTE_NO_HANDOFF").is_none() {
        drop(std::io::Write::flush(&mut std::io::stdout()));
        memory_handoff::hand_off();
    }
    code
}

/// Limits glibc to a heap for each worker and one for the main thread, so that the threads that
/// only list files do not get heaps of their own.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[expect(unsafe_code, reason = "glibc has no other interface for this")]
fn share_heaps() {
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let heaps = libc::c_int::try_from(workers + 1).unwrap_or(libc::c_int::MAX);
    // SAFETY: `mallopt` takes any value, and no other thread runs yet.
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, heaps);
    }
}

/// Hands this process's memory to a child that outlives it, so that the kernel frees the memory
/// after the shell has the exit code: freeing tens of megabytes one 4 KiB page at a time takes
/// milliseconds, and the last process that uses an address space frees it.
#[cfg(target_os = "linux")]
#[expect(
    unsafe_code,
    reason = "a process that shares this one's memory has no safe interface in std"
)]
mod memory_handoff {
    use std::ffi::c_void;

    /// The child's stack: it makes a few system calls and keeps no frame of its own.
    const STACK: usize = 16 << 10;

    /// Starts the child; when it cannot, this process frees its own memory as before.
    pub(super) fn hand_off() {
        let stack = Box::leak(vec![0u8; STACK].into_boxed_slice());
        let top = stack.as_mut_ptr_range().end.cast::<c_void>();
        // The child may first run after this process has exited, when it can no longer ask
        // which process was its parent.
        let parent = std::ptr::without_provenance_mut(std::process::id() as usize);
        // SAFETY: the child shares this memory, runs only `outlive` on its own stack, and
        // touches no memory but that stack; it has no exit signal, as nothing waits for it.
        unsafe {
            libc::clone(outlive, top, libc::CLONE_VM, parent);
        }
    }

    /// The child: closes its copy of the descriptors, so that readers of the output see its end,
    /// and dies with the parent.
    extern "C" fn outlive(parent: *mut c_void) -> libc::c_int {
        let parent = libc::pid_t::try_from(parent.addr()).unwrap_or(-1);
        // SAFETY: each call only reads or sets this process's own state.
        unsafe { libc::syscall(libc::SYS_close_range, 0, libc::c_uint::MAX, 0) };
        // SAFETY: as above.
        unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) };
        // SAFETY: as above.
        while unsafe { libc::getppid() } == parent {
            // SAFETY: as above; the death signal ends the wait.
            unsafe { libc::pause() };
        }
        // SAFETY: as above; the parent died before the death signal was set, or before the child
        // ran.
        unsafe { libc::syscall(libc::SYS_exit, 0) };
        0
    }
}
