//! `defmt` logger and USB transport layer.
#![allow(static_mut_refs)]

use embassy_usb::{class::cdc_acm::Sender, driver::Driver};

mod buffer;
pub mod controller;

/// The restore state of the critical section.
#[link_section = ".bss.defmt-usb.RESTORE"]
static mut RESTORE: critical_section::RestoreState = critical_section::RestoreState::invalid();

/// Indicates if the logger is already taken to avoid reentries.
#[link_section = ".bss.defmt-usb.TAKEN"]
static mut TAKEN: bool = false;

/// The `defmt` encoder.
#[link_section = ".data.defmt-usb"]
static mut ENCODER: defmt::Encoder = defmt::Encoder::new();

/// The logger implementation.
#[defmt::global_logger]
pub struct USBLogger;

unsafe impl defmt::Logger for USBLogger {
    fn acquire() {
        unsafe {
            // Get in a critical section.
            let restore = critical_section::acquire();

            // Check for reentries.
            if TAKEN {
                defmt::error!("defmt logger taken reentrantly");
                panic!();
            }

            // Set the taken flag.
            TAKEN = true;

            // Save the restore state.
            RESTORE = restore;

            // Start the frame.
            ENCODER.start_frame(inner);
        }
    }

    unsafe fn release() {
        // End the current frame.
        ENCODER.end_frame(inner);

        // Restore the token.
        TAKEN = false;

        // Get the restore state of the critical section.
        let restore = RESTORE;

        // Restore the critical section.
        critical_section::release(restore);
    }

    unsafe fn flush() {
        controller::CONTROLLER.swap()
    }

    unsafe fn write(bytes: &[u8]) {
        ENCODER.write(bytes, inner)
    }
}

fn inner(bytes: &[u8]) {
    // Get a reference to the buffers.
    let controller = unsafe { &mut controller::CONTROLLER };

    // Write to the next buffer.
    controller.write(bytes);
}

/// Runs the logger task.
pub async fn logger<'d, D: Driver<'d>>(mut sender: Sender<'d, D>, size: usize) {
    use embassy_time::{Duration, Timer};
    use embassy_usb::driver::EndpointError;

    // Get a reference to the controller.
    #[allow(static_mut_refs)]
    let controller = unsafe { &mut controller::CONTROLLER };

    // Get a reference to the buffers.
    #[allow(static_mut_refs)]
    let buffers = unsafe { &mut controller::BUFFERS };

    'main: loop {
        // Wait for the device to be connected.
        sender.wait_connection().await;

        // Set the controller as enabled.
        controller.enable();

        // Begin sending the data.
        #[allow(unused_labels)]
        'data: loop {
            // Wait for new data.
            let buffer = 'select: loop {
                // Check which buffer is flushing.
                if buffers[0].flushing() {
                    break 'select &mut buffers[0];
                }
                if buffers[1].flushing() {
                    break 'select &mut buffers[1];
                }

                // Wait the timeout.
                // TODO : Make this configurable.
                Timer::after(Duration::from_millis(100)).await;
            };

            // Get an iterator over the data of the buffer.
            let chunks = buffer.data[..buffer.cursor].chunks(size);

            for chunk in chunks {
                // Send the data.
                let res = sender.write_packet(chunk).await;
                if let Err(EndpointError::Disabled) = res {
                    // The endpoint was disconnected.

                    // Reset the buffer as its contents' integrity is gone.
                    // TODO: Actually reset the buffer???

                    // Disable the controller.
                    controller.disable();

                    continue 'main;
                }
            }

            // Reset the buffer as it has been transmitted.
            buffer.reset();
        }
    }
}
