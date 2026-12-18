// Licensed under the Apache-2.0 license
// SPDX-License-Identifier: Apache-2.0

//! embedded-hal trait implementations for AST1080 I2C driver
//!
//! This module provides [embedded-hal](https://docs.rs/embedded-hal) trait implementations
//! for the AST1080 I2C controller, enabling compatibility with the broader Rust embedded
//! ecosystem.
//!
//! # Implementation Status
//!
//! Currently implements:
//! - [`embedded_hal::i2c::I2c`] - Master mode I2C operations
//! - [`embedded_hal::i2c::Error`] - Standard error type mapping
//!
//! This allows the AST1080 I2C driver to be used with any crate that accepts embedded-hal
//! I2C traits, such as device drivers, protocols, and middleware.
//!
//! Master operations use byte, buffer, or DMA mode according to the controller configuration.
//!
//! # Slave Mode API
//!
//! Slave functionality is provided through hardware-specific methods:
//! - [`configure_slave()`](super::controller::Ast1080I2c::configure_slave) - Configure slave address and mode
//! - [`slave_read()`](super::controller::Ast1080I2c::slave_read) - Read data received from master
//! - [`slave_write()`](super::controller::Ast1080I2c::slave_write) - Write response data for master
//! - [`handle_slave_interrupt()`](super::controller::Ast1080I2c::handle_slave_interrupt) - Process slave events
//!
//! These methods are more ergonomic and hardware-aware than generic HAL traits,
//! exposing AST1080-specific features like packet mode and structured interrupt events.

use super::controller::Ast1080I2c;
use super::error::I2cError;
use embedded_hal::i2c::{
    Error, ErrorKind, ErrorType, I2c, NoAcknowledgeSource, Operation, SevenBitAddress,
};

// ============================================================================
// embedded-hal Error Trait Implementation
// ============================================================================

/// Implements the embedded-hal Error trait for `I2cError`.
///
/// Maps AST1080-specific I2C errors to standard embedded-hal `ErrorKind` values.
/// This enables interoperability with any code using the embedded-hal I2C traits.
///
/// # Error Mappings
///
/// - `NoAcknowledge` → `ErrorKind::NoAcknowledge` - Slave did not acknowledge
/// - `ArbitrationLoss` → `ErrorKind::ArbitrationLoss` - Lost bus arbitration
/// - `Bus`, `BusRecoveryFailed` → `ErrorKind::Bus` - Bus errors
/// - `Overrun` → `ErrorKind::Overrun` - Data overrun/underrun
/// - All others → `ErrorKind::Other` - Hardware-specific errors
impl Error for I2cError {
    fn kind(&self) -> ErrorKind {
        match self {
            I2cError::NoAcknowledge => ErrorKind::NoAcknowledge(NoAcknowledgeSource::Unknown),
            I2cError::ArbitrationLoss => ErrorKind::ArbitrationLoss,
            I2cError::Bus | I2cError::BusRecoveryFailed => ErrorKind::Bus,
            I2cError::Overrun => ErrorKind::Overrun,
            I2cError::Timeout
            | I2cError::Busy
            | I2cError::Invalid
            | I2cError::Abnormal
            | I2cError::SlaveError
            | I2cError::InvalidAddress => ErrorKind::Other,
        }
    }
}

/// Associates the `I2cError` type with `Ast1080I2c` for embedded-hal trait implementations.
impl<Y: FnMut(u32)> ErrorType for Ast1080I2c<'_, Y> {
    type Error = I2cError;
}

// ============================================================================
// embedded-hal I2c Trait Implementation (Master Mode)
// ============================================================================

