# AXON

Production-grade 64-bit operating system, written from scratch.

Architecture spec: see [`OS_ARCHITECTURE.md`](./OS_ARCHITECTURE.md) (15 parts,
roadmap M0..M12).

## Status

- **M0** (toolchain + workspace skeleton): ✅
- **M1** (boot to UART on x86_64): ✅
- **M2..** in progress.

## Build

Requires Rust nightly (pinned in `rust-toolchain.toml`) and, for `xtask qemu`,
a QEMU install with `qemu-system-x86_64` on `PATH` (or pointed to by
`QEMU_SYSTEM_X86_64`).

```sh
# build
cargo xtask build --release

# boot in QEMU, serial -> stdout
cargo xtask qemu --release

# debug with GDB on :1234
cargo xtask qemu --gdb
```

Expected output:

```
===============================================
 AXON kernel — codename: AXON
 milestone: M1 (boot to UART)
 arch: x86_64  build: 0.0.1
===============================================
kernel_main reached. halting.
```

## Layout

```
.
├── OS_ARCHITECTURE.md      master architecture specification
├── kernel/                 kernel crate (lib + bin)
│   ├── src/
│   │   ├── arch/x86_64/    boot stub, port I/O, halt
│   │   ├── drivers/uart.rs early COM1 console
│   │   ├── panic.rs
│   │   ├── lib.rs          kernel_main
│   │   └── main.rs         #[panic_handler] shim
│   └── linker-x86_64.ld
├── targets/x86_64-axon.json   custom rustc target
├── xtask/                   build & qemu orchestrator
└── .github/workflows/ci.yml CI: build + boot smoke test
```

## License

Apache-2.0 OR MIT, at your option.
