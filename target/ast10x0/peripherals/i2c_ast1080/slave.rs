// Licensed under the Apache-2.0 license
// SPDX-License-Identifier: Apache-2.0

//! AST1080 I2C Slave/Target Mode Implementation
//!
//! This module provides slave (target) mode functionality for the AST1080 I2C controllers.
//! In slave mode, the controller responds to requests from an external I2C master.

use super::I2cXferMode;

use super::{constants, controller::Ast1080I2c, error::I2cError};

/// Maximum slave receive buffer size (hardware limitation)
pub const SLAVE_BUFFER_SIZE: usize = 256;

/// Slave RX DMA enable bit in slave command register (i2c28 bit 9).
///
/// When set, the hardware writes received bytes into the DMA buffer pointed to
/// by i2c38/i2c3c instead of the 32-byte FIFO. Supports up to 4096-byte transfers.
const AST_I2CS_RX_DMA_EN: u32 = 1 << 9;

/// Slave mode configuration
#[derive(Debug, Clone, Copy)]
pub struct SlaveConfig {
    /// Primary slave address (7-bit)
    pub address: u8,
    /// Enable packet mode for slave
    pub packet_mode: bool,
    /// Use buffer mode (32 bytes) vs byte mode (1 byte)
    pub buffer_mode: bool,
}

impl SlaveConfig {
    /// Create a new slave configuration
    pub fn new(address: u8) -> Result<Self, I2cError> {
        if address > 0x7F {
            return Err(I2cError::InvalidAddress);
        }

        Ok(Self {
            address,
            packet_mode: true, // Recommended for performance
            buffer_mode: true, // Recommended for performance
        })
    }
}

/// Slave mode events
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlaveEvent {
    /// Master is requesting to read from us (we need to send data)
    ReadRequest,
    /// Master is writing to us (we're receiving data)
    WriteRequest,
    /// Data received from master
    DataReceived { len: usize },
    /// Data sent to master
    DataSent { len: usize },
    /// Data received from master and send data to master (combined event)
    DataReceivedAndSent { rx_len: usize, tx_len: usize },
    /// Stop condition received
    Stop,
}

/// Slave mode data buffer for application-level buffering
pub struct SlaveBuffer {
    data: [u8; SLAVE_BUFFER_SIZE],
    len: usize,
}

impl Default for SlaveBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl SlaveBuffer {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            data: [0u8; SLAVE_BUFFER_SIZE],
            len: 0,
        }
    }

    #[must_use]
    pub fn data(&self) -> &[u8] {
        &self.data[..self.len]
    }

    pub fn data_mut(&mut self) -> &mut [u8] {
        &mut self.data[..self.len]
    }

    pub fn set_len(&mut self, len: usize) {
        self.len = len.min(SLAVE_BUFFER_SIZE);
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }

    pub fn write(&mut self, data: &[u8]) -> usize {
        let to_copy = data.len().min(SLAVE_BUFFER_SIZE);
        self.data[..to_copy].copy_from_slice(&data[..to_copy]);
        self.len = to_copy;
        to_copy
    }
}

