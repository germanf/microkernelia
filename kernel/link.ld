OUTPUT_FORMAT("elf64-x86-64")
ENTRY(_start)

PHDRS
{
    text   PT_LOAD FLAGS(5);  /* R + X */
    rodata PT_LOAD FLAGS(4);  /* R */
    data   PT_LOAD FLAGS(6);  /* R + W */
}

SECTIONS
{
    /* Limine BIOS rejects kernels with lower-half program headers.
       Link the kernel in the higher half (canonical upper addresses). */
    . = 0xFFFFFFFF80000000;

    .text : ALIGN(0x1000) {
        __text_start = .;
        *(.text .text.*)
        __text_end = .;
    } :text

    . = ALIGN(0x1000);

    /* Limine requests must be present in the final ELF for PROTOCOL=limine.
       Place them in the rodata PT_LOAD, after .text, to keep PHDR ranges
       contiguous and avoid mixed-permissions pages. */
    .limine_requests : ALIGN(8) {
        KEEP(*(.limine_requests_start_marker))
        KEEP(*(.limine_requests))
        KEEP(*(.limine_requests_end_marker))
    } :rodata

    . = ALIGN(0x1000);

    .rodata : ALIGN(0x1000) {
        *(.rodata .rodata.*)
    } :rodata

    . = ALIGN(0x1000);

    .data : ALIGN(0x1000) {
        __data_start = .;
        *(.data .data.*)
        __data_end = .;
    } :data

    .bss : ALIGN(0x1000) {
        __bss_start = .;
        *(.bss .bss.*)
        *(COMMON)
        __bss_end = .;
    } :data

    /* Reservar espacio para la pila */
    .stack (NOLOAD) : ALIGN(0x1000) {
        __stack_start = .;
        . += 16K;  /* tamaño de la pila */
        __stack_end = .;
    }
}

