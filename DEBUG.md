## QEMU Debugging: Kernel Bring-up & Monitor Validation

### 1. Launch QEMU with Monitor Socket

```sh
qemu-system-x86_64 \
  -m 512M \
  -cdrom image/microkernelia.iso \
  -no-reboot \
  -no-shutdown \
  -monitor unix:/tmp/qemu-monitor.sock,server,nowait
```

### 2. Connect to the QEMU Monitor (in another terminal)

```sh
nc -U /tmp/qemu-monitor.sock
```

### 3. Inspect CPU State and Paging

At the `(qemu)` prompt, run:

```text
info registers
```

**Checklist:**
- `RIP` should be in the higher half (e.g., `0xFFFFFFFF...`)
- `CR0` must have the PG (paging) bit set (bit 31, value should include `0x80000000`)
- `CR3` should be nonzero and plausible (points to a valid page table)

### 4. Check for Legacy Boot Code (0x7C00)

```text
x/4i 0x7c00
```

**Expected:**
- No code should be executing at `0x7C00` (RIP should not be there)
- Output may say "Asm output not supported" or show NOPs/invalid code—this is correct as long as RIP is not at `0x7C00`.

### 5. Additional Tips
- Use `help` in the QEMU monitor for more commands.
- To quit QEMU: type `quit` in the monitor or use `Ctrl+C` in the QEMU terminal.

---
This procedure validates that the kernel is running in the higher half, paging is enabled, and no legacy boot code is executing. Use this as part of the bring-up and baseline validation process.