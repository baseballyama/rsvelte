// On Linux, glibc's malloc: a run is short and has many threads, and mimalloc keeps pages for each
// size on each thread, which was over half of the memory of `format`.
#[cfg(any(feature = "metrics", not(all(target_os = "linux", target_env = "gnu"))))]
#[global_allocator]
static ALLOCATOR: rsvelte_command_line::Allocator = rsvelte_command_line::Allocator;

use std::process::ExitCode;

fn main() -> ExitCode {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    share_heaps();
    #[cfg(unix)]
    if detaches() {
        return detached::run(rsvelte_command_line::release);
    }
    rsvelte_command_line::release()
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

/// Whether this run works in a child: the server `lsp` exits once, when its editor is gone.
#[cfg(unix)]
fn detaches() -> bool {
    std::env::var_os("RSVELTE_NO_FORK").is_none()
        && std::env::args_os()
            .nth(1)
            .is_none_or(|command| command != "lsp")
}

/// A run in a forked child, so that the kernel frees the child's memory after the shell has its
/// exit code: freeing tens of megabytes one 4 KiB page at a time takes milliseconds.
#[cfg(unix)]
#[expect(
    unsafe_code,
    reason = "fork, pipes and signals have no safe interface in std"
)]
mod detached {
    use std::process::ExitCode;

    /// Runs `work` in a child and exits with its code as soon as the child has closed its output.
    pub(super) fn run(work: fn() -> ExitCode) -> ExitCode {
        let mut fds = [0; 2];
        // SAFETY: `fds` has room for the two descriptors.
        if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
            return work();
        }
        let [read, write] = fds;
        // SAFETY: no other thread runs yet, so the child may run anything.
        match unsafe { libc::fork() } {
            -1 => {
                close(read);
                close(write);
                work()
            }
            0 => {
                close(read);
                child(work, write)
            }
            child => {
                close(write);
                parent(read, child)
            }
        }
    }

    fn child(work: fn() -> ExitCode, report: libc::c_int) -> ExitCode {
        #[cfg(target_os = "linux")]
        follow_parent();
        let code = work();
        let byte = (0..=u8::MAX)
            .find(|&n| ExitCode::from(n) == code)
            .unwrap_or(1);
        drop(std::io::Write::flush(&mut std::io::stdout()));
        // A reader of the output, such as `$(rsvelte format)`, sees its end before the teardown.
        silence_output();
        // SAFETY: `report` is the open write end of the pipe, and `byte` is one readable byte.
        unsafe {
            libc::write(report, (&raw const byte).cast(), 1);
        }
        code
    }

    /// Ends this child when the parent dies first, as when `timeout` kills the command's process.
    #[cfg(target_os = "linux")]
    fn follow_parent() {
        // SAFETY: each call only reads or sets this process's own state.
        let parent = unsafe { libc::getppid() };
        // SAFETY: as above.
        unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) };
        // SAFETY: as above.
        if unsafe { libc::getppid() } != parent {
            // SAFETY: as above; the parent died before the signal was set.
            unsafe { libc::_exit(1) };
        }
    }

    fn silence_output() {
        // SAFETY: the path is a C string.
        let null = unsafe { libc::open(c"/dev/null".as_ptr(), libc::O_WRONLY) };
        if null < 0 {
            return;
        }
        for output in [libc::STDOUT_FILENO, libc::STDERR_FILENO] {
            // SAFETY: both descriptors are this process's own.
            unsafe { libc::dup2(null, output) };
        }
        close(null);
    }

    fn parent(report: libc::c_int, child: libc::pid_t) -> ExitCode {
        let mut byte = 0u8;
        let got = loop {
            // SAFETY: `byte` has room for the one byte read.
            let n = unsafe { libc::read(report, (&raw mut byte).cast(), 1) };
            if n >= 0 || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
                break n;
            }
        };
        if got == 1 {
            return ExitCode::from(byte);
        }
        died(child)
    }

    /// The code of a child that ended without reporting one; a signal ends the parent too, so the
    /// shell sees the crash.
    fn died(child: libc::pid_t) -> ExitCode {
        let mut status = 0;
        // SAFETY: `child` is this process's child, and `status` has room for its status.
        while unsafe { libc::waitpid(child, &raw mut status, 0) } == -1 {
            if std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
                return ExitCode::FAILURE;
            }
        }
        if libc::WIFSIGNALED(status) {
            let signal = libc::WTERMSIG(status);
            // SAFETY: restoring the default action touches only this process.
            unsafe { libc::signal(signal, libc::SIG_DFL) };
            // SAFETY: raising a signal touches only this process.
            unsafe { libc::raise(signal) };
        }
        if libc::WIFEXITED(status) {
            return ExitCode::from(u8::try_from(libc::WEXITSTATUS(status)).unwrap_or(1));
        }
        ExitCode::FAILURE
    }

    fn close(fd: libc::c_int) {
        // SAFETY: `fd` is a descriptor this process opened and no longer uses.
        unsafe {
            libc::close(fd);
        }
    }
}
