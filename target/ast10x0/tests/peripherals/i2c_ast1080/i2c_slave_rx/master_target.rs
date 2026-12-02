// Licensed under the Apache-2.0 license
// SPDX-License-Identifier: Apache-2.0

//! I2C4 master write/read test for a slave at 7-bit address 0x40.
//!
//! Writes AA BB CC DD starting at the one-byte offset 0x00, then reads
//! four bytes back from offset 0x00 and prints them without comparison.
//! TEST_RESULT:PASS means both transfers completed successfully.
//! I2C4 pinmux must be configured externally until its pin group is added.

#![no_std]
#![no_main]

use ast10x0_i2c_ast1080::{
    Ast1080I2c, Ast1080I2cRegisters, ClockConfig, I2cConfig, I2cSpeed, I2cXferMode,
};
use bare_metal::write_all as console_backend_write_all;
mod setup;

const SLAVE_ADDR: u8 = 0x40;
const OFFSET: u8 = 0x00;

fn i2c4_config() -> I2cConfig {
    I2cConfig {
        xfer_mode: I2cXferMode::BufferMode,
        speed: I2cSpeed::Standard,
        multi_master: false,
        smbus_timeout: false,
        smbus_alert: false,
        clock_config: ClockConfig::ast1080_default(),
    }
}

fn run_master() -> Result<(), &'static str> {
    // TODO: supply the I2C4 pin group once its pinmux is added.
    // An empty group keeps shared clock/reset setup without changing pinmux.
    setup::prepare_i2c(ast10x0_scu_ast1080_pinctrl::pinctrl::PINCTRL_I2C4)?;

    // SAFETY: I2C4 registers accessed only through `master` for this test.
    let mmio =
        unsafe { Ast1080I2cRegisters::new(ast1080_pac::I2c4::ptr(), ast1080_pac::I2cbuff4::ptr()) };
    let mut master = Ast1080I2c::new(mmio, &i2c4_config(), |_| core::hint::spin_loop())
        .map_err(|_| "I2C4 master init failed")?;

    let write_data = [OFFSET, 0xAA, 0xBB, 0xCC, 0xDD];
    master.write(SLAVE_ADDR, &write_data).map_err(|e| {
        bare_metal::error!("I2C4 write failed: {:?}", e);
        "I2C4 master write failed"
    })?;
    bare_metal::info!("I2C4 slave=0x40 offset=0x00 wrote: AA BB CC DD");

    // Set the register offset, then issue a repeated START to read four bytes.
    let mut read_data = [0u8; 4];
    master
        .write_read(SLAVE_ADDR, &[OFFSET], &mut read_data)
        .map_err(|e| {
            bare_metal::error!("I2C4 read failed: {:?}", e);
            "I2C4 master read failed"
        })?;
    bare_metal::info!(
        "I2C4 slave=0x40 offset=0x00 read: {:02x} {:02x} {:02x} {:02x}",
        read_data[0] as u32,
        read_data[1] as u32,
        read_data[2] as u32,
        read_data[3] as u32
    );

    Ok(())
}

#[unsafe(no_mangle)]
pub extern "C" fn test_main() -> ! {
    let sentinel: &[u8] = match run_master() {
        Ok(()) => b"TEST_RESULT:PASS\n",
        Err(error) => {
            bare_metal::error!("I2C4 master write/read test failed: {}", error);
            b"TEST_RESULT:FAIL\n"
        }
    };
    console_backend_write_all(sentinel);
    loop {
        core::hint::spin_loop();
    }
}
