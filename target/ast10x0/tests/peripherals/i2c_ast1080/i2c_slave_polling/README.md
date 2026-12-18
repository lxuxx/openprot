# AST1080 I2C slave polling test

The test runs I2C4 as a 7-bit slave at address `0x42`, at Standard speed
(100 kHz) with SMBus timeout disabled. Set `I2C4_MODE` in
[target.rs](target.rs) to `DmaMode` (the default) or `BufferMode`.
An external master drives the bus.

## Build

```bash
bazelisk build --platforms=//target/ast10x0 \
  //target/ast10x0/tests/peripherals/i2c_ast1080/i2c_slave_polling:i2c_slave_polling
```

The package directory under `bazel-bin` contains `i2c_slave_polling.elf`
and `i2c_slave_polling.bin`.

## Run on hardware

1. Connect the AST1080 I2C4 SCL and SDA to the external master and connect
   ground between them. Use compatible I/O voltages and suitable pull-ups.
2. Configure a 100 MHz I2C APB input to match `ClockConfig::ast1080_default()`.
   Configure UART12/BMC-UART clocks, pinmux, baud rate, and line format.
   Keep the other I2C ports idle because the test resets the shared I2C block.
3. Load `i2c_slave_polling.bin` into SRAM at address zero and start through
   its vector table. Check the startup readback for
   `SCU910=0x00000000 SCU918=0x00000000`. The test clears both registers
   before initializing the DMA buffers so the CPU data cache is disabled.
   The `.ram_nc` linker section places the buffers in SRAM.
4. Wait for `SLAVE READY addr=0x42` and the I2CG/I2C4 register dump to finish.
   Send writes or request one-byte reads from `0x42`.

## Interpret the output

The loop polls `handle_slave_interrupt()` and prints bytes returned by
`slave_read()`. On a `DataSent` or `DataReceivedAndSent` event, it queues
one byte with `slave_write()`, starting at `0xaa` and incrementing on each
successful queue. Compare the received bytes and the queued TX sequence with
the external master's log.

The loop exits after 100 counted events. `DataReceived`, `DataSent`, and
`DataReceivedAndSent` each count once. The test then disables the slave and
prints `TEST_RESULT:PASS` on successful completion, or `TEST_RESULT:FAIL`
if a test step returns an error. The UART payload comparison is manual.
