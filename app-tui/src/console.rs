//! The Windows console of a native window. `app-tui.exe` is a console program (the terminal toolboxes need a console),
//! so Windows gives a double-clicked `app-tui.exe` a console window of its own, which stayed open, blank, beside the
//! dashboard for as long as it ran. A native window lets go of a console that was made for it alone, and the
//! processes it starts are given no console window. No-ops elsewhere.

use std::process::Command;

/// Let go of this process's console when no other process shares it (Windows made it for this process at start-up).
/// A console shared with the shell that started us (`app-tui --gui` typed in a terminal) is kept.
///
/// The standard handles that pointed at the freed console are cleared. Left in place they keep the closed values, which
/// Windows gives out again to a later file or pipe: a `print!` then writes into that object, or fails and panics (a
/// window self test died this way, with exit code 101 and no report). Rust discards output to a null handle.
pub fn release_own_console() {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        #[link(name = "kernel32")]
        extern "system" {
            fn GetConsoleProcessList(list: *mut u32, count: u32) -> u32;
            fn FreeConsole() -> i32;
            fn GetStdHandle(which: u32) -> *mut c_void;
            fn SetStdHandle(which: u32, handle: *mut c_void) -> i32;
            fn GetFileType(handle: *mut c_void) -> u32;
        }
        // STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE; a console is a character device.
        const STANDARD: [u32; 3] = [-10i32 as u32, -11i32 as u32, -12i32 as u32];
        const FILE_TYPE_CHAR: u32 = 2;
        let mut ids = [0u32; 2];
        // SAFETY: `ids` is a valid buffer of `ids.len()` process ids; the call returns the total number attached
        // (0 when there is no console), and FreeConsole only detaches this process. The handle calls read and replace this
        // process's own standard handles; `GetFileType` accepts any value.
        unsafe {
            if GetConsoleProcessList(ids.as_mut_ptr(), ids.len() as u32) == 1 {
                // A handle redirected to a file or a pipe is not the console's and stays.
                let console = STANDARD.map(|which| GetFileType(GetStdHandle(which)) == FILE_TYPE_CHAR);
                FreeConsole();
                for (which, was_console) in STANDARD.into_iter().zip(console) {
                    if was_console {
                        SetStdHandle(which, std::ptr::null_mut());
                    }
                }
            }
        }
    }
}

/// Start `cmd` without a console window: a process started by a window that has no console would otherwise get a
/// new one.
pub fn without_console_window(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}
