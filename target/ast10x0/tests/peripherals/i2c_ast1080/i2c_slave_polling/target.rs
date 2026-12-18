// Licensed under the Apache-2.0 license
// SPDX-License-Identifier: Apache-2.0

#![no_std]
#![no_main]

use ast10x0_i2c_ast1080::{
    Ast1080I2c, Ast1080I2cRegisters, ClockConfig, I2cConfig, I2cError, I2cSpeed, I2cXferMode,
};
use bare_metal::write_all as console_backend_write_all;
mod setup;
use openprot_hal_blocking::i2c_hardware::slave::I2cSlaveCore;

/// Slave address the test binary listens on.
const SLAVE_ADDR: u8 = 0x42;
// Select BufferMode or DmaMode for the same slave RX test.
const I2C4_MODE: I2cXferMode = I2cXferMode::DmaMode;
const RX_BUFFER_SIZE: usize = 32;

#[repr(align(4))]
struct DmaBuffer([u8; RX_BUFFER_SIZE]);

#[unsafe(link_section = ".ram_nc")]
static mut MASTER_DMA: DmaBuffer = DmaBuffer([0; RX_BUFFER_SIZE]);
#[unsafe(link_section = ".ram_nc")]
static mut SLAVE_DMA: DmaBuffer = DmaBuffer([0; RX_BUFFER_SIZE]);

/// Bus 4 config: standard speed, no SMBus timeout.
const SLAVE_CFG: I2cConfig = I2cConfig {
    speed: I2cSpeed::Standard,
    xfer_mode: I2C4_MODE,
    multi_master: false,
    smbus_timeout: false,
    smbus_alert: false,
    clock_config: ClockConfig::ast1080_default(),
};

fn i2c_error_str(error: I2cError) -> &'static str {
    match error {
        I2cError::Overrun => "Overrun",
        I2cError::NoAcknowledge => "NoAcknowledge",
        I2cError::Timeout => "Timeout",
        I2cError::BusRecoveryFailed => "BusRecoveryFailed",
        I2cError::Bus => "Bus",
        I2cError::Busy => "Busy",
        I2cError::Invalid => "Invalid",
        I2cError::Abnormal => "Abnormal",
        I2cError::ArbitrationLoss => "ArbitrationLoss",
        I2cError::SlaveError => "SlaveError",
        I2cError::InvalidAddress => "InvalidAddress",
    }
}

