// Licensed under the Apache-2.0 license
// SPDX-License-Identifier: Apache-2.0

use ast10x0_i2c_ast1080::init_i2c_global;
use ast10x0_scu_ast1080_pinctrl::{ScuRegisters, pinctrl};

/// Prepare the shared I2C block once; no other I2C bus may be active.
/// The loader must configure a 50 MHz I2C APB clock.
pub fn prepare_i2c(pins: &[pinctrl::PinctrlPin]) -> Result<(), &'static str> {
    // SAFETY: this standalone test owns SCU and the entire I2C block.
    let scu = unsafe { ScuRegisters::new_global_unlocked() };
    scu.apply_pinctrl_group(pins);
    const I2C_MASK: u32 = 1 << 15;
    let regs = scu.regs();
    // AST1080 clock-stop set/clear and reset set/clear registers.
    regs.scu240().write(|w| unsafe { w.bits(I2C_MASK) });
    spin_delay();
    regs.scu220().write(|w| unsafe { w.bits(I2C_MASK) });
    spin_delay();
    regs.scu224().write(|w| unsafe { w.bits(I2C_MASK) });
    spin_delay();
    regs.scu244().write(|w| unsafe { w.bits(I2C_MASK) });
    spin_delay();

    if regs.scu220().read().scureseti2c().bit() || regs.scu240().read().scuclkstopi2c().bit() {
        return Err("I2C reset or clock enable failed");
    }

    // SAFETY: clocks and reset are configured; this is the only invocation.
    unsafe { init_i2c_global() };
    // SAFETY: the test exclusively owns the global registers.
    let global = unsafe { &*ast1080_pac::I2cglobal::ptr() };
    let control = global.i2cglobal00c().read();
    if !control.clkdivsel().bit()
        || !control.newregmode().bit()
        || !control.srxmode().bit()
        || global.i2cglobal010().read().bits() != 0xC622_0904
    {
        bare_metal::error!(
            "I2C global init mismatch: control=0x{:08x} divider=0x{:08x}",
            control.bits(),
            global.i2cglobal010().read().bits()
        );
        return Err("I2C global register verification failed");
    }
    Ok(())
}

/// Bounded settling delay; iterations are not calibrated microseconds.
fn spin_delay() {
    for _ in 0..100_000 {
        core::hint::spin_loop();
    }
}
