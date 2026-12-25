#![expect(unsafe_code, reason = "Windows power API")]

use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

/// Whether the computer runs on its battery. False if that is not known.
pub fn on_battery() -> bool {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: `status` is a valid output buffer.
    let known = unsafe { GetSystemPowerStatus(&mut status) }.is_ok();
    // 0 is offline, 1 online and 255 unknown.
    known && status.ACLineStatus == 0
}
