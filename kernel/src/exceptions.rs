use core::arch::global_asm;
use core::mem::MaybeUninit;
use x86_64::instructions::segmentation::{Segment, CS, DS, ES, SS};
use x86_64::instructions::tables::load_tss;
use x86_64::structures::gdt::{Descriptor, GlobalDescriptorTable};
use x86_64::structures::idt::InterruptDescriptorTable;
use x86_64::structures::tss::TaskStateSegment;
use x86_64::VirtAddr;

#[repr(C)]
struct ExceptionContext {
    r15: u64,
    r14: u64,
    r13: u64,
    r12: u64,
    r11: u64,
    r10: u64,
    r9: u64,
    r8: u64,
    rbp: u64,
    rdi: u64,
    rsi: u64,
    rdx: u64,
    rcx: u64,
    rbx: u64,
    rax: u64,
    vector: u64,
    error_code: u64,
    instruction_pointer: u64,
    code_segment: u64,
    flags: u64,
}

static mut IDT: InterruptDescriptorTable = InterruptDescriptorTable::new();
static mut TSS: TaskStateSegment = TaskStateSegment::new();
static mut GDT: MaybeUninit<GlobalDescriptorTable> = MaybeUninit::uninit();

const DOUBLE_FAULT_IST_INDEX: u16 = 0;
const DOUBLE_FAULT_STACK_SIZE: usize = 16 * 1024;

#[repr(align(16))]
struct ExceptionStack([u8; DOUBLE_FAULT_STACK_SIZE]);

static mut DOUBLE_FAULT_STACK: ExceptionStack = ExceptionStack([0; DOUBLE_FAULT_STACK_SIZE]);

// Normalize CPU error-code exceptions and non-error-code exceptions to one frame layout.
global_asm!(
    r#"
    .macro EXCEPTION_NO_ERROR name, vector
    .global \name
\name:
        push 0
        push \vector
        jmp exception_common
    .endm

    .macro EXCEPTION_WITH_ERROR name, vector
    .global \name
\name:
        push \vector
        jmp exception_common
    .endm

    EXCEPTION_NO_ERROR exception_stub_0, 0
    EXCEPTION_NO_ERROR exception_stub_1, 1
    EXCEPTION_NO_ERROR exception_stub_2, 2
    EXCEPTION_NO_ERROR exception_stub_3, 3
    EXCEPTION_NO_ERROR exception_stub_4, 4
    EXCEPTION_NO_ERROR exception_stub_5, 5
    EXCEPTION_NO_ERROR exception_stub_6, 6
    EXCEPTION_NO_ERROR exception_stub_7, 7
    EXCEPTION_WITH_ERROR exception_stub_8, 8
    EXCEPTION_NO_ERROR exception_stub_9, 9
    EXCEPTION_WITH_ERROR exception_stub_10, 10
    EXCEPTION_WITH_ERROR exception_stub_11, 11
    EXCEPTION_WITH_ERROR exception_stub_12, 12
    EXCEPTION_WITH_ERROR exception_stub_13, 13
    EXCEPTION_WITH_ERROR exception_stub_14, 14
    EXCEPTION_NO_ERROR exception_stub_15, 15
    EXCEPTION_NO_ERROR exception_stub_16, 16
    EXCEPTION_WITH_ERROR exception_stub_17, 17
    EXCEPTION_NO_ERROR exception_stub_18, 18
    EXCEPTION_NO_ERROR exception_stub_19, 19
    EXCEPTION_NO_ERROR exception_stub_20, 20
    EXCEPTION_WITH_ERROR exception_stub_21, 21
    EXCEPTION_NO_ERROR exception_stub_22, 22
    EXCEPTION_NO_ERROR exception_stub_23, 23
    EXCEPTION_NO_ERROR exception_stub_24, 24
    EXCEPTION_NO_ERROR exception_stub_25, 25
    EXCEPTION_NO_ERROR exception_stub_26, 26
    EXCEPTION_NO_ERROR exception_stub_27, 27
    EXCEPTION_NO_ERROR exception_stub_28, 28
    EXCEPTION_WITH_ERROR exception_stub_29, 29
    EXCEPTION_WITH_ERROR exception_stub_30, 30
    EXCEPTION_NO_ERROR exception_stub_31, 31

    .global unhandled_interrupt_stub
unhandled_interrupt_stub:
        push 0
        push 255
        jmp exception_common

exception_common:
        cld
        push rax
        push rbx
        push rcx
        push rdx
        push rsi
        push rdi
        push rbp
        push r8
        push r9
        push r10
        push r11
        push r12
        push r13
        push r14
        push r15
        mov rdi, rsp
        and rsp, -16
        call {exception_handler}
        ud2
    "#,
    exception_handler = sym exception_rust_handler,
);

