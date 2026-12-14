#![no_std]

mod log_helpers;

extern "Rust" {
    fn alloc_frame();
}

#[repr(C, align(16))]
pub struct VirtqDesc {
    pub addr: u64,
    pub len: u32,
    pub flags: u16,
    pub next: u16,
}

#[repr(C)]
pub struct VirtqAvail {
    pub flags: u16,
    pub idx: u16,
    pub ring: [u16; 0], // tamaño dinámico
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct VirtqUsedElem {
    pub id: u32,
    pub len: u32,
}

#[repr(C)]
pub struct VirtqUsed {
    pub flags: u16,
    pub idx: u16,
    pub ring: [VirtqUsedElem; 0], // dinámico
}

#[cfg(feature = "virtio-log")]
#[derive(Debug, Clone, Copy)]
pub enum LogEntry {
    FsReadNotified { requested: usize, path: LogPath },
    FsReadDone { done: usize, path: LogPath },
    VsockTx { len: usize },
    VsockRx { len: usize },
}

#[cfg(feature = "virtio-log")]
#[derive(Debug, Clone, Copy)]
pub struct LogPath {
    pub buf: [u8; 64],
    pub len: usize,
}

#[cfg(feature = "virtio-log")]
impl LogPath {
    pub fn from_str(s: &str) -> Self {
        let bytes = s.as_bytes();
        let mut buf = [0u8; 64];
        let len = bytes.len().min(63);
        buf[..len].copy_from_slice(&bytes[..len]);
        Self { buf, len }
    }
}

#[cfg(feature = "virtio-log")]
impl core::fmt::Display for LogPath {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let s = core::str::from_utf8(&self.buf[..self.len]).unwrap_or("");
        write!(f, "{}", s)
    }
}

#[cfg(feature = "virtio-log")]
const LOG_BUFFER_SIZE: usize = 256;
#[cfg(feature = "virtio-log")]
static mut LOG_BUFFER: [Option<LogEntry>; LOG_BUFFER_SIZE] = [None; LOG_BUFFER_SIZE];
#[cfg(feature = "virtio-log")]
static mut LOG_HEAD: usize = 0;
#[cfg(feature = "virtio-log")]
static mut LOG_TAIL: usize = 0;

#[cfg(feature = "virtio-log")]
pub fn log_enqueue(entry: LogEntry) {
    unsafe {
        LOG_BUFFER[LOG_HEAD] = Some(entry);
        LOG_HEAD = (LOG_HEAD + 1) % LOG_BUFFER_SIZE;
        if LOG_HEAD == LOG_TAIL {
            LOG_TAIL = (LOG_TAIL + 1) % LOG_BUFFER_SIZE;
        }
    }
}

#[cfg(not(feature = "virtio-log"))]
pub fn log_enqueue<T>(_entry: T) {}

#[cfg(feature = "virtio-log")]
pub fn log_flush() {
    unsafe {
        while LOG_TAIL != LOG_HEAD {
            if let Some(entry) = LOG_BUFFER[LOG_TAIL].take() {
                match entry {
                    LogEntry::FsReadNotified { requested, path } => {
                        serial_println!("[virtio-fs] Lectura notificada de {} bytes de {}", requested, path);
                    }
                    LogEntry::FsReadDone { done, path } => {
                        serial_println!("[virtio-fs] Lectura completada de {} bytes de {}", done, path);
                    }
                    LogEntry::VsockTx { len } => {
                        serial_println!("[virtio-vsock] TX notificado: {} bytes", len);
                    }
                    LogEntry::VsockRx { len } => {
                        serial_println!("[virtio-vsock] RX consumido: {} bytes", len);
                    }
                }
            }
            LOG_TAIL = (LOG_TAIL + 1) % LOG_BUFFER_SIZE;
        }
    }
}

#[cfg(not(feature = "virtio-log"))]
pub fn log_flush() {}

// Manejador de pánico SOLO si somos crate raíz y target bare-metal (nunca si feature kernel)
#[cfg(all(
    not(feature = "kernel"),
    not(test),
    not(doctest),
    target_os = "none"
))]
#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    loop {}
}

pub mod pci {
    use crate::alloc_frame;
    use core::arch::asm;

    const PCI_CONFIG_ADDRESS: u16 = 0xCF8;
    const PCI_CONFIG_DATA: u16 = 0xCFC;
    const PCI_VENDOR_INVALID: u16 = 0xFFFF;
    const PCI_VIRTIO_VENDOR: u16 = 0x1AF4;
    const PCI_BUS_COUNT: u16 = 256;
    const PCI_SLOTS_PER_BUS: u16 = 32;

