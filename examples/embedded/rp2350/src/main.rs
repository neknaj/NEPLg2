#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embassy_futures::join::join;
use embassy_rp::bind_interrupts;
use embassy_rp::peripherals::USB;
use embassy_rp::usb::{Driver, InterruptHandler};
use embassy_usb::class::cdc_acm::{CdcAcmClass, State};
use embassy_usb::{Builder, Config};
use panic_halt as _;

bind_interrupts!(struct Irqs {
    USBCTRL_IRQ => InterruptHandler<USB>;
});

unsafe extern "C" {
    fn transform(value: i32) -> i32;
}

#[embassy_executor::main(
    executor = "embassy_rp::executor::Executor",
    entry = "cortex_m_rt::entry"
)]
async fn main(_spawner: Spawner) {
    let p = embassy_rp::init(Default::default());
    let driver = Driver::new(p.USB, Irqs);
    // ローカルで動作を検証するための実験用 VID と PID である。
    let mut config = Config::new(0xc0de, 0xcafe);
    config.product = Some("NEPLg2.1 RP2350");
    let mut descriptors = [0; 256];
    let mut bos = [0; 64];
    let mut control = [0; 64];
    let mut state = State::new();
    let mut builder = Builder::new(
        driver,
        config,
        &mut descriptors,
        &mut bos,
        &mut [],
        &mut control,
    );
    let mut serial = CdcAcmClass::new(&mut builder, &mut state, 64);
    let mut device = builder.build();

    let serve = async {
        let mut input = [0u8; 64];
        // 送信単位を 64 バイト未満に保ち、各転送を短いパケットで終了する。
        let mut output = [0u8; 60];
        'connection: loop {
            serial.wait_connection().await;
            while let Ok(size) = serial.read_packet(&mut input).await {
                for chunk in input[..size].chunks(output.len() / 4) {
                    for (&byte, slot) in chunk.iter().zip(output.chunks_exact_mut(4)) {
                        // transform は i32 を一つ受け取り、外部状態に依存せず i32 を返す。
                        let result = unsafe { transform(i32::from(byte)) };
                        slot.copy_from_slice(&result.to_le_bytes());
                    }
                    if serial
                        .write_packet(&output[..chunk.len() * 4])
                        .await
                        .is_err()
                    {
                        continue 'connection;
                    }
                }
            }
        }
    };
    join(device.run(), serve).await;
}