extern "C" {
    fn exception_stub_0();
    fn exception_stub_1();
    fn exception_stub_2();
    fn exception_stub_3();
    fn exception_stub_4();
    fn exception_stub_5();
    fn exception_stub_6();
    fn exception_stub_7();
    fn exception_stub_8();
    fn exception_stub_9();
    fn exception_stub_10();
    fn exception_stub_11();
    fn exception_stub_12();
    fn exception_stub_13();
    fn exception_stub_14();
    fn exception_stub_15();
    fn exception_stub_16();
    fn exception_stub_17();
    fn exception_stub_18();
    fn exception_stub_19();
    fn exception_stub_20();
    fn exception_stub_21();
    fn exception_stub_22();
    fn exception_stub_23();
    fn exception_stub_24();
    fn exception_stub_25();
    fn exception_stub_26();
    fn exception_stub_27();
    fn exception_stub_28();
    fn exception_stub_29();
    fn exception_stub_30();
    fn exception_stub_31();
    fn unhandled_interrupt_stub();
}

/// Installs exception handlers and keeps hardware interrupts disabled until their controller is configured.
pub fn init() {
    unsafe {
        core::arch::asm!("cli", options(nomem, nostack));
    }
    install_gdt_and_tss();

    let exception_handlers: [unsafe extern "C" fn(); 32] = [
        exception_stub_0,
        exception_stub_1,
        exception_stub_2,
        exception_stub_3,
        exception_stub_4,
        exception_stub_5,
        exception_stub_6,
        exception_stub_7,
        exception_stub_8,
        exception_stub_9,
        exception_stub_10,
        exception_stub_11,
        exception_stub_12,
        exception_stub_13,
        exception_stub_14,
        exception_stub_15,
        exception_stub_16,
        exception_stub_17,
        exception_stub_18,
        exception_stub_19,
        exception_stub_20,
        exception_stub_21,
        exception_stub_22,
        exception_stub_23,
        exception_stub_24,
        exception_stub_25,
        exception_stub_26,
        exception_stub_27,
        exception_stub_28,
        exception_stub_29,
        exception_stub_30,
        exception_stub_31,
    ];

    unsafe {
        let idt = &mut *core::ptr::addr_of_mut!(IDT);
        for (vector, handler) in exception_handlers.iter().enumerate() {
            let address = *handler as *const () as u64;
            idt[vector].set_handler_addr(VirtAddr::new_truncate(address));
        }

        // The IST stack lets the double-fault handler run if the normal stack is corrupted.
        let double_fault_address = exception_handlers[8] as *const () as u64;
        idt[8]
            .set_handler_addr(VirtAddr::new_truncate(double_fault_address))
            .set_stack_index(DOUBLE_FAULT_IST_INDEX);

        let unhandled_address = unhandled_interrupt_stub as *const () as u64;
        for vector in 32..256 {
            idt[vector].set_handler_addr(VirtAddr::new_truncate(unhandled_address));
        }

        idt.load();
    }
}