fn dump_i2c_registers() {
    // SAFETY: clocks are enabled and this single-threaded test owns I2C4.
    let global = unsafe { &*ast1080_pac::I2cglobal::ptr() };
    let regs = unsafe { &*ast1080_pac::I2c4::ptr() };
    bare_metal::info!("--- I2CG register dump ---");
    bare_metal::info!("I2CG +0x00 = 0x{:08x}", global.i2cglobal000().read().bits());
    bare_metal::info!("I2CG +0x04 = 0x{:08x}", global.i2cglobal004().read().bits());
    bare_metal::info!("I2CG +0x0c = 0x{:08x}", global.i2cglobal00c().read().bits());
    bare_metal::info!("I2CG +0x10 = 0x{:08x}", global.i2cglobal010().read().bits());
    bare_metal::info!("I2CG +0x14 = 0x{:08x}", global.i2cglobal014().read().bits());
    bare_metal::info!("I2CG +0x18 = 0x{:08x}", global.i2cglobal018().read().bits());
    bare_metal::info!("I2CG +0x1c = 0x{:08x}", global.i2cglobal01c().read().bits());
    bare_metal::info!("I2CG +0x20 = 0x{:08x}", global.i2cglobal020().read().bits());
    bare_metal::info!("--- I2C4 register dump ---");
    bare_metal::info!("I2C4 +0x00 = 0x{:08x}", regs.i2c00().read().bits());
    bare_metal::info!("I2C4 +0x04 = 0x{:08x}", regs.i2c04().read().bits());
    bare_metal::info!("I2C4 +0x08 = 0x{:08x}", regs.i2c08().read().bits());
    bare_metal::info!("I2C4 +0x0c = 0x{:08x}", regs.i2c0c().read().bits());
    bare_metal::info!("I2C4 +0x10 = 0x{:08x}", regs.i2c10().read().bits());
    bare_metal::info!("I2C4 +0x14 = 0x{:08x}", regs.i2c14().read().bits());
    bare_metal::info!("I2C4 +0x18 = 0x{:08x}", regs.i2c18().read().bits());
    bare_metal::info!("I2C4 +0x1c = 0x{:08x}", regs.i2c1c().read().bits());
    bare_metal::info!("I2C4 +0x20 = 0x{:08x}", regs.i2c20().read().bits());
    bare_metal::info!("I2C4 +0x24 = 0x{:08x}", regs.i2c24().read().bits());
    bare_metal::info!("I2C4 +0x28 = 0x{:08x}", regs.i2c28().read().bits());
    bare_metal::info!("I2C4 +0x2c = 0x{:08x}", regs.i2c2c().read().bits());
    bare_metal::info!("I2C4 +0x30 = 0x{:08x}", regs.i2c30().read().bits());
    bare_metal::info!("I2C4 +0x34 = 0x{:08x}", regs.i2c34().read().bits());
    bare_metal::info!("I2C4 +0x38 = 0x{:08x}", regs.i2c38().read().bits());
    bare_metal::info!("I2C4 +0x3c = 0x{:08x}", regs.i2c3c().read().bits());
    bare_metal::info!("I2C4 +0x40 = 0x{:08x}", regs.i2c40().read().bits());
    bare_metal::info!("I2C4 +0x44 = 0x{:08x}", regs.i2c44().read().bits());
    bare_metal::info!("I2C4 +0x48 = 0x{:08x}", regs.i2c48().read().bits());
    bare_metal::info!("I2C4 +0x4c = 0x{:08x}", regs.i2c4c().read().bits());
    bare_metal::info!("I2C4 +0x50 = 0x{:08x}", regs.i2c50().read().bits());
    bare_metal::info!("I2C4 +0x54 = 0x{:08x}", regs.i2c54().read().bits());
    bare_metal::info!("I2C4 +0x60 = 0x{:08x}", regs.i2c60().read().bits());
    bare_metal::info!("I2C4 +0x64 = 0x{:08x}", regs.i2c64().read().bits());
    bare_metal::info!("I2C4 +0x68 = 0x{:08x}", regs.i2c68().read().bits());
    bare_metal::info!("I2C4 +0x6c = 0x{:08x}", regs.i2c6c().read().bits());
    bare_metal::info!("I2C4 +0x70 = 0x{:08x}", regs.i2c70().read().bits());
    bare_metal::info!("I2C4 +0x74 = 0x{:08x}", regs.i2c74().read().bits());
    bare_metal::info!("I2C4 +0x78 = 0x{:08x}", regs.i2c78().read().bits());
    bare_metal::info!("I2C4 +0x7c = 0x{:08x}", regs.i2c7c().read().bits());
    bare_metal::info!("I2C4 +0x80 = 0x{:08x}", regs.i2c80().read().bits());
    bare_metal::info!("I2C4 +0x84 = 0x{:08x}", regs.i2c84().read().bits());
    bare_metal::info!("I2C4 +0x88 = 0x{:08x}", regs.i2c88().read().bits());
    // Reading SIRQ_LOG pops an entry and would affect the receive test.
    bare_metal::info!("I2C4 +0x8c: skipped (SIRQ_LOG read consumes an entry)");
    bare_metal::info!("I2C4 +0x90 = 0x{:08x}", regs.i2c90().read().bits());
    bare_metal::info!("I2C4 +0x94 = 0x{:08x}", regs.i2c94().read().bits());
    bare_metal::info!("I2C4 +0x98 = 0x{:08x}", regs.i2c98().read().bits());
    bare_metal::info!("I2C4 +0x9c = 0x{:08x}", regs.i2c9c().read().bits());
}

fn run_slave_polling_test() -> Result<(), &'static str> {
    bare_metal::info!("=== AST1080 I2C slave polling test (Bus 4, addr 0x42) ===");

    setup::prepare_i2c(ast10x0_scu_ast1080_pinctrl::pinctrl::PINCTRL_I2C4)?;

    // SAFETY: this standalone test owns the SCU registers.
    let scu = unsafe { &*ast1080_pac::Scu::ptr() };
    // DMA cache setup before initializing DMA buffers.
    scu.scu910().write(|w| unsafe { w.bits(0) });
    scu.scu918().write(|w| unsafe { w.bits(0) });
    bare_metal::info!(
        "SCU910=0x{:08x} SCU918=0x{:08x}",
        scu.scu910().read().bits(),
        scu.scu918().read().bits()
    );

    // SAFETY: this test is the sole owner of I2C4 and its matching buffer.
    let mmio =
        unsafe { Ast1080I2cRegisters::new(ast1080_pac::I2c4::ptr(), ast1080_pac::I2cbuff4::ptr()) };
    let yield_ns = |_| core::hint::spin_loop();
    let mut driver = if I2C4_MODE == I2cXferMode::DmaMode {
        bare_metal::info!("I2C4 slave mode: DMA");
        let master_dma = &raw mut MASTER_DMA;
        let slave_dma = &raw mut SLAVE_DMA;
        // SAFETY: the test runs once and exclusively owns the disjoint buffers.
        // Initialize the NOLOAD section before borrowing the buffers.
        let (master_dma, slave_dma) = unsafe {
            master_dma.write(DmaBuffer([0; RX_BUFFER_SIZE]));
            slave_dma.write(DmaBuffer([0; RX_BUFFER_SIZE]));
            (&mut (*master_dma).0, &mut (*slave_dma).0)
        };
        Ast1080I2c::new_with_dma(mmio, &SLAVE_CFG, master_dma, slave_dma, yield_ns)
    } else {
        bare_metal::info!("I2C4 slave mode: buffer");
        Ast1080I2c::new(mmio, &SLAVE_CFG, yield_ns)
    }
    .map_err(|e| {
        bare_metal::error!("I2C4 init failed: {:?}", e);
        "I2C4 init failed"
    })?;

    driver.configure_slave_address(SLAVE_ADDR).map_err(|e| {
        bare_metal::error!(
            "configure_slave_address failed: {}",
            i2c_error_str(e) as &str
        );
        "configure_slave_address failed"
    })?;
    driver.enable_slave_mode().map_err(|e| {
        bare_metal::error!("enable_slave_mode failed: {}", i2c_error_str(e) as &str);
        "enable_slave_mode failed"
    })?;

    bare_metal::info!(
        "SLAVE READY addr=0x{:02x} — start external master now",
        SLAVE_ADDR as u32
    );

    dump_i2c_registers();
    slave_event_loop(&mut driver)?;

    driver.disable_slave_mode().map_err(|e| {
        bare_metal::error!("disable_slave_mode failed: {}", i2c_error_str(e) as &str);
        "disable_slave_mode failed"
    })?;

    if driver.is_slave_mode_enabled() {
        return Err("slave mode still enabled after disable");
    }
    bare_metal::info!("=== AST1080 I2C slave polling test PASSED ===");
    Ok(())
}

