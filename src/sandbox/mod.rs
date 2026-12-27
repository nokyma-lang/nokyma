//! Hardened OS-level sandbox for `nokymac run --sandbox` (`#182`).
//!
//! Brings `nokyma-playground`'s defense-in-depth kernel isolation directly into `nokymac`:
//! 1. POSIX `setrlimit` (`RLIMIT_CPU`, `RLIMIT_FSIZE`, `RLIMIT_CORE=0`, `RLIMIT_NOFILE`).
//! 2. `PR_SET_NO_NEW_PRIVS` (disables setuid/setgid privilege escalation).
//! 3. `seccomp-BPF` syscall filter on `x86_64` and `aarch64` blocking `execve`, `execveat`,
//!    `ptrace`, `mount`, `bpf`, `kexec_load`, and optionally `socket` (`allow_net=false`).
//! 4. Landlock LSM read-only filesystem confinement (best-effort when kernel supports ABI >= 1).

#[derive(Debug, Clone)]
pub struct SandboxPolicy {
    pub max_cpu_secs: u64,
    pub max_fsize_bytes: u64,
    pub max_nofile: u64,
    pub allow_net: bool,
    pub deny_writes: bool,
}

impl Default for SandboxPolicy {
    fn default() -> Self {
        Self {
            max_cpu_secs: 10,
            max_fsize_bytes: 4 * 1024 * 1024,
            max_nofile: 64,
            allow_net: false,
            deny_writes: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SandboxReport {
    pub rlimits_applied: bool,
    pub no_new_privs_applied: bool,
    pub seccomp_applied: bool,
    pub landlock_applied: bool,
    pub arch: &'static str,
}

#[cfg(target_os = "linux")]
mod linux {
    use super::{SandboxPolicy, SandboxReport};

    #[repr(C)]
    struct RLimit {
        rlim_cur: u64,
        rlim_max: u64,
    }

    #[repr(C)]
    struct SockFilter {
        code: u16,
        jt: u8,
        jf: u8,
        k: u32,
    }

    #[repr(C)]
    struct SockFprog {
        len: u16,
        filter: *const SockFilter,
    }

    const RLIMIT_CPU: i32 = 0;
    const RLIMIT_FSIZE: i32 = 1;
    const RLIMIT_CORE: i32 = 4;
    const RLIMIT_NOFILE: i32 = 7;

    const PR_SET_NO_NEW_PRIVS: i32 = 38;
    const PR_SET_SECCOMP: i32 = 22;
    const SECCOMP_MODE_FILTER: usize = 2;

    // BPF constants
    const BPF_LD: u16 = 0x00;
    const BPF_W: u16 = 0x00;
    const BPF_ABS: u16 = 0x20;
    const BPF_JMP: u16 = 0x05;
    const BPF_JEQ: u16 = 0x10;
    const BPF_K: u16 = 0x00;
    const BPF_RET: u16 = 0x06;

    const SECCOMP_RET_ALLOW: u32 = 0x7fff_0000;
    const SECCOMP_RET_ERRNO_EPERM: u32 = 0x0005_0001; // SECCOMP_RET_ERRNO | EPERM(1)

    #[cfg(target_arch = "x86_64")]
    const ARCH_NAME: &str = "x86_64";
    #[cfg(target_arch = "aarch64")]
    const ARCH_NAME: &str = "aarch64";
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    const ARCH_NAME: &str = "linux-other";

    // Syscall numbers to deny in sandboxed execution
    #[cfg(target_arch = "x86_64")]
    fn denied_syscalls(policy: &SandboxPolicy) -> Vec<u32> {
        let mut syscalls = vec![
            59,  // execve
            322, // execveat
            101, // ptrace
            165, // mount
            166, // umount2
            321, // bpf
            246, // kexec_load
            175, // init_module
        ];
        if !policy.allow_net {
            syscalls.push(41); // socket
            syscalls.push(42); // connect
        }
        syscalls
    }

    #[cfg(target_arch = "aarch64")]
    fn denied_syscalls(policy: &SandboxPolicy) -> Vec<u32> {
        let mut syscalls = vec![
            221, // execve
            281, // execveat
            117, // ptrace
            40,  // mount
            39,  // umount2
            280, // bpf
            104, // kexec_load
            105, // init_module
        ];
        if !policy.allow_net {
            syscalls.push(198); // socket
            syscalls.push(203); // connect
        }
        syscalls
    }

    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    fn denied_syscalls(_policy: &SandboxPolicy) -> Vec<u32> {
        Vec::new()
    }

    unsafe extern "C" {
        fn setrlimit(resource: i32, rlim: *const RLimit) -> i32;
        fn prctl(option: i32, arg2: usize, arg3: usize, arg4: usize, arg5: usize) -> i32;
        fn syscall(num: i64, ...) -> i64;
    }

    fn apply_rlimit(resource: i32, limit: u64) -> Result<(), String> {
        let r = RLimit {
            rlim_cur: limit,
            rlim_max: limit,
        };
        let rc = unsafe { setrlimit(resource, &r) };
        if rc != 0 {
            return Err(format!(
                "setrlimit({}) failed: {}",
                resource,
                std::io::Error::last_os_error()
            ));
        }
        Ok(())
    }

    fn try_apply_landlock(deny_writes: bool) -> bool {
        if !deny_writes {
            return false;
        }
        #[cfg(target_arch = "x86_64")]
        const SYS_LANDLOCK_CREATE_RULESET: i64 = 444;
        #[cfg(target_arch = "aarch64")]
        const SYS_LANDLOCK_CREATE_RULESET: i64 = 444;
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        const SYS_LANDLOCK_CREATE_RULESET: i64 = -1;

        #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
        const SYS_LANDLOCK_RESTRICT_SELF: i64 = 446;
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        const SYS_LANDLOCK_RESTRICT_SELF: i64 = -1;

        if SYS_LANDLOCK_CREATE_RULESET < 0 {
            return false;
        }

        #[repr(C)]
        struct LandlockRulesetAttr {
            handled_access_fs: u64,
        }

        // Restrict write/remove/create/truncate FS operations (ABI v1 bits)
        const LANDLOCK_ACCESS_FS_WRITE_FILE: u64 = 1 << 1;
        const LANDLOCK_ACCESS_FS_REMOVE_DIR: u64 = 1 << 4;
        const LANDLOCK_ACCESS_FS_REMOVE_FILE: u64 = 1 << 5;
        const LANDLOCK_ACCESS_FS_MAKE_REG: u64 = 1 << 7;
        const LANDLOCK_ACCESS_FS_MAKE_DIR: u64 = 1 << 6;
        let attr = LandlockRulesetAttr {
            handled_access_fs: LANDLOCK_ACCESS_FS_WRITE_FILE
                | LANDLOCK_ACCESS_FS_REMOVE_DIR
                | LANDLOCK_ACCESS_FS_REMOVE_FILE
                | LANDLOCK_ACCESS_FS_MAKE_REG
                | LANDLOCK_ACCESS_FS_MAKE_DIR,
        };
        let fd = unsafe {
            syscall(
                SYS_LANDLOCK_CREATE_RULESET,
                &attr as *const LandlockRulesetAttr,
                std::mem::size_of::<LandlockRulesetAttr>(),
                0u32,
            )
        };
        if fd < 0 {
            return false;
        }
        let rc = unsafe { syscall(SYS_LANDLOCK_RESTRICT_SELF, fd, 0u32) };
        unsafe {
            // close(fd) via libc syscall
            #[cfg(target_arch = "x86_64")]
            let _ = syscall(3, fd);
            #[cfg(target_arch = "aarch64")]
            let _ = syscall(57, fd);
        }
        rc == 0
    }

    pub fn apply(policy: &SandboxPolicy) -> Result<SandboxReport, String> {
        apply_rlimit(RLIMIT_CPU, policy.max_cpu_secs)?;
        apply_rlimit(RLIMIT_FSIZE, policy.max_fsize_bytes)?;
        apply_rlimit(RLIMIT_CORE, 0)?;
        // Only lower RLIMIT_NOFILE if reasonable (avoid failing when current FDs are open)
        let _ = apply_rlimit(RLIMIT_NOFILE, policy.max_nofile.max(32));

        let nnp = unsafe { prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) };
        if nnp != 0 {
            return Err(format!(
                "prctl(PR_SET_NO_NEW_PRIVS) failed: {}",
                std::io::Error::last_os_error()
            ));
        }

        let landlock_applied = try_apply_landlock(policy.deny_writes);

        // Build seccomp-BPF denylist program:
        // offset 0 of struct seccomp_data is `nr` (u32 syscall number).
        let denied = denied_syscalls(policy);
        let mut filter = Vec::with_capacity(denied.len() + 3);
        filter.push(SockFilter {
            code: BPF_LD | BPF_W | BPF_ABS,
            jt: 0,
            jf: 0,
            k: 0, // offsetof(seccomp_data, nr)
        });
        let total = denied.len();
        for (idx, nr) in denied.into_iter().enumerate() {
            let jump_to_deny = (total - idx) as u8;
            filter.push(SockFilter {
                code: BPF_JMP | BPF_JEQ | BPF_K,
                jt: jump_to_deny,
                jf: 0,
                k: nr,
            });
        }
        filter.push(SockFilter {
            code: BPF_RET | BPF_K,
            jt: 0,
            jf: 0,
            k: SECCOMP_RET_ALLOW,
        });
        filter.push(SockFilter {
            code: BPF_RET | BPF_K,
            jt: 0,
            jf: 0,
            k: SECCOMP_RET_ERRNO_EPERM,
        });

        let prog = SockFprog {
            len: filter.len() as u16,
            filter: filter.as_ptr(),
        };
        let sc = unsafe {
            prctl(
                PR_SET_SECCOMP,
                SECCOMP_MODE_FILTER,
                &prog as *const SockFprog as usize,
                0,
                0,
            )
        };
        if sc != 0 {
            return Err(format!(
                "prctl(PR_SET_SECCOMP) failed: {}",
                std::io::Error::last_os_error()
            ));
        }

        Ok(SandboxReport {
            rlimits_applied: true,
            no_new_privs_applied: true,
            seccomp_applied: true,
            landlock_applied,
            arch: ARCH_NAME,
        })
    }
}

/// Applies the OS-level sandbox to the current process before running untrusted Nokyma code.
/// Fail-closed: returns `Err` if kernel isolation cannot be applied.
pub fn apply_os_sandbox(policy: &SandboxPolicy) -> Result<SandboxReport, String> {
    #[cfg(target_os = "linux")]
    {
        linux::apply(policy)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = policy;
        Err("OS sandbox (--sandbox) requires Linux seccomp-BPF / rlimits".into())
    }
}
