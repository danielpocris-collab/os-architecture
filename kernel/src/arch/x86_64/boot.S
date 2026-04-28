// AXON x86_64 boot stub.
// AT&T syntax. Assembled inline via `global_asm!` (LLVM integrated assembler).
//
// Layout:
//   .multiboot_header   — Multiboot2 header (must be in first 32 KiB).
//   .boot.text          — 32-bit entry, long-mode trampoline.
//   .text               — 64-bit `_start64`, links into higher-half image.
//   .boot.data          — early stack + bootstrap page tables.

// =============================================================================
// Multiboot2 header
// =============================================================================
// Spec: https://www.gnu.org/software/grub/manual/multiboot2/multiboot.html
// Magic 0xE85250D6, architecture 0 (i386 / x86_64), header_length, checksum,
// followed by tags terminated by an "end" tag (type=0, size=8).

// Use .set instead of #define — global_asm! uses LLVM's integrated assembler
// which has no C preprocessor.

// ---- Multiboot2 constants ----
// (Use .set instead of #define — global_asm! has no C preprocessor.)
.set MB2_MAGIC,     0xE85250D6
.set MB2_ARCH_I386, 0

// =============================================================================
// Multiboot2 header — must appear within the first 32 KiB of the binary file.
// The linker script places this section first at paddr 1 MiB; the first LOAD
// segment starts at file offset 0x1000, so the 32 KiB limit is satisfied.
//
// Boot targets:
//   • GRUB2 with Multiboot2 (production)
//   • QEMU via GRUB2 ISO (`cargo xtask iso && cargo xtask qemu-iso`)
//
// NOTE: QEMU's built-in `-kernel` Multiboot1 loader only handles 32-bit ELFs
// and therefore cannot boot our 64-bit image directly. Use the GRUB ISO path.
// =============================================================================

.section .multiboot_header, "a"

// ---- Multiboot2 header (8-byte aligned) ----
.align 8
mb2_header_start:
    .long MB2_MAGIC
    .long MB2_ARCH_I386
    .long mb2_header_end - mb2_header_start
    // Checksum: (0 - magic - arch - header_len) mod 2^32.
    // Header = 16 fixed bytes + 8-byte end tag = 24 bytes.
    // 0x100000000 - 0xE85250D6 - 0 - 24 = 0x17ADAF12.
    // Hardcoded because LLVM's assembler rejects negation of large
    // absolute constants in relocatable context.
    .long 0x17ADAF12

    // End tag (type=0, flags=0, size=8)
    .align 8
    .short 0
    .short 0
    .long  8
mb2_header_end:

// =============================================================================
// 32-bit entry point — called by the Multiboot2 loader.
// =============================================================================

.section .boot.text, "ax"
.code32
.global _start
.type   _start, @function
_start:
    // Disable interrupts (loader should already have done this; be defensive).
    cli
    cld

    // Establish early stack (16-byte aligned per SysV).
    movl  $boot_stack_top, %esp
    xorl  %ebp, %ebp

    // Preserve Multiboot2 magic (eax) and info pointer (ebx).
    // We pass `ebx` to kernel_main as the future handoff pointer.
    pushl %eax
    pushl %ebx

    // -------- CPU feature checks --------
    call  check_cpuid
    call  check_long_mode

    // -------- Build boot page tables --------
    call  build_boot_paging

    // -------- Enable PAE (CR4.PAE = bit 5) --------
    movl  %cr4, %eax
    orl   $(1 << 5), %eax
    movl  %eax, %cr4

    // -------- Load PML4 into CR3 --------
    movl  $boot_pml4, %eax
    movl  %eax, %cr3

    // -------- Set EFER.LME (long mode enable) --------
    movl  $0xC0000080, %ecx     // IA32_EFER
    rdmsr
    orl   $(1 << 8), %eax       // LME
    orl   $(1 << 11), %eax      // NXE (no-execute)
    wrmsr

    // -------- Enable paging (CR0.PG | CR0.WP | CR0.PE) --------
    movl  %cr0, %eax
    orl   $((1 << 31) | (1 << 16) | (1 << 0)), %eax
    movl  %eax, %cr0

    // -------- Load 64-bit GDT and far-jump into long mode --------
    lgdt  gdt64_pointer
    ljmp  $0x08, $long_mode_trampoline

// -----------------------------------------------------------------------------
// 32-bit helper: trap if no CPUID.
// CPUID exists iff EFLAGS.ID (bit 21) is writable.
// -----------------------------------------------------------------------------
check_cpuid:
    pushfl
    popl  %eax
    movl  %eax, %ecx
    xorl  $(1 << 21), %eax
    pushl %eax
    popfl
    pushfl
    popl  %eax
    pushl %ecx
    popfl
    cmpl  %ecx, %eax
    je    no_cpuid
    ret
