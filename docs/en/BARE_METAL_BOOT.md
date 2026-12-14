# Bare-metal boot guide

This guide describes how to build the Limine ISO and test it with QEMU or bootable media.

## Current support

- Primary bootloader: Limine
- Boot protocol: Limine entry point
- Tested in this repository: BIOS boot through QEMU
- Legacy BIOS: supported through the ISO boot path
- UEFI: planned, but not yet guaranteed by the current build

Do not assume that an ISO is a complete EFI image. The current `image-iso` task builds a Limine BIOS/ISO image.

## Prerequisites

Install these tools on Linux or WSL:

```sh
rustup toolchain install nightly
rustup default nightly
rustup target add x86_64-unknown-none
cargo install cargo-make
```

Required host tools:

- Rust nightly and the `x86_64-unknown-none` target
- LLVM/Clang/LLD, especially `ld.lld`
- GNU Make and a C build toolchain
- `xorriso`
- Limine source code in `limine/`
- QEMU for validation

On Debian or Ubuntu, the host tools can be installed with:

```sh
sudo apt update
sudo apt install -y build-essential clang lld xorriso qemu-system-x86
```

Package names can vary by distribution.

## Build the ISO

From the repository root:

```sh
cargo make link-elf
cargo make image-iso
```

`image-iso` creates:

- `target/kernel.elf`
- `image/microkernelia.iso`
- Temporary ISO content in `image/iso_root/`

To build and start the kernel in QEMU:

```sh
cargo make qemu
```

The QEMU task boots the ISO in BIOS mode. Serial output and the x86 debug console share the terminal.

## Boot from USB

Write the ISO to a USB device after identifying its disk name:

```sh
lsblk
sudo umount /dev/sdX1 2>/dev/null || true
sudo dd if=image/microkernelia.iso of=/dev/sdX bs=4M conv=fsync status=progress
sudo eject /dev/sdX
```

Replace `/dev/sdX` with the actual USB disk, not a partition such as `/dev/sdX1`. The ISO must be written directly to the disk.

On Windows, tools such as Rufus or balenaEtcher can write the ISO to USB. Verify the target drive before writing.

## Real-hardware boot procedure

1. Insert the USB drive.
2. Open the firmware boot menu.
3. Select the USB device in legacy/BIOS CSM mode if firmware offers that mode.
4. Use the highest available serial console baud rate expected by the kernel: `115200`.
5. Confirm the boot entry names:
   - `MicrokernelIA`
   - `Limine`

UEFI-only firmware is not covered as a confirmed boot path until UEFI image generation and validation are implemented.

## Serial console

Connect a UART/USB-serial adapter to the selected COM port:

- COM1 address: `0x3F8`
- Baud: `115200`
- Data bits: `8`
- Parity: none
- Stop bits: `1`
- Flow control: none

Example Linux connection:

```sh
screen /dev/ttyUSB0 115200
```

Exit `screen` with `Ctrl-A`, then `K`.

## QEMU validation

BIOS ISO validation:

```sh
qemu-system-x86_64 \
  -m 512M \
  -cdrom image/microkernelia.iso \
  -boot d \
  -serial stdio \
  -display none \
  -no-reboot \
  -no-shutdown
```

With QEMU, confirm that:

- Limine displays the `MicrokernelIA` entry.
- The kernel prints its boot banner or serial output.
- The serial stream is readable at `115200`.
- The process does not triple-fault or reboot unexpectedly.

For CPU, register, and paging checks, see [DEBUG.md](../../DEBUG.md).

## Troubleshooting

- `limine` source or binary missing: the ISO task bootstraps Limine locally when the source directory is available.
- `ld.lld: command not found`: install LLVM/LLD and ensure `ld.lld` is in `PATH`.
- `xorriso: command not found`: install the `xorriso` package.
- The USB device is not visible: check firmware USB boot settings and legacy/CSM support.
- The kernel does not start: compare serial output with QEMU, verify the Limine entry, and confirm `target/kernel.elf` exists.

## Related issue

- [germanf/microkernelia#28 — Documentation for bare-metal boot](https://github.com/germanf/microkernelia/issues/28)
