//! What the app takes of the computer's memory, and what is left.

/// How much more the system lets the app have, in MiB.
#[cfg(windows)]
pub(crate) fn spare() -> f64 {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut now = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: the place lives for the call and is as large as it says.
    if unsafe { GlobalMemoryStatusEx(&mut now) }.is_err() { return 0.0 }
    now.ullAvailPhys as f64 / 1_048_576.0
}
#[cfg(not(windows))]
pub(crate) fn spare() -> f64 { 2048.0 }

/// What the app takes, in bytes, as the Task Manager counts it.
#[cfg(windows)]
pub fn taken() -> Option<u64> {
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2};
    use windows::Win32::System::Threading::GetCurrentProcess;
    let mut now = PROCESS_MEMORY_COUNTERS_EX2::default();
    // Older ones of Windows 10 only fill all but its last two numbers.
    for size in [size_of_val(&now), size_of_val(&now) - 16] {
        // SAFETY: the place lives for the call and is at least as large as it says.
        if unsafe { GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut now).cast::<PROCESS_MEMORY_COUNTERS>(), size as u32) }.is_ok() {
            return Some(if now.PrivateWorkingSetSize > 0 { now.PrivateWorkingSetSize } else { now.PrivateUsage } as u64);
        }
    }
    None
}
#[cfg(not(windows))]
pub fn taken() -> Option<u64> { None }
