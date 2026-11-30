# AST1080 I2C slave receive test

Bare-metal port of `i2c/i2c_slave_rx`, with a slave image and a companion
master image. Both use the AST1080 driver directly and the shared AST1080
startup/UART runtime.

## Build

```bash
bazelisk build --platforms=//target/ast10x0 \
  //target/ast10x0/tests/peripherals/i2c_ast1080/i2c_slave_rx:i2c_slave_rx \
  //target/ast10x0/tests/peripherals/i2c_ast1080/i2c_slave_rx:master
```

The package's directory under `bazel-bin` contains `i2c_slave_rx.elf`,
`i2c_slave_rx.bin`, `master.elf`, and `master.bin`.

## Hardware procedure

1. Connect master-board I2C2 SCL/SDA to slave-board I2C0 SCL/SDA,
   respectively, and connect ground between the boards. Use appropriate
   pull-ups and compatible I/O voltages.
2. Configure a 50 MHz I2C APB clock on both boards. Configure UART12/BMC-UART
   clocks, pinmux, baud rate, and line format for the shared console runtime.
3. Load `i2c_slave_rx.bin` into the slave board's SRAM at address zero and
   start through its vector table. Wait for `SLAVE READY addr=0x42`.
4. Load and start `master.bin` on the other board in the same way.

The slave initializes I2C0 pinmux; the master initializes I2C2 pinmux.
Each image resets/enables the shared I2C block on its board.
No other I2C bus may be active. The test uses Standard speed and the 32-byte
hardware buffer, with SMBus timeout disabled.

The master writes `DE AD BE EF` to seven-bit address `0x42`. Alternatively,
an external master can perform this single write after the slave is ready.
The slave expects `84 DE AD BE EF`: the driver's save-address setting
prepends the write address byte. It checks the reported and drained lengths,
payload contents, an empty receive latch after draining, and slave disable.

Both images print `TEST_RESULT:PASS` or `TEST_RESULT:FAIL`. Master PASS only
confirms its write succeeded; slave PASS confirms receive validation.
The slave waits indefinitely for the external write, matching the reference
test. Reset/reload both images before repeating.

Building does not flash or execute the images. Actual transfers still require
hardware validation of the AST1080 driver's inherited buffer/status bit
definitions.