no_cpuid:
    movb  $'1', %al
    jmp   boot_panic

// -----------------------------------------------------------------------------
// 32-bit helper: trap if CPU lacks long-mode support.
// -----------------------------------------------------------------------------
check_long_mode:
    movl  $0x80000000, %eax
    cpuid
    cmpl  $0x80000001, %eax
    jb    no_long_mode
    movl  $0x80000001, %eax
    cpuid
    testl $(1 << 29), %edx
    jz    no_long_mode
    ret
no_long_mode:
    movb  $'2', %al
    jmp   boot_panic

// -----------------------------------------------------------------------------
// boot_panic: write `[BPnnn]\0` (where `nnn` is the code in AL) to COM1
// and halt. Cannot use the high-level UART driver yet — paging is off and
// the higher-half image is not mapped.
// -----------------------------------------------------------------------------
boot_panic:
    movw  $0x3F8, %dx
    movb  $'[', %al
    outb  %al, %dx
    movb  $'B', %al
    outb  %al, %dx
    movb  $'P', %al
    outb  %al, %dx
    movb  $']', %al
    outb  %al, %dx
1:  hlt
    jmp 1b

// -----------------------------------------------------------------------------
// build_boot_paging: zero PML4 / PDPT / PD, then map:
//   identity:   0..1 GiB  -> phys 0..1 GiB
//   higher:     KERNEL_VBASE..KERNEL_VBASE+1 GiB -> phys 0..1 GiB
// Uses 1 GiB pages via PDPTE.PS, requires PDPE1GB (CPUID 80000001:EDX[26]).
// We don't gate on it here because every x86_64 deployable in 2026 has it;
// pre-2010 hardware is out of scope per the AXON spec.
// -----------------------------------------------------------------------------
build_boot_paging:
    // Zero PML4 (4 KiB).
    movl  $boot_pml4, %edi
    movl  $1024, %ecx
    xorl  %eax, %eax
    rep   stosl

    // Zero PDPT_LO and PDPT_HI.
    movl  $boot_pdpt_lo, %edi
    movl  $1024, %ecx
    rep   stosl
    movl  $boot_pdpt_hi, %edi
    movl  $1024, %ecx
    rep   stosl

    // PML4[0]   -> PDPT_LO   (identity)
    // PML4[511] -> PDPT_HI   (-2 GiB / -1 GiB region; entry 511 covers
    //                         the topmost 512 GiB which contains
    //                         0xFFFFFFFF_80000000.)
    movl  $boot_pdpt_lo, %eax
    orl   $0x3, %eax                    // present | writable
    movl  %eax, boot_pml4 + 0
    movl  $0,   boot_pml4 + 4

    movl  $boot_pdpt_hi, %eax
    orl   $0x3, %eax
    movl  %eax, boot_pml4 + 511*8
    movl  $0,   boot_pml4 + 511*8 + 4

    // Identity 0..1 GiB: PDPT_LO[0] = 0x83 (present | writable | 1G page)
    movl  $0x83, %eax
    movl  %eax, boot_pdpt_lo + 0
    movl  $0,   boot_pdpt_lo + 4

    // Higher-half map at KERNEL_VBASE = 0xFFFFFFFF_80000000:
    //   bits 39..47 select PML4[511]              (already done)
    //   bits 30..38 select PDPT_HI[510]           (because (VBASE >> 30) & 0x1FF == 510)
    movl  $0x83, %eax
    movl  %eax, boot_pdpt_hi + 510*8
    movl  $0,   boot_pdpt_hi + 510*8 + 4

    ret

// -----------------------------------------------------------------------------
// 64-bit GDT — flat code & data.
// -----------------------------------------------------------------------------
.section .boot.data, "aw"
.align 8
gdt64:
    .quad 0x0000000000000000          // 0x00: null
    .quad 0x00AF9A000000FFFF          // 0x08: 64-bit code (L=1, P=1, DPL=0, S=1, exec/read)
    .quad 0x00AF92000000FFFF          // 0x10: 64-bit data (P=1, DPL=0, S=1, RW)
gdt64_end:

.align 8
gdt64_pointer:
    .short gdt64_end - gdt64 - 1
    .quad  gdt64

// -----------------------------------------------------------------------------
// Bootstrap page tables (4 KiB each, page-aligned).
// -----------------------------------------------------------------------------
.align 4096
.global boot_pml4
boot_pml4:    .skip 4096
.align 4096
boot_pdpt_lo: .skip 4096
.align 4096
boot_pdpt_hi: .skip 4096