fn install_gdt_and_tss() {
    unsafe {
        let stack_start = core::ptr::addr_of_mut!(DOUBLE_FAULT_STACK.0) as *mut u8 as u64;
        let tss = core::ptr::addr_of_mut!(TSS);
        (*tss).interrupt_stack_table[DOUBLE_FAULT_IST_INDEX as usize] =
            VirtAddr::new(stack_start + DOUBLE_FAULT_STACK_SIZE as u64);

        let mut gdt = GlobalDescriptorTable::new();
        let code_selector = gdt.add_entry(Descriptor::kernel_code_segment());
        let data_selector = gdt.add_entry(Descriptor::kernel_data_segment());
        let tss_selector = gdt.add_entry(Descriptor::tss_segment_unchecked(
            tss as *const TaskStateSegment,
        ));

        let gdt_pointer = core::ptr::addr_of_mut!(GDT).cast::<GlobalDescriptorTable>();
        gdt_pointer.write(gdt);
        (&*gdt_pointer).load_unsafe();

        CS::set_reg(code_selector);
        DS::set_reg(data_selector);
        ES::set_reg(data_selector);
        SS::set_reg(data_selector);
        load_tss(tss_selector);
    }
}

extern "C" fn exception_rust_handler(context: *const ExceptionContext) -> ! {
    let context = unsafe { &*context };
    if context.vector == 14 {
        let fault_address: u64;
        unsafe {
            core::arch::asm!(
                "mov {}, cr2",
                out(reg) fault_address,
                options(nomem, nostack, preserves_flags)
            );
        }
        crate::serial::_print(format_args!(
            "[EXCEPTION] page-fault address={:#018x}\n",
            fault_address
        ));
    }
    crate::serial::_print(format_args!(
        "\n[EXCEPTION] {} vector={} error={:#018x}\n\
         RIP={:#018x} CS={:#06x} RFLAGS={:#018x}\n\
         RAX={:#018x} RBX={:#018x} RCX={:#018x} RDX={:#018x}\n\
         RSI={:#018x} RDI={:#018x} RBP={:#018x}\n\
         R8 ={:#018x} R9 ={:#018x} R10={:#018x} R11={:#018x}\n\
         R12={:#018x} R13={:#018x} R14={:#018x} R15={:#018x}\n",
        exception_name(context.vector),
        context.vector,
        context.error_code,
        context.instruction_pointer,
        context.code_segment,
        context.flags,
        context.rax,
        context.rbx,
        context.rcx,
        context.rdx,
        context.rsi,
        context.rdi,
        context.rbp,
        context.r8,
        context.r9,
        context.r10,
        context.r11,
        context.r12,
        context.r13,
        context.r14,
        context.r15,
    ));
    halt_forever()
}

fn exception_name(vector: u64) -> &'static str {
    match vector {
        0 => "divide error",
        1 => "debug",
        2 => "non-maskable interrupt",
        3 => "breakpoint",
        4 => "overflow",
        5 => "bound range exceeded",
        6 => "invalid opcode",
        7 => "device not available",
        8 => "double fault",
        9 => "coprocessor segment overrun",
        10 => "invalid TSS",
        11 => "segment not present",
        12 => "stack-segment fault",
        13 => "general protection fault",
        14 => "page fault",
        15 => "reserved exception",
        16 => "x87 floating-point exception",
        17 => "alignment check",
        18 => "machine check",
        19 => "SIMD floating-point exception",
        20 => "virtualization exception",
        21 => "control-protection exception",
        22..=27 => "reserved exception",
        28 => "hypervisor injection exception",
        29 => "VMM communication exception",
        30 => "security exception",
        31 => "reserved exception",
        _ => "unhandled interrupt",
    }
}

pub fn halt_forever() -> ! {
    loop {
        unsafe {
            core::arch::asm!("cli; hlt", options(nomem, nostack));
        }
    }
}
