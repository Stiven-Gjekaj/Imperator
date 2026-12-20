//! Plays the sounds of the board on a thread of its own.

use std::io::Cursor;
use std::thread;
use std::time::Duration;

use crossbeam_channel::{RecvTimeoutError, Sender, unbounded};
use rodio::{Decoder, DeviceSinkBuilder, Source};

/// After this time with no sound, the thread closes the device. An open
/// device uses the processor and keeps wireless headphones awake.
const QUIET: Duration = Duration::from_secs(10);

struct Order {
    wav: Vec<u8>,
    volume: f32,
}

pub struct Speaker {
    orders: Sender<Order>,
}

impl Speaker {
    pub fn start() -> Speaker {
        let (orders, list) = unbounded::<Order>();
        thread::Builder::new()
            .name("sound".to_string())
            .spawn(move || {
                let mut device = None;
                loop {
                    let order = if device.is_none() {
                        list.recv().map_err(|_| RecvTimeoutError::Disconnected)
                    } else {
                        list.recv_timeout(QUIET)
                    };
                    match order {
                        Ok(order) => {
                            if device.is_none() {
                                // A computer with no sound device is silent.
                                device = DeviceSinkBuilder::open_default_sink().ok();
                                if let Some(device) = &mut device {
                                    device.log_on_drop(false);
                                }
                            }
                            if let Some(device) = &device
                                && let Ok(sound) = Decoder::new(Cursor::new(order.wav))
                            {
                                device.mixer().add(sound.amplify(order.volume));
                            }
                        }
                        Err(RecvTimeoutError::Timeout) => device = None,
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
            })
            .expect("the system starts a thread");
        Speaker { orders }
    }

    /// Plays a WAV file. The volume is from 0 to 1.
    pub fn play(&self, wav: &[u8], volume: f32) {
        // In a build for tests, a variable stops all sounds.
        let silent = cfg!(debug_assertions) && std::env::var_os("IMPERATOR_SILENT").is_some();
        if volume <= 0.0 || silent {
            return;
        }
        let _ = self.orders.send(Order {
            wav: wav.to_vec(),
            volume: volume.min(1.0),
        });
    }
}
