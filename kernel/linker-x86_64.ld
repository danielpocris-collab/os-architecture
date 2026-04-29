/* AXON kernel linker script — x86_64.
 *
 * Image is loaded by a Multiboot2-compliant loader (GRUB2) at physical
 * address 1 MiB.  After the boot stub transitions to long mode, code
 * executes at the higher-half virtual address KERNEL_VBASE.
 *
 * The Multiboot2 header MUST be in the first 32 KiB of the file; we force
 * it first via the .multiboot output section.
 *
 * Section symbols exported for VMM section-protection mapping:
 *   __text_start / __text_end
 *   __rodata_start / __rodata_end
 *   __data_start
 *   __bss_start / __bss_end
 */

ENTRY(_start)

KERNEL_PBASE = 0x100000;                /* 1 MiB */
KERNEL_VBASE = 0xFFFFFFFF80000000;      /* -2 GiB */

PHDRS
{
    boot   PT_LOAD FLAGS(5);  /* R-X */
    text   PT_LOAD FLAGS(5);  /* R-X */
    rodata PT_LOAD FLAGS(4);  /* R-- */
    data   PT_LOAD FLAGS(6);  /* RW- */
}

SECTIONS
{
    . = KERNEL_PBASE;

    .multiboot : ALIGN(8)
    {
        KEEP(*(.multiboot_header))
    } :boot

    .boot.text : ALIGN(4K)
    {
        *(.boot.text)
        *(.boot.text.*)
    } :boot

    .boot.data : ALIGN(4K)
    {
        *(.boot.data)
        *(.boot.data.*)
    } :boot

    . += KERNEL_VBASE;

    .text ALIGN(4K) : AT(ADDR(.text) - KERNEL_VBASE)
    {
        __text_start = .;
        *(.text .text.*)
        __text_end = .;
    } :text

    .rodata ALIGN(4K) : AT(ADDR(.rodata) - KERNEL_VBASE)
    {
        __rodata_start = .;
        *(.rodata .rodata.*)
        __rodata_end = .;
    } :rodata

    .data ALIGN(4K) : AT(ADDR(.data) - KERNEL_VBASE)
    {
        __data_start = .;
        *(.data .data.*)
    } :data

    .bss ALIGN(4K) : AT(ADDR(.bss) - KERNEL_VBASE)
    {
        __bss_start = .;
        *(.bss .bss.*)
        *(COMMON)
        __bss_end = .;
    } :data

    /DISCARD/ :
    {
        *(.comment)
        *(.note .note.*)
        *(.eh_frame)
        *(.eh_frame_hdr)
    }
}
