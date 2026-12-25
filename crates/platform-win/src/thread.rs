#![expect(unsafe_code, reason = "Windows thread API")]

use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
};

/// Lets this thread give way to everything the user is waiting for.
pub fn lower_thread_priority() {
    // SAFETY: the pseudo handle always refers to the calling thread. If this
    // fails, the thread keeps its normal priority.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
}
