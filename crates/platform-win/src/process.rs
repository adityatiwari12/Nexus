#![expect(unsafe_code, reason = "Windows process and job API")]

use std::{
    fs::File,
    io,
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    process::{Child, Command},
};

use windows::Win32::{
    Foundation::{CloseHandle, HANDLE},
    Security::{
        CreateWellKnownSid, PSID, SECURITY_MAX_SID_SIZE, SID_AND_ATTRIBUTES, SetTokenInformation,
        TOKEN_ADJUST_DEFAULT, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenIntegrityLevel,
        WinLowLabelSid,
    },
    System::{
        Console::{GetStdHandle, STD_OUTPUT_HANDLE, SetStdHandle},
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
            JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JobObjectExtendedLimitInformation, SetInformationJobObject,
        },
        SystemServices::SE_GROUP_INTEGRITY,
        Threading::{CREATE_NO_WINDOW, GetCurrentProcess, IDLE_PRIORITY_CLASS, OpenProcessToken},
    },
};

/// Starts without a window, and optionally only when nothing else needs the
/// processor.
pub fn prepare_command(command: &mut Command, background: bool) {
    let mut flags = CREATE_NO_WINDOW;
    if background {
        flags |= IDLE_PRIORITY_CLASS;
    }
    command.creation_flags(flags.0);
}

/// Holds a process to a limit of memory, keeps it from starting others, and
/// ends it when dropped, even if Nexus itself ends unexpectedly.
#[derive(Debug)]
pub struct ProcessLimits {
    _job: OwnedHandle,
}

impl ProcessLimits {
    pub fn apply(child: &Child, memory: usize) -> io::Result<Self> {
        // SAFETY: takes no pointers, and the new handle is owned from here on.
        let job = unsafe {
            let job = CreateJobObjectW(None, None).map_err(|_| io::Error::last_os_error())?;
            OwnedHandle::from_raw_handle(job.0)
        };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_PROCESS_MEMORY
            | JOB_OBJECT_LIMIT_ACTIVE_PROCESS
            | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
            | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
        limits.BasicLimitInformation.ActiveProcessLimit = 1;
        limits.ProcessMemoryLimit = memory;
        // SAFETY: both handles are open, and the structure is the one this
        // class expects, with its size.
        unsafe {
            SetInformationJobObject(
                HANDLE(job.as_raw_handle()),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            )
            .and_then(|()| {
                AssignProcessToJobObject(HANDLE(job.as_raw_handle()), HANDLE(child.as_raw_handle()))
            })
        }
        .map_err(|_| io::Error::last_os_error())?;
        Ok(Self { _job: job })
    }
}

/// Lowers this process to low integrity, for good. It can then no longer
/// write to the user's files or settings, or send input to other programs.
pub fn restrict_this_process() -> io::Result<()> {
    let mut sid = [0u64; (SECURITY_MAX_SID_SIZE as usize).div_ceil(8)];
    let mut size = size_of_val(&sid) as u32;
    let sid = PSID(sid.as_mut_ptr().cast());
    let mut token = HANDLE::default();
    // SAFETY: `sid` points to an aligned buffer of `size` bytes that lives
    // until the end of this function, and the token is closed exactly once.
    unsafe {
        let result = CreateWellKnownSid(WinLowLabelSid, None, Some(sid), &mut size)
            .and_then(|()| {
                OpenProcessToken(
                    GetCurrentProcess(),
                    TOKEN_QUERY | TOKEN_ADJUST_DEFAULT,
                    &mut token,
                )
            })
            .and_then(|()| {
                let label = TOKEN_MANDATORY_LABEL {
                    Label: SID_AND_ATTRIBUTES {
                        Sid: sid,
                        Attributes: SE_GROUP_INTEGRITY as u32,
                    },
                };
                let result = SetTokenInformation(
                    token,
                    TokenIntegrityLevel,
                    (&raw const label).cast(),
                    size_of_val(&label) as u32 + size,
                );
                let _ = CloseHandle(token);
                result
            });
        result.map_err(io::Error::from)
    }
}

/// Takes the standard output away from everything else in this process.
/// Whatever is printed from now on is dropped.
pub fn take_stdout() -> io::Result<File> {
    // SAFETY: the handle was given to this process at its start, and nothing
    // else uses it after it is replaced here.
    unsafe {
        let handle = GetStdHandle(STD_OUTPUT_HANDLE)?;
        if handle.is_invalid() {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        SetStdHandle(STD_OUTPUT_HANDLE, HANDLE::default())?;
        Ok(File::from_raw_handle(handle.0))
    }
}