    #[derive(Debug, Clone, Copy)]
    pub struct VirtioDevice {
        pub bus: u8,
        pub slot: u8,
        pub func: u8,
        pub device_id: u16,
        pub bar0: u32,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct PciDevice {
        pub bus: u8,
        pub slot: u8,
        pub function: u8,
        pub vendor_id: u16,
        pub device_id: u16,
        pub class_code: u8,
        pub subclass: u8,
        pub programming_interface: u8,
        pub revision_id: u8,
        pub header_type: u8,
        pub bars: [u32; 6],
    }

    pub struct Devices {
        slot_index: u16,
        next_function: u8,
        function_count: u8,
    }

    impl Devices {
        const fn new() -> Self {
            Self {
                slot_index: 0,
                next_function: 0,
                function_count: 0,
            }
        }

        fn advance_slot(&mut self) {
            self.slot_index += 1;
            self.next_function = 0;
            self.function_count = 0;
        }
    }

    impl Iterator for Devices {
        type Item = PciDevice;

        fn next(&mut self) -> Option<Self::Item> {
            while self.slot_index < PCI_BUS_COUNT * PCI_SLOTS_PER_BUS {
                let bus = (self.slot_index / PCI_SLOTS_PER_BUS) as u8;
                let slot = (self.slot_index % PCI_SLOTS_PER_BUS) as u8;

                if self.next_function == 0 {
                    if let Some(device) = read_device(bus, slot, 0) {
                        self.function_count = function_count(device.header_type);
                        self.next_function = 1;
                        return Some(device);
                    }
                    self.advance_slot();
                    continue;
                }

                if self.next_function < self.function_count {
                    let function = self.next_function;
                    self.next_function += 1;
                    if let Some(device) = read_device(bus, slot, function) {
                        return Some(device);
                    }
                    continue;
                }

                self.advance_slot();
            }

            None
        }
    }

    /// Returns an iterator over all present PCI functions on buses 0 through 255.
    ///
    /// Uses PCI Configuration Mechanism #1 (ports 0xCF8/0xCFC), which exposes
    /// the conventional 256-byte configuration header.
    pub fn devices() -> Devices {
        Devices::new()
    }

    pub fn read_config(bus: u8, slot: u8, func: u8, offset: u8) -> u32 {
        let address = config_address(bus, slot, func, offset);
        unsafe {
            asm!(
                "out dx, eax",
                in("dx") PCI_CONFIG_ADDRESS,
                in("eax") address,
                options(nomem, nostack, preserves_flags)
            );
            let value: u32;
            asm!(
                "in eax, dx",
                in("dx") PCI_CONFIG_DATA,
                out("eax") value,
                options(nomem, nostack, preserves_flags)
            );
            value
        }
    }

    pub fn write_config(bus: u8, slot: u8, func: u8, offset: u8, value: u32) {
        let address = config_address(bus, slot, func, offset);
        unsafe {
            asm!(
                "out dx, eax",
                in("dx") PCI_CONFIG_ADDRESS,
                in("eax") address,
                options(nomem, nostack, preserves_flags)
            );
            asm!(
                "out dx, eax",
                in("dx") PCI_CONFIG_DATA,
                in("eax") value,
                options(nomem, nostack, preserves_flags)
            );
        }
    }

    fn config_address(bus: u8, slot: u8, func: u8, offset: u8) -> u32 {
        (1 << 31)
            | ((bus as u32) << 16)
            | ((slot as u32) << 11)
            | ((func as u32) << 8)
            | ((offset as u32) & 0xFC)
    }

    fn function_count(header_type: u8) -> u8 {
        if header_type & 0x80 != 0 {
            8
        } else {
            1
        }
    }

    fn decode_device(
        bus: u8,
        slot: u8,
        function: u8,
        identity: u32,
        class_revision: u32,
        header_type: u8,
        bars: [u32; 6],
    ) -> Option<PciDevice> {
        let vendor_id = identity as u16;
        if vendor_id == 0 || vendor_id == PCI_VENDOR_INVALID {
            return None;
        }

        Some(PciDevice {
            bus,
            slot,
            function,
            vendor_id,
            device_id: (identity >> 16) as u16,
            class_code: (class_revision >> 24) as u8,
            subclass: (class_revision >> 16) as u8,
            programming_interface: (class_revision >> 8) as u8,
            revision_id: class_revision as u8,
            header_type,
            bars,
        })
    }

