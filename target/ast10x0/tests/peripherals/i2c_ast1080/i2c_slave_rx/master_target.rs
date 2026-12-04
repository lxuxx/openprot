// Licensed under the Apache-2.0 license
// SPDX-License-Identifier: Apache-2.0

//! I2C4 master write/read test for a slave at 7-bit address 0x40.
//!
//! Writes AA BB CC DD starting at the one-byte offset 0x00, then reads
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

/// Dump the I2C global and I2C4 registers around the master transfer.
fn dump_i2c_registers(phase: &str) {
    // SAFETY: this single-threaded test owns the I2C global block and I2C4.
    let global = unsafe { &*ast1080_pac::I2cglobal::ptr() };
    bare_metal::info!("--- I2CG registers {} master.write ---", phase);
    bare_metal::info!(
        "I2CG base=0x{:08x}",
        ast1080_pac::I2cglobal::ptr() as usize as u32
    );
    bare_metal::info!("I2CG +0x00 = 0x{:08x}", global.i2cglobal000().read().bits());
    bare_metal::info!("I2CG +0x04 = 0x{:08x}", global.i2cglobal004().read().bits());
    bare_metal::info!("I2CG +0x0c = 0x{:08x}", global.i2cglobal00c().read().bits());
    bare_metal::info!("I2CG +0x10 = 0x{:08x}", global.i2cglobal010().read().bits());
    bare_metal::info!("I2CG +0x14 = 0x{:08x}", global.i2cglobal014().read().bits());
    bare_metal::info!("I2CG +0x18 = 0x{:08x}", global.i2cglobal018().read().bits());
    bare_metal::info!("I2CG +0x1c = 0x{:08x}", global.i2cglobal01c().read().bits());
    bare_metal::info!("I2CG +0x20 = 0x{:08x}", global.i2cglobal020().read().bits());

    let regs = unsafe { &*ast1080_pac::I2c4::ptr() };
    bare_metal::info!("--- I2C4 registers {} master.write ---", phase);
    bare_metal::info!(
        "I2C4 base=0x{:08x} buffer_base=0x{:08x}",
        ast1080_pac::I2c4::ptr() as usize as u32,
        ast1080_pac::I2cbuff4::ptr() as usize as u32
    );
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
    // SIRQ_LOG reads consume entries; do not disturb pending slave events.
    bare_metal::info!("I2C4 +0x8c skipped (SIRQ_LOG read consumes an entry)");
    bare_metal::info!("I2C4 +0x90 = 0x{:08x}", regs.i2c90().read().bits());
    bare_metal::info!("I2C4 +0x94 = 0x{:08x}", regs.i2c94().read().bits());
    bare_metal::info!("I2C4 +0x98 = 0x{:08x}", regs.i2c98().read().bits());
    bare_metal::info!("I2C4 +0x9c = 0x{:08x}", regs.i2c9c().read().bits());
    bare_metal::info!("--- end I2C4 register dump ---");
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
    // The bare-metal linker places the stack in SRAM at the zero-based
    // mapping. DMA requires the loader to leave this SRAM uncached.
    let mut master_dma = DmaBuffer([0; 64]);
    let mut slave_dma = DmaBuffer([0; 64]);
    let mut master = Ast1080I2c::new_with_dma(
        prepare_master()?,
        &i2c4_config(I2cXferMode::DmaMode),
        &mut master_dma.0,
        &mut slave_dma.0,
        |_| core::hint::spin_loop(),
    )
    .map_err(|_| "I2C4 DMA master init failed")?;
    run_master_transfers(&mut master)
}

fn run_master_transfers<Y: FnMut(u32)>(master: &mut Ast1080I2c<'_, Y>) -> Result<(), &'static str> {
    let write_data = [OFFSET, 0xAA, 0xBB, 0xCC, 0xDD];
    dump_i2c_registers("before");
    let write_result = master.write(SLAVE_ADDR, &write_data);
    dump_i2c_registers("after");
    write_result.map_err(|e| {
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
