use rusb::{Context, UsbContext};
use slint::SharedString;
use std::thread;
use std::time::Duration;

slint::include_modules!();

const VENDOR_ID: u16 = 0x04d9;
const PRODUCT_ID: u16 = 0x1702;
const ENDPOINT: u8 = 0x81;

/// Convert a HID keycode + shift state into a printable char.
/// Covers standard US QWERTY layout. Extend as needed.
fn keycode_to_char(keycode: u8, shift: bool) -> Option<char> {
    match keycode {
        // a-z / A-Z (HID 0x04 = 'a' ... 0x1d = 'z')
        0x04..=0x1d => {
            let c = (b'a' + (keycode - 0x04)) as char;
            Some(if shift { c.to_ascii_uppercase() } else { c })
        }
        // number row
        0x1e => Some(if shift { '!' } else { '1' }),
        0x1f => Some(if shift { '@' } else { '2' }),
        0x20 => Some(if shift { '#' } else { '3' }),
        0x21 => Some(if shift { '$' } else { '4' }),
        0x22 => Some(if shift { '%' } else { '5' }),
        0x23 => Some(if shift { '^' } else { '6' }),
        0x24 => Some(if shift { '&' } else { '7' }),
        0x25 => Some(if shift { '*' } else { '8' }),
        0x26 => Some(if shift { '(' } else { '9' }),
        0x27 => Some(if shift { ')' } else { '0' }),
        // punctuation
        0x2c => Some(' '),
        0x2d => Some(if shift { '_' } else { '-' }),
        0x2e => Some(if shift { '+' } else { '=' }),
        0x2f => Some(if shift { '{' } else { '[' }),
        0x30 => Some(if shift { '}' } else { ']' }),
        0x33 => Some(if shift { ':' } else { ';' }),
        0x34 => Some(if shift { '"' } else { '\'' }),
        0x36 => Some(if shift { '<' } else { ',' }),
        0x37 => Some(if shift { '>' } else { '.' }),
        0x38 => Some(if shift { '?' } else { '/' }),
        _ => None,
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {

    #[cfg(feature = "framebuffer")] {
        use slint_backend_linuxfb::LinuxFbPlatformBuilder;

        let platform = LinuxFbPlatformBuilder::new()
            .with_framebuffer("/dev/fb0")
            .with_input_autodiscovery(true)
            .build()
            .unwrap();

        slint::platform::set_platform(Box::new(platform)).unwrap();
    }

    let ui = AppWindow::new()?;
    let ui_handle = ui.as_weak();

    thread::spawn(move || {
        let context = Context::new().expect("failed to create USB context");

        // Retry loop so the app still starts if keyboard isn't plugged in yet
        let device = loop {
            match context.open_device_with_vid_pid(VENDOR_ID, PRODUCT_ID) {
                Some(d) => break d,
                None => {
                    eprintln!("keyboard not found, retrying...");
                    thread::sleep(Duration::from_millis(500));
                }
            }
        };

        device.detach_kernel_driver(0).ok();
        device.claim_interface(0).expect("failed to claim USB interface");
        eprintln!("keyboard connected");

        let mut buf = [0u8; 8];
        let mut last_keycode = 0u8;
        let mut typed = String::new();

        loop {
            match device.read_interrupt(ENDPOINT, &mut buf, Duration::from_millis(100)) {
                Ok(_) => {
                    // buf[0] = modifier byte: bit 1 = left shift, bit 5 = right shift
                    let shift = (buf[0] & 0x02) != 0 || (buf[0] & 0x20) != 0;
                    // buf[2] = first keycode (0 = no key pressed)
                    let keycode = buf[2];

                    // Only fire on a new keydown, not while key is held
                    if keycode != 0 && keycode != last_keycode {
                        match keycode {
                            0x2a => { typed.pop(); }   // Backspace
                            0x28 => { typed.push('\n'); } // Enter — newline in display
                            _ => {
                                if let Some(c) = keycode_to_char(keycode, shift) {
                                    typed.push(c);
                                }
                            }
                        }

                        let text = typed.clone();
                        let handle = ui_handle.clone();
                        slint::invoke_from_event_loop(move || {
                            if let Some(ui) = handle.upgrade() {
                                ui.set_typed_text(SharedString::from(text));
                            }
                        })
                        .ok();
                    }

                    last_keycode = keycode;
                }
                Err(_) => {
                    // Timeout or disconnect — reset last_keycode so next key fires cleanly
                    last_keycode = 0;
                }
            }
        }
    });

    ui.run()?;
    Ok(())
}