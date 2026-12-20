//! The size of the text and the motion that the person selected for the full
//! system.

use std::process::{Command, Stdio};

/// What the system asks of each application.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Comfort {
    /// 1.0 is the usual size of the text.
    pub scale: f32,
    /// The person wants no animations.
    pub still: bool,
}

impl Default for Comfort {
    fn default() -> Comfort {
        Comfort {
            scale: 1.0,
            still: false,
        }
    }
}

/// Asks the system. This starts a program, so the window must not wait for it.
pub fn read() -> Comfort {
    let usual = Comfort::default();
    // A test selects a size.
    #[cfg(debug_assertions)]
    if let Ok(scale) = std::env::var("IMPERATOR_SCALE") {
        let scale = scale.parse().map_or(usual.scale, limit);
        return Comfort { scale, still: true };
    }
    if cfg!(target_os = "macos") {
        let ask = |key| {
            run(
                "/usr/bin/defaults",
                &["read", "com.apple.universalaccess", key],
            )
        };
        Comfort {
            scale: ask("FontSizeCategory").map_or(usual.scale, |text| apple_scale(&text)),
            still: ask("reduceMotion").is_some_and(|text| text.trim() == "1"),
        }
    } else if cfg!(windows) {
        let ask = |key, name| run("reg", &["query", key, "/v", name]);
        let scale = ask(r"HKCU\Software\Microsoft\Accessibility", "TextScaleFactor");
        let motion = ask(r"HKCU\Control Panel\Desktop", "UserPreferencesMask");
        Comfort {
            scale: scale.map_or(usual.scale, |text| windows_scale(&text)),
            still: motion.is_some_and(|text| windows_still(&text)),
        }
    } else {
        let ask = |key| run("gsettings", &["get", "org.gnome.desktop.interface", key]);
        let scale = ask("text-scaling-factor").and_then(|text| text.trim().parse().ok());
        Comfort {
            scale: scale.map_or(usual.scale, limit),
            still: ask("enable-animations").is_some_and(|text| text.trim() == "false"),
        }
    }
}

fn run(program: &str, arguments: &[&str]) -> Option<String> {
    let mut command = Command::new(program);
    command.args(arguments).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(NO_WINDOW);
    }
    let answer = command.output().ok()?;
    let text = String::from_utf8_lossy(&answer.stdout).into_owned();
    answer.status.success().then_some(text)
}

fn limit(scale: f32) -> f32 {
    if scale.is_finite() {
        scale.clamp(0.8, 2.0)
    } else {
        1.0
    }
}

/// macOS has a name for each size, and the line `global` is for all
/// applications.
fn apple_scale(text: &str) -> f32 {
    let line = text.lines().find(|line| line.contains("global"));
    let name = line.and_then(|line| line.split('=').nth(1));
    let name = name.unwrap_or_default();
    let name = name.trim().trim_matches([';', '"', ' ']);
    let name = name.trim_start_matches("UICTContentSizeCategory");
    // The sizes of the usual text in points. The usual one is 17.
    let points = match name {
        "XXXS" | "XXS" | "XS" => 14.0,
        "S" => 15.0,
        "M" => 16.0,
        "XL" => 19.0,
        "XXL" => 21.0,
        "XXXL" => 23.0,
        "AX1" | "AccessibilityM" => 28.0,
        "AX2" | "AccessibilityL" => 33.0,
        large if large.starts_with("AX") || large.starts_with("Accessibility") => 34.0,
        _ => 17.0,
    };
    limit(points / 17.0)
}

/// The last word of the answer is a number such as `0x96`, in percent.
fn windows_scale(text: &str) -> f32 {
    let number = text.split_whitespace().last();
    let number = number.and_then(|word| word.strip_prefix("0x"));
    let number = number.and_then(|word| u16::from_str_radix(word, 16).ok());
    number.map_or(1.0, |percent| limit(f32::from(percent) / 100.0))
}

/// The second bit of the fifth byte is the animation in the windows.
fn windows_still(text: &str) -> bool {
    let bytes = text.split_whitespace().last().unwrap_or_default();
    let byte = bytes.get(8..10);
    let byte = byte.and_then(|byte| u8::from_str_radix(byte, 16).ok());
    byte.is_some_and(|byte| byte & 2 == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_sizes_of_macos() {
        let text = |size: &str| {
            format!("{{\n    \"com.apple.mail\" = UseGlobal;\n    global = {size};\n}}\n")
        };
        assert_eq!(apple_scale(&text("DEFAULT")), 1.0);
        assert_eq!(apple_scale(&text("UICTContentSizeCategoryL")), 1.0);
        assert!(apple_scale(&text("XXL")) > 1.2);
        let large = text("UICTContentSizeCategoryAccessibilityXXXL");
        assert_eq!(apple_scale(&large), 2.0);
        assert!(apple_scale(&text("\"XS\"")) < 0.9);
        assert_eq!(apple_scale(""), 1.0);
    }

    #[test]
    fn reads_the_registry_of_windows() {
        let line =
            |value: &str| format!("\r\nHKEY_CURRENT_USER\\A\r\n    Name    REG_X    {value}\r\n");
        assert_eq!(windows_scale(&line("0x96")), 1.5);
        assert_eq!(windows_scale(&line("0xe1")), 2.0);
        assert_eq!(windows_scale(&line("no")), 1.0);
        assert!(!windows_still(&line("9E1E078012000000")));
        assert!(windows_still(&line("9012038010000000")));
        assert!(!windows_still(""));
    }
}