impl<Y: FnMut(u32)> Ast1080I2c<'_, Y> {
    #[inline]
    #[allow(dead_code)]
    fn slave_rx_len(&self) -> usize {
        self.regs().i2c4c().read().srxlenact().bits() as usize
    }

    /// Arm slave receive path based on transfer mode.
    #[allow(dead_code)]
    fn arm_slave_receive(&mut self, cmd: &mut u32) {
        if self.xfer_mode == I2cXferMode::DmaMode {
            if let Some(dma_buf) = self.slave_dma_buf.as_deref_mut() {
                let dma_addr = dma_buf.as_mut_ptr() as u32;
                let dma_len = u16::try_from(dma_buf.len().min(4096) - 1).unwrap_or(u16::MAX);
                unsafe {
                    self.regs().i2c4c().write(|w| w.bits(0));
                    self.regs().i2c38().write(|w| w.bits(dma_addr));
                    self.regs().i2c3c().write(|w| w.bits(dma_addr));
                    self.regs()
                        .i2c2c()
                        .write(|w| w.srxlen().bits(dma_len | 0x8000));
                }
                *cmd |= AST_I2CS_RX_DMA_EN;
            } else {
                *cmd |= constants::AST_I2CS_RX_DMA_EN;
                self.regs().i2c2c().write(|w| unsafe {
                    w.bits(u32::from(constants::I2C_BUF_SIZE - 1) << 16 | (1 << 31))
                });
            }
        } else if self.xfer_mode == I2cXferMode::BufferMode {
            *cmd |= constants::AST_I2CS_RX_DMA_EN;
            self.regs().i2c2c().write(|w| unsafe {
                w.bits(u32::from(constants::I2C_BUF_SIZE - 1) << 16 | (1 << 31))
            });
        } else {
            *cmd &= !constants::AST_I2CS_PKT_MODE_EN;
        }
    }

    /// Configure the controller for slave mode
    pub fn configure_slave(&mut self, config: &SlaveConfig) -> Result<(), I2cError> {
        // Disable master mode while the slave registers are programmed so the
        // shared controller is quiescent during setup; its prior state is
        // restored at the end so slave-only callers keep master off.
        let master_was_enabled = self.regs().i2c00().read().msten().bit();
        self.regs().i2c00().modify(|_, w| w.msten().clear_bit());

        // Set slave address
        self.regs()
            .i2c40()
            .write(|w| unsafe { w.saddr0().bits(config.address).saddr0en().bit(true) });

        // Clear slave interrupts
        self.clear_slave_interrupts();

        // Enable slave mode and save address byte in packet mode (I2CC00 bit 20)
        // This makes the hardware include the destination address byte in the receive buffer
        // which is required for MCTP-over-SMBus (DSP0237) packet format.
        self.regs().i2c00().modify(|r, w| unsafe {
            w.bits(
                r.bits() | constants::AST_I2CC_SLAVE_EN | constants::AST_I2CC_SLAVE_PKT_SAVE_ADDR,
            )
        });

        // Configure slave mode
        let mut cmd = 0u32;

        if config.packet_mode {
            cmd |= constants::AST_I2CS_PKT_MODE_EN;
            cmd |= constants::AST_I2CS_ACTIVE_ALL;
        }

        if self.xfer_mode == I2cXferMode::BufferMode {
            cmd |= constants::AST_I2CS_RX_DMA_EN;
            self.regs().i2c2c().write(|w| unsafe {
                w.bits(u32::from(constants::I2C_BUF_SIZE - 1) << 16 | (1 << 31))
            });
        } else if self.xfer_mode == I2cXferMode::DmaMode {
            if let Some(dma_buf) = self.slave_dma_buf.as_deref_mut() {
                // Arm slave DMA: point hardware at the non-cached buffer and enable RX_DMA.
                // i2c38/i2c3c hold the physical DMA buffer address (same address in
                // both registers — the hardware uses both for different address widths).
                // i2c2c sets the DMA receive length and enables the length register.
                let dma_addr = dma_buf.as_mut_ptr() as u32;
                let dma_len = u16::try_from(dma_buf.len().min(4096) - 1).unwrap_or(u16::MAX);
                unsafe {
                    self.regs().i2c38().write(|w| w.bits(dma_addr));
                    self.regs().i2c3c().write(|w| w.bits(dma_addr));
                    self.regs()
                        .i2c2c()
                        .write(|w| w.srxlen().bits(dma_len | 0x8000));
                }
                cmd |= constants::AST_I2CS_RX_DMA_EN;
            } else {
                // No DMA buffer provided — fall back to buffer mode.
                cmd |= constants::AST_I2CS_RX_DMA_EN;
                self.regs().i2c2c().write(|w| unsafe {
                    w.bits(u32::from(constants::I2C_BUF_SIZE - 1) << 16 | (1 << 31))
                });
            }
        } else {
            cmd &= !constants::AST_I2CS_PKT_MODE_EN;
        }

        // Set slave command register
        unsafe {
            self.regs().i2c28().write(|w| w.bits(cmd));
        }

        // Enable slave interrupts
        self.enable_slave_interrupts();

        // Restore master mode to its prior state: dual master+slave callers
        // (e.g. MCTP) get it back on; slave-only callers keep it off.
        if master_was_enabled {
            self.regs().i2c00().modify(|_, w| w.msten().set_bit());
        }

        Ok(())
    }

    /// Enable slave mode interrupts
    fn enable_slave_interrupts(&mut self) {
        let mut mask = constants::AST_I2CS_PKT_DONE | constants::AST_I2CS_INACTIVE_TO;
        if self.xfer_mode == I2cXferMode::BufferMode || self.xfer_mode == I2cXferMode::DmaMode {
            mask |= constants::AST_I2CM_ABNORMAL
                | constants::AST_I2CM_NORMAL_STOP
                | constants::AST_I2CM_RX_DONE
                | constants::AST_I2CM_TX_ACK;
        }

        unsafe {
            self.regs().i2c20().write(|w| w.bits(mask));
        }
    }

    /// Clear slave mode interrupts
    fn clear_slave_interrupts(&mut self) {
        unsafe {
            self.regs().i2c24().write(|w| w.bits(0xFFFF_FFFF));
            let _ = self.regs().i2c24().read().bits();
        }
    }

    /// Enable slave mode (re-enable after disable)
    ///
    /// This re-enables slave mode and interrupts without reconfiguring the address.
    /// Use `configure_slave()` for initial setup, this for re-enabling after `disable_slave()`.
    pub fn enable_slave(&mut self) {
        // Enable slave mode
        self.regs().i2c00().modify(|_, w| w.slven().set_bit());

        // Enable slave interrupts
        self.enable_slave_interrupts();
    }

    /// Disable slave mode
    pub fn disable_slave(&mut self) {
        // Disable interrupts
        unsafe {
            self.regs().i2c20().write(|w| w.bits(0));
        }

        // Clear interrupts
        self.clear_slave_interrupts();

        // Disable slave mode
        self.regs().i2c00().modify(|_, w| w.slven().clear_bit());
    }

    /// Check if slave has received data
    #[must_use]
    pub fn slave_has_data(&self) -> bool {
        let status = self.regs().i2c24().read().bits();
        (status & constants::AST_I2CS_RX_DONE) != 0
    }

    /// Read data received in slave mode
    pub fn slave_read(&mut self, buffer: &mut [u8]) -> Result<usize, I2cError> {
        // Get receive length from buffer length register
        if self.xfer_mode == I2cXferMode::BufferMode {
            // AST_I2CC_SLAVE_PKT_SAVE_ADDR (I2CC00 bit 20) deposits the I2C
            // address byte at buffer offset 0. Include it in the returned data;
            // callers that need the full SMBus frame (e.g. MctpI2cEncap::decode)
            // depend on it being present.
            let raw = self.regs().i2c4c().read().srxlenact().bits() as usize;
            let to_read = raw.min(buffer.len()).min(constants::I2C_BUF_SIZE as usize);

            let mut tmp = [0u8; constants::I2C_BUF_SIZE as usize];
            self.copy_from_buffer(&mut tmp[..to_read], self.regs().i2c3c().read().bits())?;
            buffer[..to_read].copy_from_slice(&tmp[..to_read]);

            // Re-enable RX buffer
            self.regs().i2c2c().write(|w| unsafe {
                w.bits(u32::from(constants::I2C_BUF_SIZE - 1) << 16 | (1 << 31))
            });
            let mut cmd = constants::AST_I2CS_ACTIVE_ALL | constants::AST_I2CS_PKT_MODE_EN;
            cmd |= constants::AST_I2CS_RX_DMA_EN;
            unsafe {
                self.regs().i2c28().write(|w| w.bits(cmd));
            }

            Ok(to_read)
        } else if self.xfer_mode == I2cXferMode::DmaMode {
            // DMA mode: the hardware has already DMA'd into `self.dma_buf`.
            // AST_I2CC_SLAVE_PKT_SAVE_ADDR deposits the address byte at dma_buf[0];
            // include it in the returned data (matches buffer-mode treatment above).
            let hw_len = self.regs().i2c4c().read().srxlenact().bits() as usize;
            let to_read = hw_len.min(buffer.len());

            if let Some(dma_buf) = self.slave_dma_buf.as_deref() {
                let src_len = to_read.min(dma_buf.len());
                if let (Some(src), Some(dst)) = (dma_buf.get(..src_len), buffer.get_mut(..src_len))
                {
                    dst.copy_from_slice(src);
                }
            }

            // Re-arm slave DMA for next receive
            let mut cmd = constants::AST_I2CS_ACTIVE_ALL | constants::AST_I2CS_PKT_MODE_EN;
            if let Some(dma_buf) = self.slave_dma_buf.as_deref_mut() {
                let dma_addr = dma_buf.as_mut_ptr() as u32;
                let dma_len = u16::try_from(dma_buf.len().min(4096) - 1).unwrap_or(u16::MAX);
                unsafe {
                    self.regs().i2c4c().write(|w| w.bits(0));
                    self.regs().i2c38().write(|w| w.bits(dma_addr));
                    self.regs().i2c3c().write(|w| w.bits(dma_addr));
                    self.regs()
                        .i2c2c()
                        .write(|w| w.srxlen().bits(dma_len | 0x8000));
                }
                cmd |= constants::AST_I2CS_RX_DMA_EN;
            } else {
                cmd |= constants::AST_I2CS_RX_DMA_EN;
            }
            unsafe {
                self.regs().i2c28().write(|w| w.bits(cmd));
            }

            Ok(to_read)
        } else {
            bare_metal::info!("slave read unkown mode {}", self.xfer_mode as u8);
            Ok(0)
        }
    }

    /// Write data to send in slave mode (in response to read request)
    pub fn slave_write(&mut self, data: &[u8]) -> Result<usize, I2cError> {
        if data.is_empty() {
            return Ok(0);
        }

        if self.xfer_mode == I2cXferMode::BufferMode {
            let to_write = data.len().min(constants::I2C_BUF_SIZE as usize);

            // Copy data to buffer
            self.copy_to_buffer(&data[..to_write], self.regs().i2c38().read().bits())?;

            // Set transfer length
            let tx_len = u32::try_from(to_write - 1).map_err(|_| I2cError::Invalid)?;
            self.regs()
                .i2c2c()
                .write(|w| unsafe { w.bits(tx_len | (1 << 15)) });

            // Arm TX and keep RX armed in one atomic i2c28 write.
            let mut cmd = constants::AST_I2CS_ACTIVE_ALL | constants::AST_I2CS_PKT_MODE_EN;
            cmd |= constants::AST_I2CS_TX_DMA_EN | constants::AST_I2CS_RX_DMA_EN;
            unsafe {
                self.regs().i2c28().write(|w| w.bits(cmd));
            }
            Ok(to_write)
        } else if self.xfer_mode == I2cXferMode::DmaMode {
            if let Some(first_byte) = self
                .slave_dma_buf
                .as_deref_mut()
                .and_then(|buf| buf.first_mut())
            {
                *first_byte = data[0];
                // SAFETY: first_byte points to the byte just written in the DMA buffer.
                let _ = unsafe { core::ptr::read_volatile(first_byte) };
            }

            self.regs()
                .i2c2c()
                .write(|w| unsafe { w.bits(1 << 15) });

            // Arm TX via FIFO and keep RX DMA armed in one atomic i2c28 write.
            let cmd = constants::AST_I2CS_ACTIVE_ALL | constants::AST_I2CS_PKT_MODE_EN | constants::AST_I2CS_TX_DMA_EN;
            unsafe {
                self.regs().i2c28().write(|w| w.bits(cmd));
            }

            Ok(1)
        } else {
            bare_metal::info!("slave write unkown mode {}", self.xfer_mode as u8);
            Ok(0)
        }
    }

    /// Handle slave mode interrupt
    #[allow(clippy::too_many_lines)]
    pub fn handle_slave_interrupt(&mut self) -> Option<SlaveEvent> {
        unsafe {
            self.regs().i2c24().write(|w| {
                w.bits(
                    constants::AST_I2CS_SADDR_PENDING
                        | constants::AST_I2CS_WAIT_TX_DMA
                        | constants::AST_I2CS_WAIT_RX_DMA,
                )
            });
        }
        let isr = self.regs().i2c24().read().bits();
        let mut status =
            isr & !(constants::AST_I2CS_SLAVE_PENDING | constants::AST_I2CS_ADDR_NAK_MASK);

        if (status & constants::AST_I2CS_INACTIVE_TO) != 0 {
            bare_metal::info!(
                "I2C slave: INACTIVE_TO (isr=0x{:08x} status=0x{:08x})",
                isr,
                status
            );
            let mut ac_timing = self.regs().i2c04().read().bits() & 0xffffff;
            ac_timing |= (self.regs().i2c74().read().stimeout().bits() as u32) << 20;
            unsafe {
                self.regs().i2c04().write(|w| w.bits(ac_timing));
            }
            loop {
                let sirq_log = self.regs().i2c8c().read().bits();
                if sirq_log == 0 {
                    break;
                }

                if (sirq_log & constants::AST_I2CC_SADDR_HIT) != 0 {
                    bare_metal::info!("I2C slave: SADDR_HIT (sirq_log=0x{:08x})", sirq_log);
                }
            }
            unsafe {
                self.regs().i2c24().write(|w| w.bits(isr));
            }
            return Some(SlaveEvent::Stop);
        }

        if (status & constants::AST_I2CS_ABNOR_STOP) != 0 {
            bare_metal::info!(
                "I2C slave: ABNOR_STOP (isr=0x{:08x} status=0x{:08x})",
                isr,
                status
            );
            loop {
                let sirq_log = self.regs().i2c8c().read().bits();
                if sirq_log == 0 {
                    break;
                }

                if (sirq_log & constants::AST_I2CC_SADDR_HIT) != 0 {
                    bare_metal::info!("I2C slave: SADDR_HIT (sirq_log=0x{:08x})", sirq_log);
                }
            }
            unsafe {
                self.regs().i2c24().write(|w| w.bits(isr));
            }
            return None;
        }

        unsafe {
            self.regs().i2c24().write(|w| w.bits(isr));
        }
        status &= !(constants::AST_I2CS_PKT_DONE | constants::AST_I2CS_PKT_ERROR);
        let mut cmd: u32 = constants::AST_I2CS_ACTIVE_ALL | constants::AST_I2CS_PKT_MODE_EN;

        if self.xfer_mode == I2cXferMode::BufferMode {
            if status
                == (constants::AST_I2CS_SADDR_PENDING
                    | constants::AST_I2CS_WAIT_RX_DMA
                    | constants::AST_I2CS_SLAVE_MATCH
                    | constants::AST_I2CS_RX_DONE
                    | constants::AST_I2CS_STOP)
            {
                bare_metal::info!(
                    "I2C slave buffer: SADDR_PENDING | WAIT_RX_DMA | SLAVE_MATCH | RX_DONE | STOP (status=0x{:08x})",
                    status
                );
                unsafe {
                    self.regs()
                        .i2c24()
                        .write(|w| w.bits(constants::AST_I2CS_SLAVE_MATCH));
                }

                let _sirq_log = self.regs().i2c8c().read().bits();
                self.regs().i2c8c().read().bits();
                self.regs().i2c8c().read().bits();
                return Some(SlaveEvent::DataReceived {
                    len: self.slave_rx_len(),
                });
            } else if status
                == constants::AST_I2CS_SLAVE_MATCH
                    | constants::AST_I2CS_RX_DONE
                    | constants::AST_I2CS_STOP
            {
                bare_metal::info!(
                    "I2C slave buffer: SLAVE_MATCH | RX_DONE | STOP (status=0x{:08x})",
                    status
                );
                let sirq_log = self.regs().i2c8c().read().bits();
                if sirq_log & constants::AST_I2CC_SADDR_HIT != 0 {
                    self.regs().i2c8c().read().bits();
                }
                return Some(SlaveEvent::DataReceived {
                    len: self.slave_rx_len(),
                });
            } else if status == constants::AST_I2CS_SLAVE_MATCH {
                bare_metal::info!("I2C slave buffer: SLAVE_MATCH (status=0x{:08x})", status);
                let _sirq_log = self.regs().i2c8c().read().bits();
                self.regs().i2c8c().read().bits();

                return Some(SlaveEvent::DataReceived {
                    len: self.slave_rx_len(),
                });
            } else if status
                == (constants::AST_I2CS_SADDR_PENDING
                    | constants::AST_I2CS_SLAVE_MATCH
                    | constants::AST_I2CS_RX_DONE
                    | constants::AST_I2CS_STOP)
                || status == (constants::AST_I2CS_SLAVE_MATCH | constants::AST_I2CS_STOP)
            {
                let matched_flags = if status
                    == (constants::AST_I2CS_SADDR_PENDING
                        | constants::AST_I2CS_SLAVE_MATCH
                        | constants::AST_I2CS_RX_DONE
                        | constants::AST_I2CS_STOP)
                {
                    "SADDR_PENDING | SLAVE_MATCH | RX_DONE | STOP"
                } else {
                    "SLAVE_MATCH | STOP"
                };
                bare_metal::info!(
                    "I2C slave buffer: {} (status=0x{:08x})",
                    matched_flags,
                    status
                );
                let _sirq_log = self.regs().i2c8c().read().bits();
                self.regs().i2c8c().read().bits();

                return Some(SlaveEvent::DataReceived {
                    len: self.slave_rx_len(),
                });
            } else if status
                == (constants::AST_I2CS_WAIT_RX_DMA
                    | constants::AST_I2CS_SLAVE_MATCH
                    | constants::AST_I2CS_RX_DONE
                    | constants::AST_I2CS_STOP)
            {
                bare_metal::info!(
                    "I2C slave buffer: WAIT_RX_DMA | SLAVE_MATCH | RX_DONE | STOP (status=0x{:08x})",
                    status
                );
                let sirq_log = self.regs().i2c8c().read().bits();
                if sirq_log & constants::AST_I2CC_SADDR_HIT != 0 {
                    self.regs().i2c8c().read().bits();
                }

                return Some(SlaveEvent::DataReceived {
                    len: self.slave_rx_len(),
                });
            } else if status == (constants::AST_I2CS_RX_DONE | constants::AST_I2CS_STOP) {
                bare_metal::info!("I2C slave buffer: RX_DONE | STOP (status=0x{:08x})", status);
                let sirq_log = self.regs().i2c8c().read().bits();
                if sirq_log & constants::AST_I2CC_SADDR_HIT != 0 {
                    self.regs().i2c8c().read().bits();
                }

                return Some(SlaveEvent::DataReceived {
                    len: self.slave_rx_len(),
                });
            } else if status
                == (constants::AST_I2CS_TX_NAK
                    | constants::AST_I2CS_STOP
                    | constants::AST_I2CS_SLAVE_MATCH)
            {
                bare_metal::info!(
                    "I2C slave buffer: TX_NAK | STOP | SLAVE_MATCH (status=0x{:08x})",
                    status
                );
                let _sirq_log = self.regs().i2c8c().read().bits();
                self.regs().i2c8c().read().bits();

                self.arm_slave_receive(&mut cmd);
                unsafe {
                    self.regs().i2c28().write(|w| w.bits(cmd));
                }
                return Some(SlaveEvent::Stop);
            } else if status == (constants::AST_I2CS_TX_NAK | constants::AST_I2CS_STOP) {
                bare_metal::info!("I2C slave buffer: TX_NAK | STOP (status=0x{:08x})", status);
                let _sirq_log = self.regs().i2c8c().read().bits();
                self.regs().i2c8c().read().bits();

                self.arm_slave_receive(&mut cmd);
                unsafe {
                    self.regs().i2c28().write(|w| w.bits(cmd));
                }
                return Some(SlaveEvent::Stop);
            } else if status
                == (constants::AST_I2CS_WAIT_RX_DMA
                    | constants::AST_I2CS_TX_NAK
                    | constants::AST_I2CS_STOP
                    | constants::AST_I2CS_SLAVE_MATCH)
            {
                bare_metal::info!(
                    "I2C slave buffer: WAIT_RX_DMA | TX_NAK | STOP | SLAVE_MATCH (status=0x{:08x})",
                    status
                );
                let _sirq_log = self.regs().i2c8c().read().bits();
                self.regs().i2c8c().read().bits();
                self.regs().i2c8c().read().bits();

                self.arm_slave_receive(&mut cmd);
                unsafe {
                    self.regs().i2c28().write(|w| w.bits(cmd));
                }
                return Some(SlaveEvent::Stop);
            } else if status == (constants::AST_I2CS_SLAVE_MATCH | constants::AST_I2CS_WAIT_TX_DMA)
            {
                bare_metal::info!(
                    "I2C slave buffer: SLAVE_MATCH | WAIT_TX_DMA (status=0x{:08x})",
                    status
                );
                let _sirq_log = self.regs().i2c8c().read().bits();

                return Some(SlaveEvent::DataSent{
                    len: constants::I2C_BUF_SIZE as usize
                });
            } else if status == (constants::AST_I2CS_SLAVE_MATCH | constants::AST_I2CS_WAIT_RX_DMA)
            {
                bare_metal::info!(
                    "I2C slave buffer: SLAVE_MATCH | WAIT_RX_DMA (status=0x{:08x})",
                    status
                );
                let _sirq_log = self.regs().i2c8c().read().bits();

                self.arm_slave_receive(&mut cmd);
                unsafe {
                    self.regs().i2c28().write(|w| w.bits(cmd));
                }
                return Some(SlaveEvent::WriteRequest);
            } else if status == (constants::AST_I2CS_TX_ACK | constants::AST_I2CS_WAIT_TX_DMA) {
                bare_metal::info!(
                    "I2C slave buffer: TX_ACK | WAIT_TX_DMA (status=0x{:08x})",
                    status
                );
                let _sirq_log = self.regs().i2c8c().read().bits();

                return Some(SlaveEvent::DataSent{
                    len: constants::I2C_BUF_SIZE as usize
                });
            } else if status
                == (constants::AST_I2CS_WAIT_TX_DMA
                    | constants::AST_I2CS_SLAVE_MATCH
                    | constants::AST_I2CS_RX_DONE
                    | constants::AST_I2CS_STOP)
            {
                bare_metal::info!(
                    "I2C slave buffer: WAIT_TX_DMA | SLAVE_MATCH | RX_DONE | STOP (status=0x{:08x})",
                    status
                );
                let _sirq_log = self.regs().i2c8c().read().bits();
                self.regs().i2c8c().read().bits();

                return Some(SlaveEvent::DataReceived {
                    len: self.slave_rx_len(),
                });
            } else if status
                == (constants::AST_I2CS_WAIT_TX_DMA
                    | constants::AST_I2CS_SLAVE_MATCH
                    | constants::AST_I2CS_RX_DONE)
            {
                bare_metal::info!(
                    "I2C slave buffer: WAIT_TX_DMA | SLAVE_MATCH | RX_DONE (status=0x{:08x})",
                    status
                );
                let _sirq_log = self.regs().i2c8c().read().bits();
                self.regs().i2c8c().read().bits();

                return Some(SlaveEvent::DataReceivedAndSent {
                    rx_len: self.slave_rx_len(),
                    tx_len: constants::I2C_BUF_SIZE as usize,
                });
            } else if status
                == (constants::AST_I2CS_SADDR_PENDING
                    | constants::AST_I2CS_WAIT_TX_DMA
                    | constants::AST_I2CS_SLAVE_MATCH
                    | constants::AST_I2CS_RX_DONE)
                || status
                    == (constants::AST_I2CS_SADDR_PENDING
                        | constants::AST_I2CS_WAIT_TX_DMA
                        | constants::AST_I2CS_SLAVE_MATCH
                        | constants::AST_I2CS_RX_DONE
                        | constants::AST_I2CS_STOP)
            {
                let matched_flags = if status
                    == (constants::AST_I2CS_SADDR_PENDING
                        | constants::AST_I2CS_WAIT_TX_DMA
                        | constants::AST_I2CS_SLAVE_MATCH
                        | constants::AST_I2CS_RX_DONE)
                {
                    "SADDR_PENDING | WAIT_TX_DMA | SLAVE_MATCH | RX_DONE"
                } else {
                    "SADDR_PENDING | WAIT_TX_DMA | SLAVE_MATCH | RX_DONE | STOP"
                };
                bare_metal::info!(
                    "I2C slave buffer: {} (status=0x{:08x})",
                    matched_flags,
                    status
                );
                unsafe {
                    self.regs()
                        .i2c24()
                        .write(|w| w.bits(constants::AST_I2CS_SLAVE_MATCH));
                }

                let _sirq_log = self.regs().i2c8c().read().bits();
                self.regs().i2c8c().read().bits();
                self.regs().i2c8c().read().bits();

                return Some(SlaveEvent::DataReceivedAndSent {
                    rx_len: self.slave_rx_len(),
                    tx_len: constants::I2C_BUF_SIZE as usize,
                });
            } else if status == constants::AST_I2CS_WAIT_TX_DMA {
                bare_metal::info!("I2C slave buffer: WAIT_TX_DMA (status=0x{:08x})", status);
                let _sirq_log = self.regs().i2c8c().read().bits();

                return Some(SlaveEvent::DataSent{
                    len: constants::I2C_BUF_SIZE as usize
                });
            } else if status
                == (constants::AST_I2CS_WAIT_RX_DMA
                    | constants::AST_I2CS_SLAVE_MATCH
                    | constants::AST_I2CS_RX_DONE)
                || status == (constants::AST_I2CS_WAIT_RX_DMA | constants::AST_I2CS_RX_DONE)
            {
                let matched_flags = if status
                    == (constants::AST_I2CS_WAIT_RX_DMA
                        | constants::AST_I2CS_SLAVE_MATCH
                        | constants::AST_I2CS_RX_DONE)
                {
                    "WAIT_RX_DMA | SLAVE_MATCH | RX_DONE"
                } else {
                    "WAIT_RX_DMA | RX_DONE"
                };
                bare_metal::info!(
                    "I2C slave buffer: {} (status=0x{:08x})",
                    matched_flags,
                    status
                );
                let sirq_log = self.regs().i2c8c().read().bits();
                if sirq_log & constants::AST_I2CC_SADDR_HIT != 0 {
                    self.regs().i2c8c().read().bits();
                }
                self.regs().i2c8c().read().bits();

                return Some(SlaveEvent::DataReceived {
                    len: self.slave_rx_len(),
                });
            } else if status == constants::AST_I2CS_STOP {
                bare_metal::info!("I2C slave buffer: STOP (status=0x{:08x})", status);
                let _sirq_log = self.regs().i2c8c().read().bits();

                self.arm_slave_receive(&mut cmd);
                unsafe {
                    self.regs().i2c28().write(|w| w.bits(cmd));
                }
                return Some(SlaveEvent::Stop);
            } else if status == constants::AST_I2CS_WAIT_RX_DMA {
                bare_metal::info!("I2C slave buffer: WAIT_RX_DMA (status=0x{:08x})", status);
                let _sirq_log = self.regs().i2c8c().read().bits();

                return Some(SlaveEvent::DataReceived {
                    len: self.slave_rx_len(),
                });
            } else if isr != 0 {
                bare_metal::info!(
                    "I2C slave buffer: unhandled isr=0x{:08x} status=0x{:08x}",
                    isr,
                    status
                );
            }
            None
        } else if self.xfer_mode == I2cXferMode::DmaMode {
            if status
                == (constants::AST_I2CS_SADDR_PENDING
                    | constants::AST_I2CS_WAIT_RX_DMA
                    | constants::AST_I2CS_SLAVE_MATCH
                    | constants::AST_I2CS_RX_DONE
                    | constants::AST_I2CS_STOP)
                || status
                    == (constants::AST_I2CS_SADDR_PENDING
                        | constants::AST_I2CS_WAIT_RX_DMA
                        | constants::AST_I2CS_SLAVE_MATCH
                        | constants::AST_I2CS_RX_DONE)
            {
                let matched_flags = if status
                    == (constants::AST_I2CS_SADDR_PENDING
                        | constants::AST_I2CS_WAIT_RX_DMA
                        | constants::AST_I2CS_SLAVE_MATCH
                        | constants::AST_I2CS_RX_DONE
                        | constants::AST_I2CS_STOP)
                {
                    "SADDR_PENDING | WAIT_RX_DMA | SLAVE_MATCH | RX_DONE | STOP"
                } else {
                    "SADDR_PENDING | WAIT_RX_DMA | SLAVE_MATCH | RX_DONE"
                };
                bare_metal::info!("I2C slave DMA: {} (status=0x{:08x})", matched_flags, status);
                unsafe {
                    self.regs()
                        .i2c24()
                        .write(|w| w.bits(constants::AST_I2CS_SLAVE_MATCH));
                }

                return Some(SlaveEvent::DataReceived {
                    len: self.slave_rx_len(),
                });
            }
            if status
                == (constants::AST_I2CS_SLAVE_MATCH
                    | constants::AST_I2CS_RX_DONE
                    | constants::AST_I2CS_STOP)
            {
                bare_metal::info!(
                    "I2C slave DMA: SLAVE_MATCH | RX_DONE | STOP (status=0x{:08x})",
                    status
                );
                return Some(SlaveEvent::DataReceived {
                    len: self.slave_rx_len(),
                });
            }
            if status == constants::AST_I2CS_SLAVE_MATCH {
                bare_metal::info!("I2C slave DMA: SLAVE_MATCH (status=0x{:08x})", status);
                return Some(SlaveEvent::DataReceived {
                    len: self.slave_rx_len(),
                });
            }
            if status
                == (constants::AST_I2CS_SADDR_PENDING
                    | constants::AST_I2CS_SLAVE_MATCH
                    | constants::AST_I2CS_RX_DONE
                    | constants::AST_I2CS_STOP)
                || status == (constants::AST_I2CS_SLAVE_MATCH | constants::AST_I2CS_STOP)
            {
                let matched_flags = if status
                    == (constants::AST_I2CS_SADDR_PENDING
                        | constants::AST_I2CS_SLAVE_MATCH
                        | constants::AST_I2CS_RX_DONE
                        | constants::AST_I2CS_STOP)
                {
                    "SADDR_PENDING | SLAVE_MATCH | RX_DONE | STOP"
                } else {
                    "SLAVE_MATCH | STOP"
                };
                bare_metal::info!("I2C slave DMA: {} (status=0x{:08x})", matched_flags, status);
                return Some(SlaveEvent::DataReceived {
                    len: self.slave_rx_len(),
                });
            }
            if status
                == (constants::AST_I2CS_WAIT_RX_DMA
                    | constants::AST_I2CS_SLAVE_MATCH
                    | constants::AST_I2CS_RX_DONE
                    | constants::AST_I2CS_STOP)
            {
                bare_metal::info!(
                    "I2C slave DMA: WAIT_RX_DMA | SLAVE_MATCH | RX_DONE | STOP (status=0x{:08x})",
                    status
                );
                return Some(SlaveEvent::DataReceived {
                    len: self.slave_rx_len(),
                });
            }
            if status == (constants::AST_I2CS_RX_DONE | constants::AST_I2CS_STOP) {
                bare_metal::info!("I2C slave DMA: RX_DONE | STOP (status=0x{:08x})", status);
                return Some(SlaveEvent::DataReceived {
                    len: self.slave_rx_len(),
                });
            }
            if status
                == (constants::AST_I2CS_TX_NAK
                    | constants::AST_I2CS_SLAVE_MATCH
                    | constants::AST_I2CS_STOP)
            {
                bare_metal::info!(
                    "I2C slave DMA: TX_NAK | SLAVE_MATCH | STOP (status=0x{:08x})",
                    status
                );
                self.arm_slave_receive(&mut cmd);
                unsafe {
                    self.regs().i2c28().write(|w| w.bits(cmd));
                }
                return Some(SlaveEvent::Stop);
            }
            if status == (constants::AST_I2CS_TX_NAK | constants::AST_I2CS_STOP) {
                bare_metal::info!("I2C slave DMA: TX_NAK | STOP (status=0x{:08x})", status);
                self.arm_slave_receive(&mut cmd);
                unsafe {
                    self.regs().i2c28().write(|w| w.bits(cmd));
                }
                return Some(SlaveEvent::Stop);
            }
            if status
                == (constants::AST_I2CS_WAIT_RX_DMA
                    | constants::AST_I2CS_TX_NAK
                    | constants::AST_I2CS_STOP
                    | constants::AST_I2CS_SLAVE_MATCH)
            {
                bare_metal::info!(
                    "I2C slave DMA: WAIT_RX_DMA | TX_NAK | STOP | SLAVE_MATCH (status=0x{:08x})",
                    status
                );
                self.arm_slave_receive(&mut cmd);
                unsafe {
                    self.regs().i2c28().write(|w| w.bits(cmd));
                }
                return Some(SlaveEvent::WriteRequest);
            }
            if status == (constants::AST_I2CS_SLAVE_MATCH | constants::AST_I2CS_WAIT_TX_DMA) {
                bare_metal::info!(
                    "I2C slave DMA: SLAVE_MATCH | WAIT_TX_DMA (status=0x{:08x})",
                    status
                );
                unsafe {
                    self.regs()
                        .i2c28()
                        .write(|w| w.bits(cmd | constants::AST_I2CS_TX_DMA_EN));
                }
                return Some(SlaveEvent::DataSent {
                    len: constants::I2C_BUF_SIZE as usize,
                });
            }
            if status == (constants::AST_I2CS_TX_ACK | constants::AST_I2CS_WAIT_TX_DMA) {
                // bare_metal::info!(
                //     "I2C slave DMA: TX_ACK | WAIT_TX_DMA (status=0x{:08x})",
                //     status
                // );
                return Some(SlaveEvent::DataSent {
                    len: 1,
                });
            }
            if status
                == (constants::AST_I2CS_WAIT_TX_DMA
                    | constants::AST_I2CS_SLAVE_MATCH
                    | constants::AST_I2CS_RX_DONE
                    | constants::AST_I2CS_STOP)
            {
                bare_metal::info!(
                    "I2C slave DMA: WAIT_TX_DMA | SLAVE_MATCH | RX_DONE | STOP (status=0x{:08x})",
                    status
                );
                return Some(SlaveEvent::DataReceivedAndSent {
                    rx_len: self.slave_rx_len(),
                    tx_len: constants::I2C_BUF_SIZE as usize,
                });
            }
            if status
                == (constants::AST_I2CS_WAIT_TX_DMA
                    | constants::AST_I2CS_SLAVE_MATCH
                    | constants::AST_I2CS_RX_DONE)
            {
                bare_metal::info!(
                    "I2C slave DMA: WAIT_TX_DMA | SLAVE_MATCH | RX_DONE (status=0x{:08x})",
                    status
                );
                return Some(SlaveEvent::DataReceivedAndSent {
                    rx_len: self.slave_rx_len(),
                    tx_len: constants::I2C_BUF_SIZE as usize,
                });
            }
            if status
                == (constants::AST_I2CS_SADDR_PENDING
                    | constants::AST_I2CS_WAIT_TX_DMA
                    | constants::AST_I2CS_SLAVE_MATCH
                    | constants::AST_I2CS_RX_DONE)
            {
                bare_metal::info!(
                    "I2C slave DMA: SADDR_PENDING | WAIT_TX_DMA | SLAVE_MATCH | RX_DONE (status=0x{:08x})",
                    status
                );
                unsafe {
                    self.regs()
                        .i2c24()
                        .write(|w| w.bits(constants::AST_I2CS_SLAVE_MATCH));
                }
                return Some(SlaveEvent::DataReceivedAndSent {
                    rx_len: self.slave_rx_len(),
                    tx_len: constants::I2C_BUF_SIZE as usize,
                });
            }
            if status
                == (constants::AST_I2CS_SADDR_PENDING
                    | constants::AST_I2CS_WAIT_TX_DMA
                    | constants::AST_I2CS_SLAVE_MATCH
                    | constants::AST_I2CS_RX_DONE
                    | constants::AST_I2CS_STOP)
            {
                bare_metal::info!(
                    "I2C slave DMA: SADDR_PENDING | WAIT_TX_DMA | SLAVE_MATCH | RX_DONE | STOP (status=0x{:08x})",
                    status
                );
                unsafe {
                    self.regs()
                        .i2c24()
                        .write(|w| w.bits(constants::AST_I2CS_SLAVE_MATCH));
                }
                return Some(SlaveEvent::DataReceivedAndSent {
                    rx_len: self.slave_rx_len(),
                    tx_len: constants::I2C_BUF_SIZE as usize,
                });
            }
            if status == constants::AST_I2CS_WAIT_TX_DMA {
                bare_metal::info!("I2C slave DMA: WAIT_TX_DMA (status=0x{:08x})", status);
                return Some(SlaveEvent::DataSent{
                    len: constants::I2C_BUF_SIZE as usize,
                });
            }

            if isr != 0 {
                // bare_metal::info!(
                //     "I2C slave DMA: unhandled isr=0x{:08x} status=0x{:08x} I2C08=0x{:08x}",
                //     isr,
                //     status,
                //     self.regs().i2c08().read().bits()
                // );
            }

            // clear the SIRQ log
            while self.regs().i2c8c().read().bits() != 0 {}

            None
        } else {
            bare_metal::error!("Unknown transfer mode");
            None
        }
    }
}
