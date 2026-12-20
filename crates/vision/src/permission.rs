//! The permission of macOS to take pictures of the screen.

#[cfg(target_os = "macos")]
mod system {
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        safe fn CGPreflightScreenCaptureAccess() -> bool;
        safe fn CGRequestScreenCaptureAccess() -> bool;
    }

    pub fn permitted() -> bool {
        CGPreflightScreenCaptureAccess()
    }

    pub fn ask() -> bool {
        CGRequestScreenCaptureAccess()
    }
}

#[cfg(not(target_os = "macos"))]
mod system {
    pub fn permitted() -> bool {
        cfg!(windows)
    }

    pub fn ask() -> bool {
        permitted()
    }
}

/// Tells if the program can take pictures of the screen. It asks nobody.
pub fn permitted() -> bool {
    system::permitted()
}

/// Asks the person for the permission. macOS shows its question one time, and
/// it can need a new start of the program after the answer.
pub fn ask() -> bool {
    system::ask()
}
