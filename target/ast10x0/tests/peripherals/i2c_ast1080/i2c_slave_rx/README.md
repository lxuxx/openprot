# AST1080 I2C slave receive test

The test runs I2C4 as a slave at seven-bit address `0x42`. An external
master sends the write. The [I2C master read/write test](../i2c_master_rw/README.md)
is built separately and uses an EEPROM-style target at `0x40`.

## Build

```bash
bazelisk build --platforms=//target/ast10x0 \
  //target/ast10x0/tests/peripherals/i2c_ast1080/i2c_slave_rx:i2c_slave_rx
```

The package directory under `bazel-bin` contains `i2c_slave_rx.elf`
and `i2c_slave_rx.bin`.

## Hardware setup

Connect I2C4 SCL, SDA, and ground to the external device with compatible
I/O voltages and suitable pull-ups. Configure a 100 MHz I2C APB input
to match `ClockConfig::ast1080_default()` and configure UART12/BMC-UART
for console output. The image configures I2C4 pinmux, resets the shared
I2C block, and uses Standard speed with SMBus timeout disabled. Keep the
other I2C ports idle. For DMA mode, the board must provide non-cacheable
SRAM for the buffers in `.ram_nc`.

Load the selected binary into SRAM at address zero and start through its
vector table.

## Slave receive test

Set `I2C4_MODE` in [target.rs](target.rs) to `DmaMode` (the default) or
`BufferMode`. Start `i2c_slave_rx.bin`, wait for `SLAVE READY addr=0x42`
and the register dump, then send one write from an external master to
`0x42`.

The image waits for an RX event, prints the event length and the actual
bytes drained, checks the receive latch, and disables slave mode.
`TEST_RESULT:PASS` confirms the receive and shutdown steps completed.
Check the byte count and payload in the UART log.