// -----------------------------------------------------------------------------
// Early stack (16 KiB). Used by both 32-bit setup and the very first
// instructions of long mode before we switch to a higher-half stack.
// -----------------------------------------------------------------------------
.align 16
boot_stack_bottom:
    .skip 16 * 1024
.global boot_stack_top
boot_stack_top:

// =============================================================================
// 64-bit code
// =============================================================================
//
// The trampoline lives in .boot.text (low half). Its only job is to fix data
// segments and `jmp` to `_start64` at its higher-half address — at which
// point we are running entirely in the linker's `text` segment.

.section .boot.text, "ax"
.code64
.global long_mode_trampoline
long_mode_trampoline:
    // Reload data segments with the 64-bit data selector.
    movw  $0x10, %ax
    movw  %ax, %ds
    movw  %ax, %es
    movw  %ax, %fs
    movw  %ax, %gs
    movw  %ax, %ss

    // Recover the Multiboot info pointer (EBX) and boot magic (EAX) that were
    // pushed with 32-bit `pushl` instructions in _start.
    //
    // IMPORTANT: we must NOT use `popq` here because each `popq` reads 8 bytes
    // but each `pushl` only wrote 4. We use `movl` + manual RSP advance so
    // that only 4 bytes are consumed per value and zero-extension to 64 bits
    // happens automatically (writing to a 32-bit register clears the upper 32).
    //
    // Stack at this point (growing downward, RSP at top):
    //   RSP+0 : EBX (32-bit info pointer, lower address = top of stack)
    //   RSP+4 : EAX (32-bit boot magic)
    movl  (%rsp),  %edi   // RDI = zero_extend(EBX) = info pointer
    movl  4(%rsp), %esi   // RSI = zero_extend(EAX) = boot magic
    addq  $8, %rsp        // discard both 32-bit values

    // Jump to the higher-half entry. RIP-relative absolute symbol.
    movabsq $_start64, %rax
    jmp     *%rax

.section .text, "ax"
.code64
.global _start64
.type   _start64, @function
_start64:
    // ---- Enable SSE / SSE2 ----
    // The x86_64 ABI and LLVM's code generation both assume SSE2 is usable.
    // Without the OS enabling it via CR4, any SSE instruction (pcmpeqd,
    // movdqa, …) raises #UD, which triple-faults because we have no IDT yet.
    //
    // Steps (Intel SDM Vol.3 §13.1.3):
    //   1. CR0.EM=0  (no FPU emulation — we have hardware SSE)
    //   2. CR0.MP=1  (monitor coprocessor — FWAIT obeys CR0.TS)
    //   3. CR4.OSFXSR=1    (OS supports FXSAVE/FXRSTOR)
    //   4. CR4.OSXMMEXCPT=1 (OS handles SIMD floating-point exceptions)
    movq  %cr0, %rax
    andq  $~(1 << 2), %rax       // clear EM (bit 2)
    orq   $(1 << 1),  %rax       // set   MP (bit 1)
    movq  %rax, %cr0
    movq  %cr4, %rax
    orq   $((1 << 9) | (1 << 10)), %rax  // set OSFXSR (9) + OSXMMEXCPT (10)
    movq  %rax, %cr4

    // Preserve handoff_ptr (RDI) and boot_magic (RSI) set by the trampoline.
    // We use R12 and R13 (callee-saved, not touched by rep stosq or the stack
    // switch below).  We are the first call frame so no caller cares about them.
    movq    %rdi, %r12      // r12 = handoff_ptr (EBX from loader)
    movq    %rsi, %r13      // r13 = boot_magic  (EAX from loader)

    // Switch to a higher-half stack. The boot stack is identity-mapped so
    // it works even before this point, but kernel proper expects all
    // pointers to be in the higher-half. We compute boot_stack_top + VBASE.
    movabsq $boot_stack_top, %rsp
    movabsq $0xFFFFFFFF80000000, %rax
    addq    %rax, %rsp
    xorq    %rbp, %rbp

    // Zero BSS (clobbers RDI, RCX, RAX — handoff values are safe in R12/R13).
    movabsq $__bss_start, %rdi
    movabsq $__bss_end,   %rcx
    subq    %rdi, %rcx
    xorq    %rax, %rax
    shrq    $3, %rcx
    rep stosq

    // Re-disable interrupts (defensive — we're already in CLI state).
    cli

    // Call kernel_main(handoff_ptr, boot_magic).
    movq    %r12, %rdi      // arg0: handoff_ptr
    movq    %r13, %rsi      // arg1: boot_magic
    movabsq $kernel_main, %rax
    callq   *%rax

    // kernel_main is `-> !`; if it ever returns, halt.
1:  hlt
    jmp 1b