    fn read_device(bus: u8, slot: u8, function: u8) -> Option<PciDevice> {
        let identity = read_config(bus, slot, function, 0);
        let vendor_id = identity as u16;
        if vendor_id == 0 || vendor_id == PCI_VENDOR_INVALID {
            return None;
        }

        let header = read_config(bus, slot, function, 0x0C);
        let class_revision = read_config(bus, slot, function, 0x08);
        let header_type = (header >> 16) as u8;
        let mut bars = [0; 6];
        for (index, bar) in bars.iter_mut().enumerate() {
            *bar = read_config(bus, slot, function, 0x10 + index as u8 * 4);
        }

        decode_device(
            bus,
            slot,
            function,
            identity,
            class_revision,
            header_type,
            bars,
        )
    }

    pub fn find_virtio_devices_full() -> [Option<VirtioDevice>; 8] {
        let mut found: [Option<VirtioDevice>; 8] = [None; 8];
        let mut idx = 0;

        for device in devices() {
            if device.vendor_id == PCI_VIRTIO_VENDOR && idx < found.len() {
                found[idx] = Some(VirtioDevice {
                    bus: device.bus,
                    slot: device.slot,
                    func: device.function,
                    device_id: device.device_id,
                    bar0: device.bars[0],
                });
                idx += 1;
            }
        }
        found
    }

    pub fn enable_bus_master(bus: u8, slot: u8) {
        enable_function_bus_master(bus, slot, 0);
    }

    pub fn enable_function_bus_master(bus: u8, slot: u8, function: u8) {
        let command = bus_master_command(read_config(bus, slot, function, 4));
        write_config(bus, slot, function, 4, command);
    }

    fn bus_master_command(command_status: u32) -> u32 {
        ((command_status as u16) | 0x4) as u32
    }

    pub fn map_bar0_phys_to_virt(bar0_phys: u32, size: usize) -> *mut u8 {
        let start = bar0_phys as usize & !(2 * 1024 * 1024 - 1);
        let end = (bar0_phys as usize + size + 2 * 1024 * 1024 - 1) & !(2 * 1024 * 1024 - 1);
        let mut addr = start;
        while addr < end {
            unsafe { alloc_frame(); }
            addr += 2 * 1024 * 1024;
        }
        extern "Rust" { fn map_phys_to_virt(phys: usize, size: usize) -> *mut u8; }
        unsafe { map_phys_to_virt(bar0_phys as usize, size) }
    }

    #[cfg(test)]
    mod tests {
        use super::{bus_master_command, config_address, decode_device, function_count};

        #[test]
        fn builds_configuration_address_for_bus_slot_function_and_register() {
            assert_eq!(config_address(2, 3, 4, 0x14), 0x8002_1C14);
        }

        #[test]
        fn identifies_single_and_multifunction_devices() {
            assert_eq!(function_count(0x00), 1);
            assert_eq!(function_count(0x80), 8);
        }

        #[test]
        fn enables_bus_master_without_writing_status_bits() {
            assert_eq!(bus_master_command(0xA5A5_0002), 0x0000_0006);
        }

        #[test]
        fn decodes_device_identity_class_and_bars() {
            let device = decode_device(
                2,
                3,
                4,
                0x5678_1234,
                0x0106_0102,
                0x80,
                [1, 2, 3, 4, 5, 6],
            )
            .unwrap();

            assert_eq!(device.vendor_id, 0x1234);
            assert_eq!(device.device_id, 0x5678);
            assert_eq!(device.class_code, 0x01);
            assert_eq!(device.subclass, 0x06);
            assert_eq!(device.programming_interface, 0x01);
            assert_eq!(device.revision_id, 0x02);
            assert_eq!(device.header_type, 0x80);
            assert_eq!(device.bars, [1, 2, 3, 4, 5, 6]);
        }

        #[test]
        fn rejects_absent_pci_functions() {
            assert!(decode_device(0, 0, 0, 0x1234_FFFF, 0, 0, [0; 6]).is_none());
            assert!(decode_device(0, 0, 0, 0x1234_0000, 0, 0, [0; 6]).is_none());
        }
    }
}

pub mod virtqueue {
    use super::{VirtqDesc, VirtqAvail, VirtqUsed, VirtqUsedElem};

    pub struct VirtQueue {
        pub desc: *mut VirtqDesc,
        pub avail: *mut VirtqAvail,
        pub used: *mut VirtqUsed,
        pub size: u16,
    }

