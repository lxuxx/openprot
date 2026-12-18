# AST1080 I2C master read/write test

The test runs I2C4 as a master and exercises an external EEPROM or
compatible target at seven-bit address `0x40`.

## Build

```bash
bazelisk build --platforms=//target/ast10x0 \
  //target/ast10x0/tests/peripherals/i2c_ast1080/i2c_master_rw:i2c_master_rw
```

The package directory under `bazel-bin` contains `i2c_master_rw.elf`
and `i2c_master_rw.bin`.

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

## Run the test

Set `USE_DMA` in [master_target.rs](master_target.rs) to `true` (the
default) for DMA, or `false` for buffer mode. Connect an EEPROM or
compatible target at seven-bit address `0x40` before starting `i2c_master_rw.bin`.

The master generates four random bytes using the SCU RNG and writes them
to offset `0x00`. It then writes the offset again and uses a repeated START
to read four bytes. It prints both byte sequences. `TEST_RESULT:PASS`
indicates that both transfers completed. Compare the two sequences in the
log to verify the data.