/// Poll and service the slave events for ten transactions.
fn slave_event_loop<Y: FnMut(u32)>(driver: &mut Ast1080I2c<'_, Y>) -> Result<(), &'static str> {
    use ast10x0_i2c_ast1080::SlaveEvent;

    let mut tx_data = 0xaa;
    let mut transaction_count = 0u32;
    let mut poll_count = 0u32;

    loop {
        if let Some(event) = driver.handle_slave_interrupt() {
            match event {
                SlaveEvent::DataReceived { len } => {
                    bare_metal::info!("SlaveEvent::DataReceived {} byte(s)", len as u32);
                    let mut buf = [0u8; RX_BUFFER_SIZE];
                    let n = driver.slave_read(&mut buf).map_err(|e| {
                        bare_metal::error!("slave_read failed: {}", i2c_error_str(e));
                        "slave_read failed"
                    })?;
                    for (offset, &byte) in buf[..n].iter().enumerate() {
                        bare_metal::info!("RX +0x{:02x}: {:02x}", offset as u32, u32::from(byte));
                    }
                    transaction_count += 1;
                }
                SlaveEvent::ReadRequest => {
                    bare_metal::info!("SlaveEvent::ReadRequest");
                }
                SlaveEvent::DataSent { len } => {
                    bare_metal::info!("SlaveEvent::DataSent {} byte(s)", len as u32);
                    let byte = tx_data;
                    driver.slave_write(&[byte]).map_err(|e| {
                        bare_metal::error!("slave_write failed: {}", i2c_error_str(e));
                        "slave_write failed"
                    })?;
                    tx_data = tx_data.wrapping_add(1);
                    bare_metal::info!("Slave queued TX byte: {:02x}", u32::from(byte));
                    transaction_count += 1;
                }
                SlaveEvent::DataReceivedAndSent { rx_len, tx_len } => {
                    bare_metal::info!(
                        "SlaveEvent::DataReceivedAndSent rx_len={} tx_len={}",
                        rx_len as u32,
                        tx_len as u32
                    );
                    if rx_len > 0 {
                        let mut buf = [0u8; RX_BUFFER_SIZE];
                        let n = driver.slave_read(&mut buf).map_err(|e| {
                            bare_metal::error!("slave_read failed: {}", i2c_error_str(e));
                            "slave_read failed"
                        })?;
                        for (offset, &byte) in buf[..n].iter().enumerate() {
                            bare_metal::info!(
                                "RX +0x{:02x}: {:02x}",
                                offset as u32,
                                u32::from(byte)
                            );
                        }
                    }
                    let byte = tx_data;
                    driver.slave_write(&[byte]).map_err(|e| {
                        bare_metal::error!("slave_write failed: {}", i2c_error_str(e));
                        "slave_write failed"
                    })?;
                    tx_data = tx_data.wrapping_add(1);
                    bare_metal::info!("Slave queued TX byte: {:02x}", u32::from(byte));
                    transaction_count += 1;
                }
                SlaveEvent::Stop => {
                    bare_metal::info!("SlaveEvent::Stop");
                }
                SlaveEvent::WriteRequest => {
                    bare_metal::info!("SlaveEvent::WriteRequest");
                }
            }
        } else {
            core::hint::spin_loop();
        }

        poll_count += 1;
        if poll_count == 1_000_000 {
            bare_metal::info!("Slave waiting, transactions={}", transaction_count);
            poll_count = 0;
        }

        if transaction_count >= 100 {
            bare_metal::info!("Slave completed {} transactions", transaction_count);
            return Ok(());
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn test_main() -> ! {
    let sentinel: &[u8] = match run_slave_polling_test() {
        Ok(()) => b"TEST_RESULT:PASS\n",
        Err(error) => {
            bare_metal::error!("I2C slave polling test failed: {}", error);
            b"TEST_RESULT:FAIL\n"
        }
    };
    console_backend_write_all(sentinel);
    loop {
        core::hint::spin_loop();
    }
}
