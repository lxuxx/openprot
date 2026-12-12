# AST1080 I2C slave polling test

The I2C4 slave at 7-bit address `0x42` polls for one write, reads and
prints the received bytes, then disables slave mode. Set `I2C4_MODE`
in `target.rs` to `BufferMode` or `DmaMode`. The default is DMA.

Build from the repository root:

    bazelisk build --platforms=//target/ast10x0 //target/ast10x0/tests/peripherals/i2c_ast1080/i2c_slave_polling:i2c_slave_polling

The package directory under `bazel-bin` contains `i2c_slave_polling.bin`
and `i2c_slave_polling.elf`.

1. Connect the AST1080 I2C4 SCL, SDA, and ground to an external I2C master.
   Use compatible I/O voltages and pull-ups. Set the AST1080 I2C APB clock to 50 MHz.
2. Load and start the slave image in SRAM at address zero. Wait for
   `SLAVE READY addr=0x42` and the register dump to finish.
3. Send one write to `0x42` from the external master.

Compare the master and slave logs to verify the received data. The slave
prints `TEST_RESULT:PASS` after the receive and disable steps succeed.
