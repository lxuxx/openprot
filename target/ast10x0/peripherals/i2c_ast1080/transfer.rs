// Licensed under the Apache-2.0 license
// SPDX-License-Identifier: Apache-2.0

//! Transfer mode implementation
//!
//! Note: The `start_transfer`, `start_byte_mode`, and `start_buffer_mode` functions
//! are kept for potential future use or testing. The main byte/buffer mode logic
//! is now in master.rs with inline command building for better control.

use super::{constants, controller::Ast1080I2c, error::I2cError, types::I2cXferMode};

#[allow(dead_code)]
impl<Y: FnMut(u32)> Ast1080I2c<'_, Y> {
    /// Start a transfer (common setup for byte/buffer modes)
    ///
    /// Note: Currently unused - byte/buffer mode functions in master.rs
    /// handle command building directly for better control.
    pub(crate) fn start_transfer(
        &mut self,
        addr: u8,
        is_read: bool,
        len: usize,
    ) -> Result<(), I2cError> {
        if len == 0 || len > 255 {
            return Err(I2cError::Invalid);
        }

        self.current_addr = addr;
        #[allow(clippy::cast_possible_truncation)]
        {
            self.current_len = len as u32;
        }
        self.current_xfer_cnt = 0;
        self.completion = false;

        // Clear any previous status
        self.clear_interrupts(0xffff_ffff);

        match self.xfer_mode {
            I2cXferMode::ByteMode => {
                self.start_byte_mode(addr, is_read, len);
                Ok(())
            }
            I2cXferMode::BufferMode => self.start_buffer_mode(addr, is_read, len),
            // DMA mode transfers are initiated directly in master.rs (write_dma_mode / read_dma_mode)
            I2cXferMode::DmaMode => Err(super::error::I2cError::Invalid),
        }
    }

    /// Start transfer in byte mode
    ///
    /// Byte mode uses packet mode with single-byte transfers.
    /// Command register is i2c18, data register is i2c08.
    fn start_byte_mode(&mut self, addr: u8, is_read: bool, len: usize) {
        // Build command: packet mode + address + start
        let mut cmd = constants::AST_I2CM_PKT_EN
            | constants::ast_i2cm_pkt_addr(addr)
            | constants::AST_I2CM_START_CMD;

        if is_read {
            cmd |= constants::AST_I2CM_RX_CMD;
            // For last byte (or single byte), send NACK and STOP
            if len == 1 {
                cmd |= constants::AST_I2CM_RX_CMD_LAST | constants::AST_I2CM_STOP_CMD;
            }
        } else {
            cmd |= constants::AST_I2CM_TX_CMD;
            // For last byte (or single byte), send STOP
            if len == 1 {
                cmd |= constants::AST_I2CM_STOP_CMD;
            }
        }

        // Issue command to i2c18 (Master Command Register)
        unsafe {
            self.regs().i2c18().write(|w| w.bits(cmd));
        }
    }

    /// Start a single buffer-mode chunk (up to 16 bytes).
    ///
    /// Buffer mode uses packet mode with hardware buffer for multi-byte transfers.
    /// All command bits go to i2c18 in a single write.
    fn start_buffer_mode(&mut self, addr: u8, is_read: bool, len: usize) -> Result<(), I2cError> {
        if len > constants::BUFFER_MODE_SIZE {
            return Err(I2cError::Invalid);
        }

        // Configure buffer size in i2c0c before issuing command
        #[allow(clippy::cast_possible_truncation)]
        if is_read {
            // Set RX buffer size (len - 1)
            self.regs().i2c0c().modify(|r, w| unsafe {
                w.bits((r.bits() & !(0x1f << 16)) | (u32::from((len - 1) as u8) << 16))
            });
        } else {
            // Set TX byte count (len - 1)
            self.regs().i2c0c().modify(|r, w| unsafe {
                w.bits((r.bits() & !(0x1f << 8)) | (u32::from((len - 1) as u8) << 8))
            });
        }

        // Build command: PKT_EN + address + START + TX/RX + BUFF_EN + STOP
        let mut cmd = constants::AST_I2CM_PKT_EN
            | constants::ast_i2cm_pkt_addr(addr)
            | constants::AST_I2CM_START_CMD;

        if is_read {
            cmd |= constants::AST_I2CM_RX_CMD
                | constants::AST_I2CM_RX_BUFF_EN
                | constants::AST_I2CM_RX_CMD_LAST;
        } else {
            cmd |= constants::AST_I2CM_TX_CMD | constants::AST_I2CM_TX_BUFF_EN;
        }

        // Add stop for last chunk
        cmd |= constants::AST_I2CM_STOP_CMD;

        // Issue command to i2c18 (Master Command Register) - single write
        unsafe {
            self.regs().i2c18().write(|w| w.bits(cmd));
        }

        Ok(())
    }

    /// Copy data to the hardware buffer at a byte offset from its beginning.
    /// The complete range must fit in the PAC buffer register block; the
    /// transfer length must also fit within BUFFER_MODE_SIZE.
    /// Partial DWORD writes preserve bytes outside the requested range.
    pub(crate) fn copy_to_buffer(&mut self, data: &[u8], offset: u32) -> Result<(), I2cError> {
        let offset = usize::try_from(offset).map_err(|_| I2cError::Invalid)?;
        let buff_regs = self.buff_regs();
        // Transfer length and buffer-relative address range are separate limits.
        // In particular, master RX starts at 0x10, after the TX window.
        let capacity = core::mem::size_of_val(buff_regs);
        if data.len() > constants::BUFFER_MODE_SIZE
            || offset > capacity
            || data.len() > capacity - offset
        {
            return Err(I2cError::Invalid);
        }

        let mut copied = 0;
        while copied < data.len() {
            let position = offset + copied;
            let byte_start = position % 4;
            let count = (4 - byte_start).min(data.len() - copied);
            let reg = buff_regs.buff(position / 4);
            let mut bytes = if byte_start == 0 && count == 4 {
                [0u8; 4]
            } else {
                reg.read().bits().to_le_bytes()
            };
            bytes[byte_start..byte_start + count].copy_from_slice(&data[copied..copied + count]);
            unsafe {
                reg.write(|w| w.bits(u32::from_le_bytes(bytes)));
            }
            copied += count;
        }
        Ok(())
    }

    /// Copy data from the hardware buffer at a byte offset from its beginning.
    /// Unaligned offsets are supported; out-of-range requests perform no reads.
    pub(crate) fn copy_from_buffer(&self, data: &mut [u8], offset: u32) -> Result<(), I2cError> {
        let offset = usize::try_from(offset).map_err(|_| I2cError::Invalid)?;
        let buff_regs = self.buff_regs();
        // Transfer length and buffer-relative address range are separate limits.
        // In particular, master RX starts at 0x10, after the TX window.
        let capacity = core::mem::size_of_val(buff_regs);
        if data.len() > constants::BUFFER_MODE_SIZE
            || offset > capacity
            || data.len() > capacity - offset
        {
            return Err(I2cError::Invalid);
        }

        let mut copied = 0;
        while copied < data.len() {
            let position = offset + copied;
            let byte_start = position % 4;
            let count = (4 - byte_start).min(data.len() - copied);
            let bytes = buff_regs.buff(position / 4).read().bits().to_le_bytes();
            data[copied..copied + count].copy_from_slice(&bytes[byte_start..byte_start + count]);
            copied += count;
        }
        Ok(())
    }
}
