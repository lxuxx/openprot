// Licensed under the Apache-2.0 license
// SPDX-License-Identifier: Apache-2.0

//! I2C4 master write/read test for a slave at 7-bit address 0x40.
//!
//! Writes four random bytes starting at the one-byte offset 0x00, then reads
//! four bytes back from offset 0x00 and prints them without comparison.
//! TEST_RESULT:PASS means both transfers completed successfully.

#![no_std]
#![no_main]

use ast10x0_i2c_ast1080::{
    Ast1080I2c, Ast1080I2cRegisters, ClockConfig, I2cConfig, I2cSpeed, I2cXferMode,
};
use bare_metal::write_all as console_backend_write_all;
mod setup;

const SLAVE_ADDR: u8 = 0x40;
const OFFSET: u8 = 0x00;
// Set to false to run the same transfer sequence in buffer mode.
const USE_DMA: bool = true;

#[repr(align(4))]
struct DmaBuffer([u8; 64]);

#[unsafe(link_section = ".ram_nc")]
static mut MASTER_DMA: DmaBuffer = DmaBuffer([0; 64]);
#[unsafe(link_section = ".ram_nc")]
static mut SLAVE_DMA: DmaBuffer = DmaBuffer([0; 64]);

fn i2c4_config(xfer_mode: I2cXferMode) -> I2cConfig {
    I2cConfig {
        xfer_mode,
        speed: I2cSpeed::Standard,
        multi_master: false,
        smbus_timeout: false,
        smbus_alert: false,
        clock_config: ClockConfig::ast1080_default(),
    }
}

fn prepare_master() -> Result<Ast1080I2cRegisters, &'static str> {
    setup::prepare_i2c(ast10x0_scu_ast1080_pinctrl::pinctrl::PINCTRL_I2C4)?;

    // SAFETY: this standalone test exclusively owns I2C4 and its buffer.
    Ok(unsafe { Ast1080I2cRegisters::new(ast1080_pac::I2c4::ptr(), ast1080_pac::I2cbuff4::ptr()) })
}

fn run_master_buff() -> Result<(), &'static str> {
    let mut master = Ast1080I2c::new(
        prepare_master()?,
        &i2c4_config(I2cXferMode::BufferMode),
        |_| core::hint::spin_loop(),
    )
    .map_err(|_| "I2C4 buffer master init failed")?;
    run_master_transfers(&mut master)
}

fn run_master_dma() -> Result<(), &'static str> {
    let mmio = prepare_master()?;
    let master_dma = &raw mut MASTER_DMA;
    let slave_dma = &raw mut SLAVE_DMA;
    // SAFETY: this runner executes once and owns both disjoint statics.
    // The linker marks .ram_nc NOLOAD, so initialize before borrowing.
    let (master_dma, slave_dma) = unsafe {
        master_dma.write(DmaBuffer([0; 64]));
        slave_dma.write(DmaBuffer([0; 64]));
        (&mut (*master_dma).0, &mut (*slave_dma).0)
    };
    let mut master = Ast1080I2c::new_with_dma(
        mmio,
        &i2c4_config(I2cXferMode::DmaMode),
        master_dma,
        slave_dma,
        |_| core::hint::spin_loop(),
    )
    .map_err(|_| "I2C4 DMA master init failed")?;
    run_master_transfers(&mut master)
}

fn random_payload() -> Result<[u8; 4], &'static str> {
    // SAFETY: the standalone test owns the SCU and its RNG.
    let scu = unsafe { ast10x0_scu_ast1080_pinctrl::ScuRegisters::new_global_unlocked() };
    let regs = scu.regs();
    regs.scu0f0().modify(|_, w| w.scurngdis().clear_bit());

    for _ in 0..100_000 {
        if regs.scu0f0().read().scurngvld().bit() {
            return Ok(regs.scu0f4().read().bits().to_le_bytes());
        }
        core::hint::spin_loop();
    }
    Err("SCU random number generator did not become ready")
}

fn run_master_transfers<Y: FnMut(u32)>(master: &mut Ast1080I2c<'_, Y>) -> Result<(), &'static str> {
    let [b0, b1, b2, b3] = random_payload()?;
    let write_data = [OFFSET, b0, b1, b2, b3];
    let write_result = master.write(SLAVE_ADDR, &write_data);
    write_result.map_err(|e| {
        bare_metal::error!("I2C4 write failed: {:?}", e);
        "I2C4 master write failed"
    })?;
    bare_metal::info!(
        "I2C4 slave=0x40 offset=0x00 wrote: {:02x} {:02x} {:02x} {:02x}",
        u32::from(b0),
        u32::from(b1),
        u32::from(b2),
        u32::from(b3)
    );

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
    let result = if USE_DMA {
        bare_metal::info!("I2C4 master mode: DMA");
        run_master_dma()
    } else {
        bare_metal::info!("I2C4 master mode: buffer");
        run_master_buff()
    };
    let sentinel: &[u8] = match result {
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