/// Implements the embedded-hal I2c trait for `Ast1080I2c`.
///
/// Provides standard I2C master mode operations compatible with the embedded-hal ecosystem.
/// Operations use the controller's configured transfer mode.
///
/// # Supported Operations
///
/// - **write**: Send data to a slave device
/// - **read**: Receive data from a slave device  
/// - **`write_read`**: Write then read without releasing the bus (combined transaction)
/// - **transaction**: Execute a sequence of read/write operations
///
/// # Buffer Mode Limitations
///
/// Master reads and writes use chunks of up to 16 bytes within the same
/// bus transaction.
///
/// # Example
///
/// ```no_run
/// # fn example<I: embedded_hal::i2c::I2c>(i2c: &mut I) -> Result<(), I::Error> {
///
/// // Write data to slave at address 0x50
/// i2c.write(0x50, &[0x00, 0x01, 0x02])?;
///
/// // Read data from slave at address 0x51
/// let mut buffer = [0u8; 4];
/// i2c.read(0x51, &mut buffer)?;
///
/// // Combined write-read transaction
/// i2c.write_read(0x52, &[0xA0], &mut buffer)?;
/// # Ok(())
/// # }
/// ```
impl<Y: FnMut(u32)> I2c<SevenBitAddress> for Ast1080I2c<'_, Y> {
    /// Writes data to an I2C slave device.
    ///
    /// # Arguments
    ///
    /// * `address` - 7-bit I2C slave address
    /// * `bytes` - Data bytes to write
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - The slave does not acknowledge (`NoAcknowledge`)
    /// - Bus arbitration is lost (`ArbitrationLoss`)
    /// - A bus error occurs (`Bus`)
    /// - The operation times out (`Timeout`)
    fn write(&mut self, address: SevenBitAddress, bytes: &[u8]) -> Result<(), Self::Error> {
        Ast1080I2c::write(self, address, bytes)
    }

    /// Reads data from an I2C slave device.
    ///
    /// # Arguments
    ///
    /// * `address` - 7-bit I2C slave address
    /// * `buffer` - Buffer to store received data
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - The slave does not acknowledge (`NoAcknowledge`)
    /// - Bus arbitration is lost (`ArbitrationLoss`)
    /// - A bus error occurs (`Bus`)
    /// - The operation times out (`Timeout`)
    fn read(&mut self, address: SevenBitAddress, buffer: &mut [u8]) -> Result<(), Self::Error> {
        Ast1080I2c::read(self, address, buffer)
    }

    /// Performs a combined write-read transaction without releasing the bus.
    ///
    /// This is commonly used to write a register address followed by reading
    /// the register value in a single atomic transaction.
    ///
    /// # Arguments
    ///
    /// * `address` - 7-bit I2C slave address
    /// * `bytes` - Data bytes to write first
    /// * `buffer` - Buffer to store read data
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - The slave does not acknowledge (`NoAcknowledge`)
    /// - Bus arbitration is lost (`ArbitrationLoss`)
    /// - A bus error occurs (`Bus`)
    /// - The operation times out (`Timeout`)
    ///
    /// # Example
    ///
    /// ```no_run
    /// # fn example<I: embedded_hal::i2c::I2c>(i2c: &mut I) -> Result<(), I::Error> {
    /// // Read from register 0x10 at slave address 0x50
    /// let mut data = [0u8; 4];
    /// i2c.write_read(0x50, &[0x10], &mut data)?;
    /// # Ok(())
    /// # }
    /// ```
    fn write_read(
        &mut self,
        address: SevenBitAddress,
        bytes: &[u8],
        buffer: &mut [u8],
    ) -> Result<(), Self::Error> {
        Ast1080I2c::write_read(self, address, bytes, buffer)
    }

    /// Executes I2C operations in order using separate read or write calls.
    ///
    /// Use `write_read` for a write followed by a repeated-start read.
    ///
    /// # Arguments
    ///
    /// * `address` - 7-bit I2C slave address for all operations
    /// * `operations` - Slice of read/write operations to execute
    ///
    /// # Errors
    ///
    /// Returns an error if any operation fails. Subsequent operations are not
    /// executed if an error occurs.
    ///
    /// # Example
    ///
    /// ```no_run
    /// # use embedded_hal::i2c::Operation;
    /// # fn example<I: embedded_hal::i2c::I2c>(i2c: &mut I) -> Result<(), I::Error> {
    /// let mut read_buf = [0u8; 4];
    /// let mut ops = [
    ///     Operation::Write(&[0x10]),        // Write register address
    ///     Operation::Read(&mut read_buf),   // Read register value
    /// ];
    /// i2c.transaction(0x50, &mut ops)?;
    /// # Ok(())
    /// # }
    /// ```
    fn transaction(
        &mut self,
        address: SevenBitAddress,
        operations: &mut [Operation<'_>],
    ) -> Result<(), Self::Error> {
        // Execute each operation in sequence
        for op in operations {
            match op {
                Operation::Read(buf) => self.read(address, buf)?,
                Operation::Write(data) => self.write(address, data)?,
            }
        }
        Ok(())
    }
}
