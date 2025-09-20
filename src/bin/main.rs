#![no_std]
#![no_main]
#![deny(
    clippy::mem_forget,
    reason = "mem::forget is generally not safe to do with esp_hal types, especially those \
    holding buffers for the duration of a data transfer."
)]

#[allow(unused)]
use radio_espqt::defmtusb as _;

const MAX_USB_PACKET_SIZE: u16 = 64;

use defmt::info;
use embassy_executor::{task, Spawner};
use embassy_time::{Duration, Timer};
use embassy_usb::class::cdc_acm::{CdcAcmClass, State};
use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::otg_fs::{asynch::Driver as UsbDriver, Usb};
use esp_hal::time::Instant;
use esp_hal::timer::systimer::SystemTimer;

use static_cell::{ConstStaticCell, StaticCell};

extern crate alloc;

esp_bootloader_esp_idf::esp_app_desc!();

// USB-related statics
static EP_OUT_BUFFER: ConstStaticCell<[u8; 256]> = ConstStaticCell::new([0u8; 256]);
static BOS_DESCRIPTOR_BUFFER: ConstStaticCell<[u8; 256]> = ConstStaticCell::new([0u8; 256]);
static CONFIG_DESCRIPTOR_BUFFER: ConstStaticCell<[u8; 256]> = ConstStaticCell::new([0u8; 256]);
static CONTROL_BUFFER: ConstStaticCell<[u8; 256]> = ConstStaticCell::new([0u8; 256]);
static USB_STATE: StaticCell<State> = StaticCell::new();

defmt::timestamp!(
    "{=u64:us}",
    Instant::now().duration_since_epoch().as_micros()
);

#[esp_hal_embassy::main]
async fn main(spawner: Spawner) {
    let config = esp_hal::Config::default().with_cpu_clock(CpuClock::max());
    let peripherals = esp_hal::init(config);

    esp_alloc::heap_allocator!(size: 64 * 1024);

    let timer0 = SystemTimer::new(peripherals.SYSTIMER);
    esp_hal_embassy::init(timer0.alarm0);

    info!("Embassy initialized!");

    let usb = Usb::new(peripherals.USB0, peripherals.GPIO20, peripherals.GPIO19);
    spawner.spawn(usb_run(usb)).unwrap();
    spawner.spawn(print_micros()).unwrap();
}

#[task]
async fn print_micros() {
    loop {
        info!("1s ping");
        Timer::after(Duration::from_secs(1)).await;
    }
}

/// Setup USB CDC for defmt
#[task]
pub async fn usb_run(peri: Usb<'static>) {
    let usb_driver = UsbDriver::new(peri, EP_OUT_BUFFER.take(), Default::default());

    // TODO: Change these USB VID/PID values taken from the examples.
    let mut usb_config = embassy_usb::Config::new(0x303A, 0x0002);
    usb_config.manufacturer = Some("robjwells");
    usb_config.product = Some("433 monitor");
    usb_config.serial_number = Some("0");

    // Required for windows compatibility.
    // https://developer.nordicsemi.com/nRF_Connect_SDK/doc/1.9.1/kconfig/CONFIG_CDC_ACM_IAD.html#help
    usb_config.device_class = 0xEF;
    usb_config.device_sub_class = 0x02;
    usb_config.device_protocol = 0x01;
    usb_config.composite_with_iads = true;

    let usb_state = USB_STATE.init_with(embassy_usb::class::cdc_acm::State::new);

    let mut builder = embassy_usb::Builder::new(
        usb_driver,
        usb_config,
        CONFIG_DESCRIPTOR_BUFFER.take(),
        BOS_DESCRIPTOR_BUFFER.take(),
        &mut [], // no msos descriptors
        CONTROL_BUFFER.take(),
    );

    let class = CdcAcmClass::new(&mut builder, usb_state, MAX_USB_PACKET_SIZE);
    let mut usb = builder.build();

    // Get the sender.
    let (sender, _) = class.split();

    // Run both futures concurrently.
    embassy_futures::join::join(
        usb.run(),
        radio_espqt::defmtusb::logger(sender, MAX_USB_PACKET_SIZE as usize),
    )
    .await;
}
