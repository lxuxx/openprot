// Licensed under the Apache-2.0 license
// SPDX-License-Identifier: Apache-2.0

//! AST1080 I2C bare-metal driver core
//!
//! This module provides a portable, hardware-abstraction layer for the AST1080 I2C controller.
//! It is designed to be usable in both bare-metal and RTOS environments without requiring
//! OS-specific dependencies.
//!
//! # Features
//!
//! - Multi-master support
//! - Master and slave (target) mode
//! - Buffer mode with a 64-byte internal buffer and 16-byte transfer windows
//! - DMA mode using caller-provided non-cacheable SRAM buffers
//! - Clock stretching and bus recovery
//! - `SMBus` alert support
//! - Configurable speeds: Standard (100kHz), Fast (400kHz), Fast-plus (1MHz)
//!
//! # Architecture
//!
//! The driver is split into focused modules:
//!
//! - `controller`: Core hardware abstraction and initialization
//! - `master`: Master mode operations (read/write)
//! - `slave`: Slave (target) mode operations
//! - `transfer`: Low-level transfer state machine
//! - `timing`: Clock timing configuration
//! - `recovery`: Bus recovery mechanisms
//! - `types`: Core type definitions
//! - `error`: Error types
//! - `constants`: Hardware register constants
//!
//! # Usage Example
//!
//! ```rust,no_run
//! use ast10x0_peripherals::i2c_ast1080::*;
//! use ast1080_pac;
//!
//! // The board must first enable clocks, release reset, and configure pins.
//! unsafe { init_i2c_global() };
//! let config = I2cConfig {
//!     // Use the board's actual APB frequency. This example assumes 100 MHz.
//!     clock_config: ClockConfig::from_hardware(100_000_000),
//!     ..I2cConfig::default()
//! };
//! let mmio = unsafe {
//!     Ast1080I2cRegisters::new(ast1080_pac::I2c1::ptr(), ast1080_pac::I2cbuff1::ptr())
//! };
//! let mut i2c = Ast1080I2c::new(mmio, &config, |_ns| core::hint::spin_loop())?;
//!
//!
//! // Perform a master read.
//! let mut data = [0u8; 4];
//! i2c.read(0x50, &mut data)?;
//! ```

mod constants;
mod controller;
mod dma;
mod error;
mod global;
mod hal_impl;
mod hal_slave_impl;
mod master;
mod recovery;
mod registers;
mod slave;
mod timing;
mod transfer;
mod types;

// Re-export public API
pub use constants::*;
pub use controller::Ast1080I2c;
pub use error::I2cError;
pub use global::init_i2c_global;
pub use registers::Ast1080I2cRegisters;
pub use slave::{SlaveBuffer, SlaveConfig, SlaveEvent};
pub use types::*;

// Re-export HAL implementations for external use
#[allow(unused_imports)]
pub use hal_impl::*;
