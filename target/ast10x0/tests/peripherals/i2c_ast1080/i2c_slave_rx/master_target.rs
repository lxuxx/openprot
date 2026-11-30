// Licensed under the Apache-2.0 license
// SPDX-License-Identifier: Apache-2.0

//! I2C slave RX test — master side (device A)
//!
//! Writes EXPECTED_PAYLOAD to SLAVE_ADDR on I2C2 (Bus 2) once, then emits
//! TEST_RESULT:PASS. Device B must be running its slave image before this
//! image is loaded on device A.

#![no_std]
#![no_main]

use ast10x0_i2c_ast1080::{
    Ast1080I2c, Ast1080I2cRegisters, ClockConfig, I2cConfig, I2cSpeed, I2cXferMode,
};
use bare_metal::write_all as console_backend_write_all;
mod setup;

const SLAVE_ADDR: u8 = 0x42;
const EXPECTED_PAYLOAD: &[u8] = &[0xDE, 0xAD, 0xBE, 0xEF];

fn i2c2_config() -> I2cConfig {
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
    setup::prepare_i2c(ast10x0_scu_ast1080_pinctrl::pinctrl::PINCTRL_I2C2)?;

    // SAFETY: I2C2 registers accessed only through `master` for this test.
    let mmio =
        unsafe { Ast1080I2cRegisters::new(ast1080_pac::I2c2::ptr(), ast1080_pac::I2cbuff2::ptr()) };
    let mut master = Ast1080I2c::new(mmio, &i2c2_config(), |_| core::hint::spin_loop())
        .map_err(|_| "I2C2 master init failed")?;

    master.write(SLAVE_ADDR, EXPECTED_PAYLOAD).map_err(
        |_| "master write failed — slave not responding (check I2C2 wiring and slave firmware)",
    )?;

    Ok(())
}

#[unsafe(no_mangle)]
pub extern "C" fn test_main() -> ! {
    let sentinel: &[u8] = match run_master() {
        Ok(()) => b"TEST_RESULT:PASS\n",
        Err(error) => {
            bare_metal::error!("I2C slave RX test failed: {}", error);
            b"TEST_RESULT:FAIL\n"
        }
    };
    console_backend_write_all(sentinel);
    loop {
        core::hint::spin_loop();
    }
}
