//! The permission of macOS to move the mouse and to read the keys.

#[cfg(target_os = "macos")]
mod system {
    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        safe fn AXIsProcessTrusted() -> bool;
    }

    pub fn permitted() -> bool {
        AXIsProcessTrusted()
    }
}

#[cfg(not(target_os = "macos"))]
mod system {
    pub fn permitted() -> bool {
        cfg!(windows)
    }
}

/// Tells if the program can move the mouse. It asks nobody.
pub fn permitted() -> bool {
    system::permitted()
}
