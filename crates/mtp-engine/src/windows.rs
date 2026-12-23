//! The Win32 calls for following a process that outlives the `mtp` command that started it.
#![allow(unsafe_code)]

use std::time::Duration;

use windows_sys::Win32::Foundation::{
    CloseHandle, FILETIME, HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    WaitForSingleObject,
};

/// Far above what a short command opens, and still scanned in a few milliseconds.
const HANDLE_SCAN_END: usize = 1 << 16;

/// A running process, held open so that its id can't be reused.
pub struct Process(HANDLE);

impl Process {
    /// Opens a process that is still running.
    pub fn open(pid: u32) -> Option<Self> {
        let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
        // SAFETY: the call takes no pointers, and the returned value owns the handle.
        let handle = unsafe { OpenProcess(access, 0, pid) };
        if handle.is_null() {
            return None;
        }
        let process = Self(handle);
        (!process.wait(Duration::ZERO)).then_some(process)
    }

    /// When the process started. With the pid it names one process for good.
    pub fn started(&self) -> Option<u64> {
        const ZERO: FILETIME = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let (mut created, mut exited, mut kernel, mut user) = (ZERO, ZERO, ZERO, ZERO);
        // SAFETY: the handle is open, and each pointer is a distinct valid FILETIME.
        let ok =
            unsafe { GetProcessTimes(self.0, &mut created, &mut exited, &mut kernel, &mut user) };
        let time = u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime);
        (ok != 0).then_some(time)
    }

    /// Waits for the process to end. Returns whether it did.
    pub fn wait(&self, timeout: Duration) -> bool {
        // SAFETY: the handle is open.
        unsafe { WaitForSingleObject(self.0, timeout.as_millis() as u32) == WAIT_OBJECT_0 }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: the handle is open and never used again.
        unsafe { CloseHandle(self.0) };
    }
}

/// Stops child processes from inheriting any handle this process has now. A caller's pipe can
/// arrive here more than once, as standard output and as a stray copy, and with any copy in
/// the emulator the caller would wait until Android stops. Standard library calls that start
/// a process make their own inheritable copies afterwards, so they keep working.
pub fn keep_handles_private() {
    // Handle values are small multiples of four.
    for value in (4..HANDLE_SCAN_END).step_by(4) {
        // SAFETY: only a flag changes, and an unused value only makes the call fail.
        unsafe { SetHandleInformation(value as HANDLE, HANDLE_FLAG_INHERIT, 0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_is_running_and_has_a_stable_start_time() {
        let started = || Process::open(std::process::id()).unwrap().started();
        assert!(started().unwrap() > 0);
        assert_eq!(started(), started());
    }

    #[test]
    fn a_stray_inheritable_handle_becomes_private() {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::GetHandleInformation;

        let file = tempfile::tempfile().unwrap();
        let handle = file.as_raw_handle() as HANDLE;
        let flags = || {
            let mut flags = 0;
            // SAFETY: the file keeps the handle open, and `flags` is a valid pointer.
            assert_ne!(unsafe { GetHandleInformation(handle, &mut flags) }, 0);
            flags & HANDLE_FLAG_INHERIT
        };
        // SAFETY: the file keeps the handle open.
        unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) };
        assert_ne!(flags(), 0);
        keep_handles_private();
        assert_eq!(flags(), 0);
    }

    #[test]
    fn an_exited_process_is_not_open() {
        let mut command = std::process::Command::new("cmd");
        let mut child = command.args(["/c", "exit"]).spawn().unwrap();
        child.wait().unwrap();
        assert!(Process::open(child.id()).is_none());
    }
}
