//! Takes pictures of the screen.

use image::RgbaImage;

use crate::Grid;

#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("there is no screen with the number {0}")]
    NoMonitor(usize),
    #[error("cannot take a picture of the screen: {0}")]
    System(String),
    #[error("this program cannot take pictures of the screen on this system")]
    NotSupported,
}

/// Something that shows a board.
pub trait Screen {
    /// Takes a picture of an area, or of all.
    fn capture(&mut self, area: Option<Area>) -> Result<RgbaImage, CaptureError>;
    /// The area of the full screen.
    fn area(&self) -> Area;
}

/// A part of the screen, in the unit of the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Area {
    /// The part of `self` that contains a board, and the place of the board
    /// in a picture of this part. The grid is for a picture of `self` that
    /// has `pixels` pixels in a row.
    pub fn around(&self, grid: &Grid, pixels: u32) -> (Area, Grid) {
        // A dense screen has more than one pixel for each unit.
        let scale = pixels as f32 / self.width as f32;
        let start = |v: f32| (v / scale).floor().max(0.0);
        let (x, y) = (start(grid.left), start(grid.top));
        let end = |start: f32, size: f32, limit: u32| {
            ((start + 8.0 * size) / scale).ceil().min(limit as f32)
        };
        let area = Area {
            x: self.x + x as i32,
            y: self.y + y as i32,
            width: (end(grid.left, grid.width, self.width) - x) as u32,
            height: (end(grid.top, grid.height, self.height) - y) as u32,
        };
        (area, grid.relative(x * scale, y * scale))
    }

    /// The place of a pixel of a picture with `pixels` pixels in a row.
    pub fn point(&self, (x, y): (f32, f32), pixels: u32) -> (f32, f32) {
        let scale = pixels as f32 / self.width as f32;
        (self.x as f32 + x / scale, self.y as f32 + y / scale)
    }
}

#[cfg(any(target_os = "macos", windows))]
mod system {
    use image::RgbaImage;
    use xcap::{Monitor, XCapError};

    use super::{Area, CaptureError, Screen};

    impl From<XCapError> for CaptureError {
        fn from(error: XCapError) -> CaptureError {
            CaptureError::System(error.to_string())
        }
    }

    /// One screen of this computer.
    pub struct Display {
        monitor: Monitor,
        area: Area,
    }

    // SAFETY: On Windows, a monitor holds only an `HMONITOR`. This is the
    // number of a screen, not a pointer to memory. Each thread can use it.
    #[cfg(windows)]
    unsafe impl Send for Display {}

    impl Display {
        /// The number of screens of this computer.
        pub fn count() -> usize {
            Monitor::all().map_or(0, |monitors| monitors.len())
        }

        /// The main screen is number 0.
        pub fn open(number: usize) -> Result<Display, CaptureError> {
            let mut monitors = Monitor::all()?;
            monitors.sort_by_key(|m| !m.is_primary().unwrap_or(false));
            if number >= monitors.len() {
                return Err(CaptureError::NoMonitor(number));
            }
            let monitor = monitors.swap_remove(number);
            let area = Area {
                x: monitor.x()?,
                y: monitor.y()?,
                width: monitor.width()?,
                height: monitor.height()?,
            };
            Ok(Display { monitor, area })
        }
    }

    impl Screen for Display {
        fn capture(&mut self, area: Option<Area>) -> Result<RgbaImage, CaptureError> {
            let Some(area) = area else {
                return Ok(self.monitor.capture_image()?);
            };
            let (x, y) = (area.x - self.area.x, area.y - self.area.y);
            let (x, y) = (x.max(0) as u32, y.max(0) as u32);
            Ok(self.monitor.capture_region(x, y, area.width, area.height)?)
        }

        fn area(&self) -> Area {
            self.area
        }
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod system {
    use image::RgbaImage;

    use super::{Area, CaptureError, Screen};

    /// This system has no screen that the program can read.
    pub enum Display {}

    impl Display {
        pub fn count() -> usize {
            0
        }

        pub fn open(_: usize) -> Result<Display, CaptureError> {
            Err(CaptureError::NotSupported)
        }
    }

    impl Screen for Display {
        fn capture(&mut self, _: Option<Area>) -> Result<RgbaImage, CaptureError> {
            match *self {}
        }

        fn area(&self) -> Area {
            match *self {}
        }
    }
}

pub use system::Display;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_can_own_the_screen() {
        fn owned_by_a_thread<T: Send + 'static>() {}
        owned_by_a_thread::<Display>();
    }

    #[test]
    fn the_area_around_a_board_is_the_same_board() {
        // The screen has two pixels for each unit, and is at the right of
        // another screen.
        let screen = Area {
            x: 1000,
            y: 50,
            width: 800,
            height: 600,
        };
        let grid = Grid {
            left: 101.0,
            top: 60.0,
            width: 90.0,
            height: 90.0,
        };
        let (area, inside) = screen.around(&grid, 1600);
        assert_eq!((area.x, area.y), (1050, 80));
        assert_eq!((area.width, area.height), (361, 360));
        assert_eq!((inside.left, inside.top), (1.0, 0.0));
        let before = screen.point((101.0 + 45.0, 60.0 + 45.0), 1600);
        let after = area.point((1.0 + 45.0, 45.0), area.width * 2);
        assert_eq!(before, after);
        assert_eq!(before, (1073.0, 102.5));
    }
}