    pub fn setup_virtqueue(_dev: &super::pci::VirtioDevice, _queue_idx: u16, queue_size: u16) -> VirtQueue {
        extern "Rust" {
            fn alloc_aligned(size: usize, align: usize) -> *mut u8;
        }
        
        let desc_ptr = unsafe { 
            alloc_aligned(core::mem::size_of::<VirtqDesc>() * queue_size as usize, 16) 
        } as *mut VirtqDesc;
        
        let avail_size = core::mem::size_of::<VirtqAvail>() + (queue_size as usize) * core::mem::size_of::<u16>();
        let avail_ptr = unsafe { alloc_aligned(avail_size, 2) } as *mut VirtqAvail;
        
        let used_size = core::mem::size_of::<VirtqUsed>() + (queue_size as usize) * core::mem::size_of::<VirtqUsedElem>();
        let used_ptr = unsafe { alloc_aligned(used_size, 4) } as *mut VirtqUsed;
        
        VirtQueue {
            desc: desc_ptr,
            avail: avail_ptr,
            used: used_ptr,
            size: queue_size,
        }
    }
}

pub mod vsock {
    #[cfg(feature = "virtio-log")]
    use super::{LogEntry, log_enqueue};
    use super::virtqueue::VirtQueue;
    use core::ptr::write_volatile;
    use super::pci::map_bar0_phys_to_virt;

    static mut VSOCK_TX: Option<VirtQueue> = None;
    static mut VSOCK_RX: Option<VirtQueue> = None;
    static mut VSOCK_BAR0: Option<*mut u8> = None;

    pub fn init() {
        let mut _found_vsock = false;
        let mut _log_needed = false;
        let devs = super::pci::find_virtio_devices_full();
        for dev in devs.iter().flatten() {
            let is_vsock = dev.device_id == 0x1040 || dev.device_id == 0x105A;
            if is_vsock {
                super::pci::enable_function_bus_master(dev.bus, dev.slot, dev.func);
                let bar0_virt = map_bar0_phys_to_virt(dev.bar0 & 0xFFFF_FFF0, 0x1000);
                let tx = super::virtqueue::setup_virtqueue(dev, 0, 256);
                let rx = super::virtqueue::setup_virtqueue(dev, 1, 256);
                unsafe {
                    VSOCK_TX = Some(tx);
                    VSOCK_RX = Some(rx);
                    VSOCK_BAR0 = Some(bar0_virt);
                }
                _found_vsock = true;
                _log_needed = true;
            }
        }
    }

    pub fn send(data: &[u8]) -> bool {
        let len = data.len();
        let result = unsafe {
            // Acceso directo a static mut, documentado para Rust 2024
            if let (Some(ref mut tx), Some(bar0)) = (VSOCK_TX.as_mut(), VSOCK_BAR0.as_mut()) {
                {
                    let desc = &mut *tx.desc;
                    desc.addr = data.as_ptr() as u64;
                    desc.len = len as u32;
                    desc.flags = 0;
                    desc.next = 0;
                    let avail = &mut *tx.avail;
                    let idx = avail.idx as usize % tx.size as usize;
                    let ring = avail.ring.as_mut_ptr();
                    *ring.add(idx) = 0;
                    avail.idx = avail.idx.wrapping_add(1);
                    let notify_reg = bar0.add(0x50) as *mut u32;
                    write_volatile(notify_reg, 1);
                }
                true
            } else {
                false
            }
        };
        #[cfg(feature = "virtio-log")]
        if result {
            log_enqueue(LogEntry::VsockTx { len });
        }
        result
    }

    pub fn recv(buf: &mut [u8]) -> Option<usize> {
        let mut result = None;
        let mut _len_to_log = None;
        unsafe {
            if let Some(ref mut rx) = VSOCK_RX {
                let used = &mut *rx.used;
                if used.idx > 0 {
                    let desc = &*rx.desc;
                    let len = desc.len as usize;
                    if len <= buf.len() {
                        let src = desc.addr as *const u8;
                        for i in 0..len {
                            buf[i] = *src.add(i);
                        }
                        used.idx -= 1;
                        _len_to_log = Some(len);
                        result = Some(len);
                    }
                }
            }
        }
        #[cfg(feature = "virtio-log")]
        if let Some(len) = _len_to_log {
            log_enqueue(LogEntry::VsockRx { len });
        }
        result
    }
}

pub mod fs {
    #[cfg(feature = "virtio-log")]
    use super::{LogEntry, LogPath, log_enqueue};
    use core::ptr::write_volatile;
    use super::pci::map_bar0_phys_to_virt;
    use core::mem;
    use super::{VirtqAvail, VirtqDesc, VirtqUsed, VirtqUsedElem};

    pub struct VirtQueue {
        pub desc: *mut VirtqDesc,
        pub avail: *mut VirtqAvail,
        pub used: *mut VirtqUsed,
        pub size: u16,
    }

