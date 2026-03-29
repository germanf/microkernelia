#![allow(dead_code)]

use core::ffi::c_void;

// Minimal Limine protocol definitions (subset of limine-protocol/include/limine.h)

const LIMINE_COMMON_MAGIC: (u64, u64) = (0xc7b1dd30df4c8b88, 0x0a82e883a194f07b);

const fn id(a: u64, b: u64) -> [u64; 4] {
    [LIMINE_COMMON_MAGIC.0, LIMINE_COMMON_MAGIC.1, a, b]
}

const LIMINE_REQUESTS_START_MARKER: [u64; 4] = [
    0xf6b8f4b39de7d1ae,
    0xfab91a6940fcb9cf,
    0x785c6ed015d3e316,
    0x181e920a7852b9d9,
];

const LIMINE_REQUESTS_END_MARKER: [u64; 2] = [0xadc0e0531bb10d03, 0x9572709f31764c62];

const LIMINE_BASE_REVISION: [u64; 3] = [0xf9562b2d5c95a6c8, 0x6a7b384944536bdc, 4];

const LIMINE_ENTRY_POINT_REQUEST_ID: [u64; 4] = id(0x13d86c035a1cd3e1, 0x2b0caa89d8f3026a);
const LIMINE_STACK_SIZE_REQUEST_ID: [u64; 4] = id(0x224ef0460a8e8926, 0xe1cb0fc25f46ea3d);
const LIMINE_HHDM_REQUEST_ID: [u64; 4] = id(0x48dcf1cb8ad2b852, 0x63984e959a98244b);

#[repr(C)]
pub struct LimineEntryPointResponse {
    pub revision: u64,
}

#[repr(C)]
pub struct LimineEntryPointRequest {
    pub id: [u64; 4],
    pub revision: u64,
    pub response: *const LimineEntryPointResponse,
    pub entry: extern "C" fn() -> !,
}

unsafe impl Sync for LimineEntryPointRequest {}

#[repr(C)]
pub struct LimineStackSizeResponse {
    pub revision: u64,
}

#[repr(C)]
pub struct LimineStackSizeRequest {
    pub id: [u64; 4],
    pub revision: u64,
    pub response: *const LimineStackSizeResponse,
    pub stack_size: u64,
}

unsafe impl Sync for LimineStackSizeRequest {}

#[repr(C)]
pub struct LimineHhdmResponse {
    pub revision: u64,
    pub offset: u64,
}

#[repr(C)]
pub struct LimineHhdmRequest {
    pub id: [u64; 4],
    pub revision: u64,
    pub response: *const LimineHhdmResponse,
}

unsafe impl Sync for LimineHhdmRequest {}

// --- Request markers ---

#[used]
#[link_section = ".limine_requests_start_marker"]
static LIMINE_START_MARKER: [u64; 4] = LIMINE_REQUESTS_START_MARKER;

#[used]
#[link_section = ".limine_requests_end_marker"]
static LIMINE_END_MARKER: [u64; 2] = LIMINE_REQUESTS_END_MARKER;

// Base revision must be present for Limine protocol.
#[used]
#[link_section = ".limine_requests"]
static LIMINE_BASE_REV: [u64; 3] = LIMINE_BASE_REVISION;

extern "C" {
    fn _start() -> !;
}

extern "C" fn limine_entry() -> ! {
    // Earliest Limine handoff breadcrumb.
    unsafe {
        core::arch::asm!(
            "out dx, al",
            in("dx") 0xE9u16,
            in("al") b'L',
            options(nomem, nostack, preserves_flags)
        );
        core::arch::asm!(
            "out dx, al",
            in("dx") 0x3F8u16,
            in("al") b'L',
            options(nomem, nostack, preserves_flags)
        );
    }
    // SAFETY: Limine transfers control to our entry point.
    unsafe { _start() }
}

#[used]
#[link_section = ".limine_requests"]
static LIMINE_ENTRY_REQ: LimineEntryPointRequest = LimineEntryPointRequest {
    id: LIMINE_ENTRY_POINT_REQUEST_ID,
    revision: 0,
    response: core::ptr::null(),
    entry: limine_entry,
};

#[used]
#[link_section = ".limine_requests"]
static LIMINE_STACK_REQ: LimineStackSizeRequest = LimineStackSizeRequest {
    id: LIMINE_STACK_SIZE_REQUEST_ID,
    revision: 0,
    response: core::ptr::null(),
    // Keep it modest; Limine will allocate/provide the stack.
    stack_size: 0x10000,
};

#[used]
#[link_section = ".limine_requests"]
static LIMINE_HHDM_REQ: LimineHhdmRequest = LimineHhdmRequest {
    id: LIMINE_HHDM_REQUEST_ID,
    revision: 0,
    response: core::ptr::null(),
};

pub fn is_limine_boot() -> bool {
    // If Limine processed our requests it will set response pointers.
    !LIMINE_HHDM_REQ.response.is_null()
}

pub fn hhdm_offset() -> Option<u64> {
    let resp = LIMINE_HHDM_REQ.response;
    if resp.is_null() {
        return None;
    }
    // SAFETY: The bootloader sets this pointer before transferring control.
    let offset = unsafe { (*resp).offset };
    if offset == 0 {
        None
    } else {
        Some(offset)
    }
}

pub fn phys_to_virt(phys: usize) -> *mut c_void {
    match hhdm_offset() {
        Some(off) => (phys.wrapping_add(off as usize)) as *mut c_void,
        None => phys as *mut c_void,
    }
}