    pub fn setup_virtqueue(_dev: &super::pci::VirtioDevice, _queue_idx: u16, queue_size: u16) -> VirtQueue {
        extern "Rust" {
            fn alloc_aligned(size: usize, align: usize) -> *mut u8;
        }
        
        let desc_ptr = unsafe {
            alloc_aligned(mem::size_of::<VirtqDesc>() * (queue_size as usize), 16)
        } as *mut VirtqDesc;
        
        let avail_size = mem::size_of::<VirtqAvail>() + (queue_size as usize) * mem::size_of::<u16>();
        let avail_ptr = unsafe { alloc_aligned(avail_size, 2) } as *mut VirtqAvail;
        
        let used_size = mem::size_of::<VirtqUsed>() + (queue_size as usize) * mem::size_of::<VirtqUsedElem>();
        let used_ptr = unsafe { alloc_aligned(used_size, 4) } as *mut VirtqUsed;
        
        let vq = VirtQueue {
            desc: desc_ptr,
            avail: avail_ptr,
            used: used_ptr,
            size: queue_size,
        };
        
        vq
    }

    pub fn init() {
        let mut _found_fs = false;
        let mut _log_needed = false;
        let devs = super::pci::find_virtio_devices_full();
        for dev in devs.iter().flatten() {
            if dev.device_id == 0x1049 {
                super::pci::enable_function_bus_master(dev.bus, dev.slot, dev.func);
                let _vq = setup_virtqueue(dev, 0, 256);
                _found_fs = true;
                _log_needed = true;
            }
        }
    }

    #[cfg(feature = "virtio-log")]
    pub fn read_file(path: &str, buf: &mut [u8]) -> Option<usize> {
        let mut result = None;
        let mut log_data: Option<(usize, LogPath, usize)> = None;
        unsafe {
            let devs = super::pci::find_virtio_devices_full();
            for dev in devs.iter().flatten() {
                if dev.device_id == 0x1049 {
                    let vq = setup_virtqueue(dev, 0, 256);
                    let desc = &mut *vq.desc;
                    desc.addr = buf.as_mut_ptr() as u64;
                    desc.len = buf.len() as u32;
                    desc.flags = 0;
                    desc.next = 0;
                    let avail = &mut *vq.avail;
                    let idx = avail.idx as usize % vq.size as usize;
                    let ring = avail.ring.as_mut_ptr();
                    *ring.add(idx) = 0;
                    avail.idx = avail.idx.wrapping_add(1);
                    let bar0_virt = map_bar0_phys_to_virt(dev.bar0 & 0xFFFF_FFF0, 0x1000);
                    let notify_reg = bar0_virt.add(0x50) as *mut u32;
                    write_volatile(notify_reg, 1);
                    let used = &mut *vq.used;
                    let mut wait = 0;
                    while used.idx == 0 && wait < 1000000 {
                        wait += 1;
                    }
                    if used.idx > 0 {
                        let len = desc.len as usize;
                        log_data = Some((buf.len(), LogPath::from_str(path), len));
                        result = Some(len);
                    }
                }
            }
        }
        if let Some((log_len, log_path, log_done)) = log_data {
            log_enqueue(LogEntry::FsReadNotified { requested: log_len, path: log_path });
            log_enqueue(LogEntry::FsReadDone { done: log_done, path: log_path });
        }
        result
    }

    #[cfg(not(feature = "virtio-log"))]
    pub fn read_file(_path: &str, buf: &mut [u8]) -> Option<usize> {
        let mut result = None;
        unsafe {
            let devs = super::pci::find_virtio_devices_full();
            for dev in devs.iter().flatten() {
                if dev.device_id == 0x1049 {
                    let vq = setup_virtqueue(dev, 0, 256);
                    let desc = &mut *vq.desc;
                    desc.addr = buf.as_mut_ptr() as u64;
                    desc.len = buf.len() as u32;
                    desc.flags = 0;
                    desc.next = 0;
                    let avail = &mut *vq.avail;
                    let idx = avail.idx as usize % vq.size as usize;
                    let ring = avail.ring.as_mut_ptr();
                    *ring.add(idx) = 0;
                    avail.idx = avail.idx.wrapping_add(1);
                    let bar0_virt = map_bar0_phys_to_virt(dev.bar0 & 0xFFFF_FFF0, 0x1000);
                    let notify_reg = bar0_virt.add(0x50) as *mut u32;
                    write_volatile(notify_reg, 1);
                    let used = &mut *vq.used;
                    let mut wait = 0;
                    while used.idx == 0 && wait < 1000000 {
                        wait += 1;
                    }
                    if used.idx > 0 {
                        let len = desc.len as usize;
                        result = Some(len);
                    }
                }
            }
        }
        result
    }
}
