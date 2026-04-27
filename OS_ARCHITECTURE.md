# Modern OS Architecture Specification — 2026+
**Version:** 1.0.0  
**Status:** Production Specification  
**Scope:** Full-stack, production-grade operating system — 64-bit only, multi-architecture

---

## TABLE OF CONTENTS

1. [Global Requirements & Constraints](#1-global-requirements--constraints)
2. [Boot Architecture](#2-boot-architecture)
3. [Kernel Architecture](#3-kernel-architecture)
4. [Memory Management Subsystem](#4-memory-management-subsystem)
5. [Process & Thread Subsystem](#5-process--thread-subsystem)
6. [Scheduler Subsystem](#6-scheduler-subsystem)
7. [IPC Subsystem](#7-ipc-subsystem)
8. [Filesystem Stack](#8-filesystem-stack)
9. [Driver Model & Device Subsystem](#9-driver-model--device-subsystem)
10. [Network Stack](#10-network-stack)
11. [Security Model](#11-security-model)
12. [Virtualization & Containers](#12-virtualization--containers)
13. [Userspace & ABI](#13-userspace--abi)
14. [Toolchain & Build System](#14-toolchain--build-system)
15. [Package, Update & Recovery](#15-package-update--recovery)
16. [Observability: Logging, Tracing, Profiling](#16-observability-logging-tracing-profiling)
17. [Subsystem Map](#17-subsystem-map)
18. [Implementation Roadmap](#18-implementation-roadmap)

---

## 1. GLOBAL REQUIREMENTS & CONSTRAINTS

### 1.1 Architecture Support

| Architecture | ABI | Calling Convention | Page Size |
|---|---|---|---|
| x86_64 | System V AMD64 | RDI, RSI, RDX, RCX, R8, R9 | 4KB (2MB huge, 1GB gigantic) |
| ARM64 (AArch64) | AAPCS64 | X0–X7 | 4KB (2MB, 1GB) |
| RISC-V 64 (RV64GC) | RV64 psABI | a0–a7 | 4KB (2MB, 1GB via Sv39/Sv48/Sv57) |

**Constraints:**
- No 32-bit mode, no x86 compatibility, no Thumb, no RV32.
- No IA-32 system calls. No WOW64-equivalent.
- All pointers are 64-bit. All time_t, size_t, off_t are 64-bit.

### 1.2 Executable Format Support

**ELF64:**
- Primary format for all kernel modules, userspace binaries, shared libraries.
- Required sections: `.text`, `.data`, `.bss`, `.rodata`, `.dynamic`, `.plt`, `.got`.
- RELA relocations only (no REL).
- GNU_RELRO + BIND_NOW required for all system binaries.
- PIE mandatory for all executables.

**PE/COFF64:**
- Support as secondary format for UEFI applications and Windows compatibility layer.
- PE+ (PE32+) only — no PE32.
- Required for UEFI bootloader and EFI runtime drivers.
- Optional: Wine-compatible PE loader in userspace.

**What NOT to implement:** a.out, COFF (non-PE), Mach-O, flat binaries as primary formats.

### 1.3 Kernel Model Selection

**Alternatives evaluated:**
1. **Monolithic** (Linux style) — fast, complex, hard to isolate faults.
2. **Microkernel** (seL4/Mach style) — isolated, IPC overhead, complex.
3. **Hybrid** (Windows NT/XNU style) — balance of performance and isolation.
4. **Unikernel** — single-application only, not applicable.

**Recommended: Hybrid kernel** with monolithic fast-path for performance-critical subsystems (memory, scheduler, syscalls) and isolated driver model where drivers run in ring-0 but in separate address spaces with capability-based access.

**Rationale:** Pure microkernel IPC overhead (~1–5µs per message) is prohibitive for high-frequency operations. Hybrid allows hot paths to be monolithic while enforcing driver isolation via hardware protection keys (x86 PKU, ARM MTE).

---

## 2. BOOT ARCHITECTURE

### 2.1 Scope
Bring hardware from power-on to kernel `kmain()` entry point with full memory map, ACPI tables, framebuffer, and all boot services terminated.

### 2.2 Responsibilities
- Firmware interface (UEFI only — no legacy BIOS)
- Stage 1: UEFI bootloader
- Stage 2: Kernel loader
- Memory map acquisition
- ACPI/FADT/MADT/SRAT parsing
- CPU topology detection
- SMP bringup preparation
- Framebuffer initialization
- Handoff to kernel

### 2.3 Firmware Interface

**Supported:** UEFI 2.x only.  
**Not supported:** Legacy BIOS, coreboot (as primary), OpenFirmware/DeviceTree as boot protocol (DT used post-boot on ARM64/RISC-V).

UEFI services used:
- `EFI_BOOT_SERVICES.GetMemoryMap()` — full physical memory map
- `EFI_BOOT_SERVICES.AllocatePages()` — kernel placement
- `EFI_BOOT_SERVICES.LoadImage()` / `StartImage()` — chainloading
- `EFI_RUNTIME_SERVICES` — preserved post-ExitBootServices for RTC, variables
- `EFI_GRAPHICS_OUTPUT_PROTOCOL` — framebuffer acquisition
- `EFI_SIMPLE_FILE_SYSTEM_PROTOCOL` — reading kernel image from ESP

### 2.4 Stage 1: UEFI Bootloader (`bootx`)

**Language:** C with minimal dependencies, compiled as PE+ EFI application.  
**Placement:** EFI System Partition (ESP), path `/EFI/BOOT/BOOTx64.EFI` (x86_64), `BOOTaa64.EFI` (ARM64), `BOOTRISCV64.EFI` (RISC-V).

**Execution flow:**
1. UEFI loads bootloader into memory, transfers control at `efi_main(EFI_HANDLE, EFI_SYSTEM_TABLE*)`.
2. Locate kernel image on ESP (`/boot/kernel.elf`).
3. Parse ELF64 headers, validate magic, architecture, entry point.
4. Allocate physical pages for kernel load address (fixed: `0xFFFFFFFF80000000` virtual, physical determined at runtime).
5. Load PT_LOAD segments into allocated pages.
6. Acquire GOP framebuffer: resolution, base address, stride, pixel format.
7. Parse ACPI RSDP from UEFI config table.
8. Call `ExitBootServices()` — after this, no UEFI boot services available.
9. Set up temporary GDT (x86_64) / enable MMU with identity map (ARM64/RISC-V).
10. Jump to kernel entry point with boot info struct pointer in first argument register.

**Boot info structure (passed to kernel):**
```c
typedef struct {
    uint64_t magic;                    // 0x4F534B45524E454C ("OSKERNEL")
    uint64_t version;
    MemoryMap memory_map;
    Framebuffer framebuffer;
    AcpiInfo acpi;
    uint64_t kernel_physical_base;
    uint64_t kernel_virtual_base;
    uint64_t kernel_size;
    uint64_t initrd_physical_base;
    uint64_t initrd_size;
    CpuTopology cpu_topology;
    uint64_t rsdp_address;
} BootInfo;
```

**Security policies:**
- Verify kernel ELF signature (Ed25519) against embedded public key before loading.
- Refuse to boot unsigned kernels unless Secure Boot is disabled in firmware.
- Zero all allocated memory before use.

**Error policy:**
- Any failure before `ExitBootServices()`: print error via `ConOut`, halt.
- After `ExitBootServices()`: write error to reserved memory region, trigger platform reset.

**Closed when:** bootloader correctly loads, verifies, and transfers control to kernel on all three architectures with complete boot info struct.

### 2.5 Stage 2: Kernel Early Init (`kmain`)

**Execution flow (x86_64):**
1. Disable interrupts (`cli`).
2. Load 64-bit GDT with kernel CS/DS/SS, TSS segment.
3. Load IDT (all 256 vectors, initially pointing to panic stub).
4. Enable NX bit in EFER.
5. Set up kernel page tables (4-level for <256TB, 5-level for >256TB via `CR4.LA57`).
6. Switch stack to kernel BSS stack region.
7. Call `memory_init(boot_info)`.
8. Call `acpi_init(boot_info->rsdp_address)`.
9. Call `cpu_init()` — MSRs, XSAVE, AVX, PCID, SMEP, SMAP, UMIP.
10. Call `smp_init()` — wake APs via INIT-SIPI-SIPI.
11. Call `scheduler_init()`.
12. Call `vfs_init()`.
13. Call `initrd_mount()`.
14. Spawn PID 1 (`/sbin/init`).
15. Enter idle loop.

**ARM64 differences:**
- Configure MAIR_EL1, TCR_EL1, TTBR0/TTBR1_EL1.
- Enable MMU via SCTLR_EL1.
- Set up exception vectors (VBAR_EL1).
- Parse Device Tree for MMIO regions, interrupt controller (GIC v3/v4).

**RISC-V 64 differences:**
- Set up Sv48 page tables (4-level, 48-bit VA).
- Configure stvec for trap handler.
- Enable PLIC for interrupt routing.
- Parse Device Tree.

**Closed when:** all three architectures reach `scheduler_init()` with valid memory map, ACPI/DT parsed, and interrupts enabled.

---

## 3. KERNEL ARCHITECTURE

### 3.1 Kernel Address Space Layout

```
Virtual Address Space (x86_64, 4-level paging, 48-bit):

0x0000000000000000 - 0x00007FFFFFFFFFFF  User space (128 TB)
0xFFFF800000000000 - 0xFFFF87FFFFFFFFFF  Physical memory direct map (8 TB)
0xFFFF888000000000 - 0xFFFF88FFFFFFFFFF  vmalloc / ioremap space (128 GB)
0xFFFFC90000000000 - 0xFFFFE8FFFFFFFFFF  Module map (32 TB)
0xFFFFEA0000000000 - 0xFFFFF1FFFFFFFFFF  Driver heap
0xFFFFFF8000000000 - 0xFFFFFFFFFFFFFFFF  Kernel image + BSS + stacks
```

### 3.2 Kernel Modules

The kernel is structured as a set of compiled-in core modules and loadable kernel modules (LKMs).

**Core (always compiled in):**
- Memory manager
- Scheduler
- Interrupt controller abstraction
- Syscall dispatcher
- VFS core
- Network core
- Security framework (LSM)

**Loadable modules:**
- Filesystem drivers (ext4, btrfs, fat32, etc.)
- Network protocol implementations
- Device drivers
- Cryptographic providers

**Module interface:**
```c
typedef struct KernelModule {
    const char *name;
    const char *version;
    int (*init)(void);
    void (*exit)(void);
    ModuleDependency deps[];
    uint32_t flags;
} KernelModule;

#define MODULE_DECLARE(mod) \
    __attribute__((section(".modules"))) \
    KernelModule *__mod_##mod = &mod;
```

**Security policy:** Modules must be signed (same Ed25519 key as kernel). Unsigned modules rejected unless kernel compiled with `CONFIG_MODULE_SIG_FORCE=n`.

---

## 4. MEMORY MANAGEMENT SUBSYSTEM

### 4.1 Scope
All physical and virtual memory allocation, mapping, protection, and reclamation.

### 4.2 Sub-systems

#### 4.2.1 Physical Memory Manager (PMM)

**Algorithm:** Buddy allocator with per-NUMA-node zones.

**Zones:**
- `ZONE_DMA` — 0–16MB (legacy DMA)
- `ZONE_NORMAL` — 16MB–4GB
- `ZONE_HIGHMEM` — >4GB (all on 64-bit; this zone = entire usable RAM above 4GB)

**Buddy allocator:**
- Orders 0–10 (4KB to 4MB blocks).
- Per-CPU page caches (PCP) for order-0 allocations — lock-free fast path.
- Watermarks: `min`, `low`, `high` — kswapd wakes at `low`, direct reclaim at `min`.

**Data structures:**
```c
typedef struct Page {
    uint32_t flags;          // PG_locked, PG_dirty, PG_uptodate, etc.
    atomic_t refcount;
    uint8_t order;           // buddy order when free
    uint8_t zone;
    uint16_t numa_node;
    union {
        ListHead free_list;  // when free
        struct {             // when used by file cache
            void *mapping;
            uint64_t index;
        };
    };
} Page; // 32 bytes per page descriptor
```

**Interfaces:**
```c
Page *alloc_pages(uint32_t gfp_flags, uint8_t order);
void  free_pages(Page *page, uint8_t order);
void *page_to_virt(Page *page);
Page *virt_to_page(void *addr);
```

**Closed when:** buddy allocator stable, PCP working, NUMA-aware allocation functional, all stress tests pass with zero leaks.

#### 4.2.2 Virtual Memory Manager (VMM)

**Per-process structure:**
```c
typedef struct AddressSpace {
    RBTree vma_tree;         // sorted by start address
    uint64_t start_code, end_code;
    uint64_t start_data, end_data;
    uint64_t start_brk, brk;
    uint64_t start_stack;
    uint64_t mmap_base;
    SpinLock lock;
    uint64_t vma_count;
    PageTable *pgd;          // top-level page directory
} AddressSpace;

typedef struct VMA {
    uint64_t start, end;
    uint32_t flags;          // VM_READ, VM_WRITE, VM_EXEC, VM_SHARED, VM_GROWSDOWN
    uint64_t pgoff;          // offset into file/object
    FileObject *file;        // NULL for anonymous
    VMOps *ops;
    RBNode rb_node;
} VMA;
```

**Page fault handler:**
1. Determine faulting address (CR2 on x86_64, FAR_EL1 on ARM64).
2. Look up VMA in RB-tree.
3. If no VMA: SIGSEGV.
4. If VMA not writable and write fault: SIGSEGV (or CoW if shared).
5. If not present: allocate page, zero if anonymous, read from file if file-backed.
6. If CoW: allocate new page, copy content, update PTE.
7. Return from fault handler.

**mmap implementation:**
- `MAP_ANONYMOUS`: allocate VMA, demand-zero pages.
- `MAP_FILE`: allocate VMA backed by file's page cache.
- `MAP_SHARED`: pages shared between processes via page cache.
- `MAP_PRIVATE`: CoW on write.
- `MAP_FIXED`: exact address placement.
- `MAP_HUGETLB`: 2MB or 1GB huge pages.

**ASLR:**
- Stack: randomized within 1TB region.
- mmap base: randomized.
- Executable base: PIE + randomized.
- Entropy: 28 bits on x86_64, 24 bits on ARM64/RISC-V.

#### 4.2.3 Kernel Memory Allocator (KMA)

**Slab allocator** (SLUB variant):
- Per-CPU slabs for lock-free allocation on hot path.
- Objects sized 8B to 8KB; larger allocations go to vmalloc.
- Cache coloring to avoid false sharing.

```c
void *kmalloc(size_t size, uint32_t gfp_flags);
void  kfree(void *ptr);
void *kzalloc(size_t size, uint32_t gfp_flags);
void *krealloc(void *ptr, size_t new_size, uint32_t gfp_flags);

SlabCache *slab_cache_create(const char *name, size_t obj_size,
                              size_t align, uint32_t flags,
                              void (*ctor)(void *));
void *slab_alloc(SlabCache *cache, uint32_t gfp_flags);
void  slab_free(SlabCache *cache, void *obj);
```

#### 4.2.4 Memory Pressure & Reclaim

**kswapd:** Per-NUMA-node kernel thread. Wakes when zone falls below `low` watermark.

**Reclaim priority:**
1. Clean file-backed pages (drop without writeback).
2. Anonymous pages — swap out.
3. Dirty file-backed pages — writeback then drop.
4. Never reclaim: wired kernel pages, DMA buffers, mlocked regions.

**Swap subsystem:**
- Swap devices or swap files.
- Swap cache: pages being swapped in/out tracked.
- Compression: zswap (LZ4/zstd) before writing to slow swap device.
- Swap slots: bitmap of free slots per swap device.

#### 4.2.5 Huge Pages

**Transparent Huge Pages (THP):**
- Kernel scans PTEs for promotion opportunities (khugepaged thread).
- Promotes contiguous 4KB pages to 2MB when aligned and available.
- Defrag policies: `always`, `madvise`, `defer`, `never`.

**Explicit Huge Pages:**
- `madvise(MADV_HUGEPAGE)` / `MAP_HUGETLB`.
- Huge page pool pre-allocated at boot.

#### 4.2.6 Memory Protection

- **NX/XD bit:** enforced on all data pages.
- **SMEP:** kernel cannot execute user pages.
- **SMAP:** kernel cannot access user pages without explicit `stac`/`clac`.
- **PKU (x86_64):** protection keys for fine-grained per-VMA access control.
- **MTE (ARM64):** memory tagging for heap corruption detection.
- **CFI:** control-flow integrity for kernel indirect calls.

**Closed when:** PMM, VMM, KMA, swap, THP, and all protection mechanisms pass LTP memory tests, KASAN/KMSAN clean runs, and 72h stress with memtester.

---

## 5. PROCESS & THREAD SUBSYSTEM

### 5.1 Scope
Creation, lifecycle, isolation, and destruction of processes, threads, and jobs.

### 5.2 Process Model

**Alternatives:**
1. **POSIX fork/exec** — universal compatibility, CoW fork is efficient.
2. **Plan 9 rfork** — fine-grained namespace sharing.
3. **Windows CreateProcess** — no fork, direct spawn.

**Recommended:** POSIX fork/exec as primary model + `posix_spawn()` for performance-critical spawn + optional `clone()` for fine-grained control.

**Process Control Block (PCB):**
```c
typedef struct Process {
    pid_t pid;
    pid_t ppid;
    pid_t pgid;              // process group
    pid_t sid;               // session
    uid_t uid, euid, suid;
    gid_t gid, egid, sgid;
    uint32_t state;          // RUNNING, SLEEPING, ZOMBIE, STOPPED
    AddressSpace *mm;
    FileDescriptorTable *fdt;
    Credentials *creds;
    Namespace *ns;           // mount, net, pid, uts, ipc, user namespaces
    SignalTable *signals;
    RLimits rlimits;
    uint64_t flags;
    ListHead threads;        // all threads of this process
    WaitQueue wait_queue;    // for wait()/waitpid()
    ExitCode exit_code;
    uint64_t utime, stime;   // CPU time accounting
    Job *job;                // job control
} Process;
```

### 5.3 Thread Model

**Implementation:** 1:1 kernel threads (each userspace thread has kernel counterpart).

**Thread Control Block (TCB):**
```c
typedef struct Thread {
    tid_t tid;
    Process *process;
    uint32_t state;
    void *kernel_stack;      // 16KB kernel stack per thread
    CpuContext ctx;          // saved registers
    uint64_t tls_base;       // FS base (x86_64) / TPIDR_EL0 (ARM64)
    uint32_t cpu;            // last CPU run on
    int priority;
    uint64_t flags;
    FpuState *fpu;           // lazy FPU save/restore
    ListHead thread_list;
    WaitQueue *wait_on;
    uint64_t sleep_until;    // for nanosleep
} Thread;
```

### 5.4 Namespaces

Each namespace type provides isolation for a specific resource:

| Namespace | Isolates | Clone flag |
|---|---|---|
| PID | Process IDs | `CLONE_NEWPID` |
| Mount | Filesystem tree | `CLONE_NEWNS` |
| Network | Network stack instance | `CLONE_NEWNET` |
| UTS | Hostname, domainname | `CLONE_NEWUTS` |
| IPC | SysV IPC, POSIX MQ | `CLONE_NEWIPC` |
| User | UID/GID mapping | `CLONE_NEWUSER` |
| Cgroup | Cgroup root | `CLONE_NEWCGROUP` |
| Time | Clock offsets | `CLONE_NEWTIME` |

**Namespace implementation:**
- Each namespace type has a reference-counted struct.
- `Process.ns` holds pointers to current namespace instances.
- `unshare()` syscall detaches from shared namespaces, creates new ones.
- `setns()` joins existing namespace by fd.

### 5.5 Job Control

- Process groups (pgid) and sessions (sid).
- Foreground/background process group per terminal.
- `SIGTSTP`, `SIGCONT`, `SIGHUP` signals.
- `tcsetpgrp()`, `tcgetpgrp()` for terminal ownership.

### 5.6 Signals

**Signal table:** 64 signals (32 standard POSIX + 32 real-time).

**Delivery mechanism:**
1. Signal sent: set bit in `pending` bitmask of target thread/process.
2. On return from syscall or interrupt: check pending signals.
3. If handler registered: build signal frame on user stack, switch to handler.
4. Handler returns via `sigreturn` syscall: restore saved context.

**Signal frame (x86_64):**
```c
typedef struct SigFrame {
    uint64_t pretcode;       // points to sigreturn trampoline
    SigInfo info;
    UContext uc;             // saved registers, sigmask, FPU state
} SigFrame;
```

**Real-time signals:** queued, not collapsed. Priority: lower signal number = higher priority.

### 5.7 Syscall Interface

**Dispatch mechanism:**
- x86_64: `SYSCALL` instruction → kernel entry via `MSR_LSTAR`.
- ARM64: `SVC #0` → kernel entry via `VBAR_EL1 + 0x400`.
- RISC-V: `ECALL` → kernel entry via `stvec`.

**Syscall numbers:** architecture-specific tables. ~350 syscalls covering full POSIX + extensions.

**Syscall entry:**
1. Save user registers to thread kernel stack.
2. Validate syscall number.
3. Check seccomp filter.
4. Dispatch to handler via table.
5. Handle return value / errno.
6. Check signals, reschedule if needed.
7. Restore user registers, return.

**Error handling:** Return negative errno on failure. `errno` set in userspace by libc wrapper.

**Closed when:** all 350 syscalls implemented, strace-compatible, LTP syscall suite passes 100%.

---

## 6. SCHEDULER SUBSYSTEM

### 6.1 Scope
CPU time allocation across all threads on all CPUs, with fairness, latency, and throughput goals.

### 6.2 Design

**Alternatives:**
1. **O(1) scheduler** — fixed time quantum, per-priority runqueues. Simple, poor fairness.
2. **CFS (Completely Fair Scheduler)** — virtual runtime RB-tree. Excellent fairness.
3. **EEVDF (Earliest Eligible Virtual Deadline First)** — deadline-based, better latency than CFS.
4. **Fixed-priority preemptive** — RTOS style. Not suitable for general-purpose.

**Recommended:** EEVDF as default scheduler (Linux 6.6+ direction) + deadline scheduler (SCHED_DEADLINE, EDF) for real-time tasks + FIFO/RR for legacy real-time.

### 6.3 Scheduling Classes (priority order)

1. `SCHED_DEADLINE` — EDF, for hard real-time. Parameters: runtime, deadline, period.
2. `SCHED_FIFO` — fixed priority, run until block or preempted by higher priority.
3. `SCHED_RR` — round-robin within priority level.
4. `SCHED_NORMAL` (EEVDF) — all normal tasks.
5. `SCHED_BATCH` — throughput-oriented, no preemption boost.
6. `SCHED_IDLE` — run only when nothing else to run.

### 6.4 EEVDF Implementation

**Per-thread state:**
```c
typedef struct SchedEntity {
    uint64_t vruntime;       // accumulated virtual runtime
    uint64_t deadline;       // virtual deadline = vruntime + slice
    uint64_t slice;          // requested time slice (default: 3ms)
    bool eligible;           // vruntime <= min_vruntime
    RBNode rb_node;          // in per-CPU run queue
} SchedEntity;
```

**Run queue:**
```c
typedef struct RunQueue {
    RBTree timeline;         // ordered by virtual deadline
    uint64_t min_vruntime;
    uint32_t nr_running;
    Thread *current;
    uint64_t clock;
    SpinLock lock;
} RunQueue;
```

**Pick next task:**
- Among eligible tasks (vruntime ≤ min_vruntime), pick earliest deadline.
- If no eligible tasks, advance min_vruntime to smallest vruntime in tree.

### 6.5 Load Balancing

**Per-CPU runqueues:** each CPU has its own. Load balancing moves tasks between CPUs.

**Topology-aware:**
- SMT (hyperthreads): balance first within physical core.
- NUMA: prefer local node. Cross-node migration only when imbalance > threshold.
- Cache affinity: track last CPU, prefer re-scheduling on same CPU (cache warm).

**Balance trigger:** periodic (`scheduler_tick`) + idle CPU pull.

### 6.6 Preemption Modes

| Mode | Latency | Throughput | Use case |
|---|---|---|---|
| `PREEMPT_NONE` | High | Best | Servers, batch |
| `PREEMPT_VOLUNTARY` | Medium | Good | General desktop |
| `PREEMPT_FULL` | Low | Moderate | Interactive desktop |
| `PREEMPT_RT` | Very low | Lower | Real-time |

**Recommended default:** `PREEMPT_FULL` for general purpose; `PREEMPT_RT` patchset available for real-time use.

### 6.7 CPU Frequency Scaling

**cpufreq subsystem:**
- Governors: `performance`, `powersave`, `schedutil` (default), `ondemand`, `conservative`.
- `schedutil`: adjusts frequency based on scheduler utilization signal.
- Interface: `/sys/devices/system/cpu/cpu*/cpufreq/`.

**Closed when:** EEVDF passes latency benchmarks (95th percentile < 1ms for interactive tasks), load balancing achieves <5% imbalance under stress, SCHED_DEADLINE with CBS admission control prevents overload.

---

## 7. IPC SUBSYSTEM

### 7.1 Scope
All inter-process and inter-thread communication mechanisms.

### 7.2 Mechanisms

#### 7.2.1 Pipes

- Anonymous pipes: `pipe2()` syscall, pair of file descriptors.
- Buffer: 64KB default, configurable up to 1MB via `fcntl(F_SETPIPE_SZ)`.
- Splice-zero-copy: `splice()`, `tee()` for zero-copy between pipe and fd.
- Named pipes (FIFOs): filesystem-resident, `mkfifo()`.

#### 7.2.2 Unix Domain Sockets

- Stream (`SOCK_STREAM`), datagram (`SOCK_DGRAM`), sequential packet (`SOCK_SEQPACKET`).
- `SCM_RIGHTS`: pass file descriptors between processes.
- `SCM_CREDENTIALS`: pass PID/UID/GID.
- Abstract namespace: `\0`-prefixed names, not filesystem-backed.
- Credential verification at accept time.

#### 7.2.3 Shared Memory

- POSIX: `shm_open()` + `mmap()`. Backed by tmpfs.
- SysV: `shmget()` / `shmat()` / `shmdt()`. Legacy, supported for compatibility.
- `memfd_create()`: anonymous file descriptor backed memory, sealable.
- Seals: `F_SEAL_WRITE`, `F_SEAL_SHRINK`, `F_SEAL_GROW`, `F_SEAL_SEAL`.

#### 7.2.4 Semaphores

- POSIX named: `sem_open()`, backed by shared memory.
- POSIX unnamed: `sem_init()` in shared memory.
- SysV: `semget()` / `semop()`. Legacy.
- Futex: fast userspace mutex — kernel only involved on contention.

**Futex implementation:**
```c
// Userspace fast path (no syscall):
if (atomic_cmpxchg(futex_word, 0, 1) == 0) return; // acquired

// Slow path (syscall):
futex(futex_word, FUTEX_WAIT, expected_val, timeout, NULL, 0);

// Wake:
futex(futex_word, FUTEX_WAKE, 1, NULL, NULL, 0);
```

#### 7.2.5 Message Queues

- POSIX: `mq_open()`, priority-ordered, bounded.
- Max message size: configurable, default 8KB.
- Async notification: `mq_notify()` via signal or thread.

#### 7.2.6 Signals (as IPC)

- `kill()`, `tgkill()`, `sigqueue()` (real-time with value).
- `pidfd_send_signal()` — race-free signal delivery via pidfd.

#### 7.2.7 io_uring

- High-performance async I/O interface.
- Shared ring buffers (SQ/CQ) between kernel and userspace — no syscall per operation.
- Supports: read, write, accept, connect, send, recv, fsync, splice, openat, statx, epoll.
- Fixed buffers, registered files for zero-copy descriptor lookup.
- Multishot: single SQE generates multiple CQEs (e.g., accept loop).

#### 7.2.8 eventfd / timerfd / signalfd

- `eventfd`: lightweight counter-based notification.
- `timerfd`: timer expiry via file descriptor (pollable).
- `signalfd`: receive signals via file descriptor (pollable).
- All integrate with `epoll`/`poll`/`select`.

**Closed when:** all IPC mechanisms pass correctness tests; futex passes torture tests; io_uring achieves >1M IOPS on NVMe with zero-copy path; no deadlocks under concurrent stress.

---

## 8. FILESYSTEM STACK

### 8.1 Scope
All filesystem operations from VFS abstraction to on-disk formats.

### 8.2 VFS Layer

**Core abstractions:**
```c
typedef struct Superblock {
    const FSType *type;
    uint64_t flags;
    uint64_t blocksize;
    Inode *root_inode;
    const SbOps *ops;
    ListHead inodes;
    uint64_t magic;
    Device *dev;
} Superblock;

typedef struct Inode {
    uint64_t ino;
    uint32_t mode;           // type + permissions
    uid_t uid; gid_t gid;
    uint64_t size;
    Timespec atime, mtime, ctime;
    uint32_t nlink;
    const InodeOps *ops;
    const FileOps *fops;
    AddressSpaceOps *aops;   // page cache ops
    Superblock *sb;
    atomic_t refcount;
} Inode;

typedef struct Dentry {
    char name[256];
    Inode *inode;
    Dentry *parent;
    ListHead children;
    uint32_t flags;
    uint32_t hash;
    atomic_t refcount;
} Dentry;

typedef struct FileObject {
    Dentry *dentry;
    uint64_t offset;
    uint32_t flags;          // O_RDONLY, O_WRONLY, O_RDWR, O_NONBLOCK, etc.
    const FileOps *ops;
    void *private_data;
    atomic_t refcount;
} FileObject;
```

**VFS operations:**
```c
typedef struct InodeOps {
    Dentry* (*lookup)(Inode *dir, Dentry *dentry);
    int     (*create)(Inode *dir, Dentry *dentry, uint32_t mode);
    int     (*mkdir)(Inode *dir, Dentry *dentry, uint32_t mode);
    int     (*unlink)(Inode *dir, Dentry *dentry);
    int     (*rename)(Inode *old_dir, Dentry *old_dentry,
                      Inode *new_dir, Dentry *new_dentry);
    int     (*setattr)(Dentry*, struct Attr*);
    int     (*getattr)(const Path*, struct Attr*, uint32_t mask);
    int     (*symlink)(Inode *dir, Dentry*, const char *target);
    int     (*link)(Dentry *old, Inode *dir, Dentry *new);
    ssize_t (*listxattr)(Dentry*, char *buf, size_t size);
} InodeOps;
```

### 8.3 Page Cache

- All file I/O goes through page cache (except O_DIRECT).
- Radix tree per inode, indexed by page offset.
- Writeback: `pdflush` threads, triggered by dirty ratio thresholds.
- Dirty limits: `dirty_ratio` (%), `dirty_bytes` (absolute), `dirty_expire_centisecs`.
- Readahead: sequential access detected, pages prefetched asynchronously.

### 8.4 Filesystem Implementations

#### 8.4.1 ext4 (Primary general-purpose FS)

**Features required:**
- Extents (not block maps).
- Journal: `data=ordered` default, `data=journal` option.
- dir_index (HTree directory indexing).
- 64-bit block numbers.
- Inline data for small files (<60B).
- Metadata checksums.
- Encryption (fscrypt).
- Verity (fsverity — read-only integrity).

**Not implemented:** Legacy block-map mode, non-extent mode.

#### 8.4.2 btrfs (Advanced/recommended for new installs)

**Features:**
- Copy-on-write by design.
- Snapshots (O(1) creation).
- Subvolumes.
- RAID 0/1/5/6/10.
- Online defrag, balance, resize.
- Built-in compression (lzo, zlib, zstd).
- Checksums on data and metadata (crc32c, xxhash, sha256, blake2b).
- Send/receive for incremental backup.
- Deduplication (offline: duperemove; online: `BTRFS_IOC_FILE_EXTENT_SAME`).

**Closed when:** passes fstest suite, xfstests, btrfs-progs tests, 30-day soak with fsstress.

#### 8.4.3 tmpfs

- RAM-backed, no persistence.
- Supports swap-backed overflow.
- Used for: `/tmp`, `/run`, `/dev/shm`.
- Supports: xattrs, ACLs, symlinks, all file types.

#### 8.4.4 FAT32 / exFAT (Removable media compatibility)

- FAT32: read/write, required for ESP access.
- exFAT: read/write, for large removable media.
- No journaling — fsck on mount if dirty.

#### 8.4.5 procfs (`/proc`)

- Virtual FS exposing kernel state.
- Per-process: `/proc/[pid]/{maps,status,fd,mem,cmdline,environ,stat,io}`.
- System: `/proc/{meminfo,cpuinfo,interrupts,version,mounts,net/,sys/}`.
- `sysctl` interface via `/proc/sys/`.

#### 8.4.6 sysfs (`/sys`)

- Kernel object model exposure.
- Device tree, driver bindings, power management.
- Subsystems: `/sys/bus/`, `/sys/class/`, `/sys/devices/`, `/sys/firmware/`, `/sys/kernel/`.

#### 8.4.7 devtmpfs (`/dev`)

- Device nodes created automatically by kernel on device probe.
- Managed by udevd for persistent naming, symlinks, permissions.
- Major/minor number allocation tracked in kernel bitmap.

#### 8.4.8 FUSE (Filesystem in Userspace)

- Userspace filesystem implementation via `/dev/fuse`.
- Protocol: request/response over FUSE fd.
- High-performance variant: `FUSE_CAP_SPLICE_READ`, `FUSE_CAP_SPLICE_WRITE`.
- Use cases: SSHFS, overlay, custom filesystems.

### 8.5 Encryption (fscrypt)

- Per-directory or per-file encryption keys.
- Algorithms: AES-256-XTS (contents), AES-256-CTS-CBC (filenames).
- Key derivation: HKDF-SHA512 from master key.
- Keys managed via `FS_IOC_ADD_ENCRYPTION_KEY`, stored in kernel keyring.
- Supports: ext4, btrfs, f2fs.

### 8.6 Integrity (fsverity)

- Merkle tree over read-only file contents.
- Hash algorithms: SHA-256, SHA-512.
- Signature verification against kernel keyring.
- Use case: APK/package verification, immutable system files.

**Closed when:** all FS pass xfstests generic + FS-specific suites, fscrypt passes tests, fsverity verified on system partition.

---

## 9. DRIVER MODEL & DEVICE SUBSYSTEM

### 9.1 Scope
Hardware enumeration, driver binding, interrupt management, DMA, power management.

### 9.2 Bus Subsystems

#### 9.2.1 PCI/PCIe

**Enumeration:**
- MMCONFIG (ECAM) preferred over legacy I/O port config space.
- ACPI `_PRT` for IRQ routing.
- Full AER (Advanced Error Reporting) support.
- SR-IOV: Virtual Function management for NIC/GPU virtualization.
- PCIe hotplug: `pciehp` driver.

**PCI device representation:**
```c
typedef struct PciDevice {
    uint16_t vendor_id, device_id;
    uint8_t bus, dev, fn;
    uint8_t class, subclass, prog_if;
    uint8_t revision;
    PciBar bars[6];
    uint8_t irq;
    uint16_t subsys_vendor, subsys_id;
    uint64_t capabilities;   // bitmask of PCI caps found
    MSIConfig msi;
    MSIXConfig msix;
} PciDevice;
```

**Interrupt model:** MSI-X preferred, MSI fallback, INTx last resort.

#### 9.2.2 USB (3.x / 4.0)

**Host controller drivers:** xHCI (USB 3.x + 4.0), USB4/Thunderbolt via xHCI extension.  
**Not implemented:** EHCI, OHCI, UHCI (USB 2.0 handled by xHCI backward compat).

**USB subsystem layers:**
- HCD (Host Controller Driver): xhci-hcd
- USB core: enumeration, configuration, interface binding
- USB device class drivers: HID, mass storage (UAS/BOT), CDC-ACM, CDC-NCM, audio, video
- USB gadget (device-side): USB OTG support

#### 9.2.3 Platform Bus (ARM64/RISC-V)

- Device Tree-based enumeration (`of_` prefix APIs).
- `compatible` string matching for driver binding.
- MMIO regions from DT `reg` property.
- Interrupts from DT `interrupts` / `interrupt-parent`.

#### 9.2.4 I2C / SPI / UART / GPIO

- Generic bus APIs with hardware-specific adapters.
- `i2c_transfer()` / `spi_sync()` for synchronous ops.
- Async via completion callbacks.
- GPIO: descriptor-based API (no legacy integer GPIO).

### 9.3 Driver Interface

```c
typedef struct Driver {
    const char *name;
    const DeviceIdTable *id_table;
    int  (*probe)(Device *dev);
    void (*remove)(Device *dev);
    int  (*suspend)(Device *dev, PowerState state);
    int  (*resume)(Device *dev);
    const DriverOps *ops;
} Driver;

typedef struct Device {
    const char *name;
    Driver *driver;
    Device *parent;
    Bus *bus;
    void *driver_data;
    PowerState power_state;
    ListHead children;
    KObject kobject;         // sysfs integration
} Device;
```

### 9.4 Interrupt Management

**IRQ domains:** mapping hardware IRQ numbers to Linux IRQ numbers per interrupt controller.

**Interrupt controllers:**
- x86_64: APIC (local) + I/O APIC + MSI/MSI-X.
- ARM64: GICv3/v4 — supports LPI (MSI), SGI (IPI), PPI (per-CPU).
- RISC-V: PLIC (platform) + CLINT (local timer/IPI).

**IRQ threading:** `request_threaded_irq()` — hard IRQ handler runs in interrupt context, threaded handler in kernel thread (RT-compatible).

**IRQ affinity:** per-IRQ CPU affinity via `/proc/irq/N/smp_affinity_list`.

### 9.5 DMA Subsystem

**DMA API:**
```c
dma_addr_t dma_map_single(Device *dev, void *ptr, size_t size, DmaDir dir);
void dma_unmap_single(Device *dev, dma_addr_t addr, size_t size, DmaDir dir);
void *dma_alloc_coherent(Device *dev, size_t size, dma_addr_t *dma_handle, gfp_t flags);
void dma_free_coherent(Device *dev, size_t size, void *addr, dma_addr_t dma_handle);
```

**IOMMU:**
- Intel VT-d (x86_64), AMD-Vi (x86_64), ARM SMMU v3 (ARM64), RISC-V IOMMU.
- DMA isolation: each device gets its own DMA address space.
- Protection against DMA attacks from compromised devices.

### 9.6 Storage Drivers

**NVMe:**
- PCIe NVMe: full spec 1.4+ support.
- NVMe-oF: TCP and RDMA transports.
- Multipath (NVMe-MI).
- Zoned Namespace (ZNS) support.
- Namespaces, partitions, multiqueue I/O.

**AHCI/SATA:**
- For legacy SATA; not for new hardware designs.
- NCQ (Native Command Queuing).

**Block layer:**
- Multi-queue block layer (blk-mq): per-CPU submission/completion queues.
- I/O schedulers: `none` (NVMe default), `mq-deadline`, `kyber`, `bfq`.
- Device mapper: `dm-linear`, `dm-mirror`, `dm-thin`, `dm-crypt`, `dm-verity`, `dm-integrity`.
- MD RAID: software RAID 0/1/5/6/10.

### 9.7 Network Drivers

- Generic netdev API: `net_device`, `netdev_ops`, `ethtool_ops`.
- NAPI: interrupt mitigation via polling under load.
- XDP (eXpress Data Path): eBPF programs attached at driver level for line-rate packet processing.
- RSS: Receive-Side Scaling via multiple MSI-X queues.
- TSO/GRO: TCP segmentation/reassembly offload.

### 9.8 GPU / Display

**Display:**
- DRM/KMS: kernel mode setting, atomic modesetting API.
- `drm_connector`, `drm_encoder`, `drm_crtc`, `drm_plane` abstractions.
- Framebuffer: allocated in VRAM or system RAM.
- Display outputs: HDMI, DisplayPort, eDP, MIPI DSI.

**GPU compute:**
- DRM render nodes for GPU compute without display.
- Vulkan/OpenGL via Mesa (userspace, not kernel).
- Kernel provides: GEM buffer management, command submission, fence synchronization, IOMMU mapping.

**Power management:** runtime PM, DPMS, panel power control.

### 9.9 Power Management

**Suspend states:**
- S0ix (modern standby): CPU in low-power state, devices in D3cold.
- S3 (suspend to RAM): full system suspend.
- S4 (hibernate): memory to disk via hibernation image.
- S5 (soft off): full power off.

**Runtime PM:** devices auto-suspend when idle. `pm_runtime_get()` / `pm_runtime_put()`.

**Thermal management:**
- Thermal zones from ACPI `_TZ` / DT.
- Cooling devices: fan, CPU throttling, GPU throttling.
- Governors: `step_wise`, `power_allocator`.

**Closed when:** all driver subsystems pass their respective test suites; device probe/remove cycle clean under stress; no IRQ storms; IOMMU enabled by default.

---

## 10. NETWORK STACK

### 10.1 Scope
Complete networking from physical layer to application-layer protocols.

### 10.2 Architecture

```
Application (socket API)
        ↓
  Socket Layer (SOCK_STREAM, SOCK_DGRAM, SOCK_RAW)
        ↓
  Protocol Layer (TCP, UDP, ICMP, SCTP, QUIC)
        ↓
  IP Layer (IPv4, IPv6, IPsec)
        ↓
  Netfilter (iptables/nftables hooks)
        ↓
  Routing Subsystem (FIB, policy routing)
        ↓
  Neighbour Subsystem (ARP, NDP)
        ↓
  Network Device Layer (netdev, NAPI, XDP)
        ↓
  Hardware Driver
```

### 10.3 Socket Layer

**Socket syscalls:** `socket`, `bind`, `listen`, `accept`, `connect`, `send`, `recv`, `sendmsg`, `recvmsg`, `setsockopt`, `getsockopt`, `shutdown`, `close`.

**Socket buffer (skb):**
```c
typedef struct SkBuff {
    uint8_t *head, *data, *tail, *end;
    uint32_t len;
    uint32_t data_len;       // paged data length
    uint16_t protocol;
    uint8_t  ip_summed;
    SkBuff   *next, *prev;
    NetDevice *dev;
    // GSO/GRO info, timestamp, mark, priority, etc.
} SkBuff;
```

### 10.4 Protocol Implementations

#### 10.4.1 TCP

- Full RFC 9293 compliance.
- Congestion control (pluggable): CUBIC (default), BBR v3, QUIC-CC, RACK.
- Fast retransmit / fast recovery.
- SACK, D-SACK.
- TCP Fast Open (TFO) — client and server.
- ECN (Explicit Congestion Notification).
- Zero-copy send: `sendfile()`, `splice()`.
- TCP segmentation offload (TSO/GRO).
- Multipath TCP (MPTCP) — RFC 8684.

#### 10.4.2 UDP

- Full RFC 768.
- UDP Lite (RFC 3828) — partial checksum.
- UDP GRO/GSO.
- `sendmmsg()` / `recvmmsg()` for batch operations.

#### 10.4.3 IPv4 / IPv6

- IPv4: full RFC 791, fragmentation/reassembly, strict source routing blocked.
- IPv6: full RFC 8200, extension headers (hop-by-hop, routing, fragment, AH, ESP, destination).
- Dual-stack: IPv4-mapped IPv6 addresses.
- IPv6 auto-configuration: SLAAC (RFC 4862), DHCPv6.

#### 10.4.4 ICMP / ICMPv6

- Full ping, path MTU discovery, redirect handling.
- ICMPv6: Neighbor Discovery Protocol (NDP), MLD (multicast).

#### 10.4.5 SCTP

- RFC 9260.
- Multi-homing, multi-streaming.
- Heartbeat, INIT/COOKIE exchange.

#### 10.4.6 QUIC (kernel-assisted)

- QUIC as userspace protocol (via libraries like quiche/msquic).
- Kernel provides: UDP GSO/GRO for QUIC efficiency, `SO_TXTIME` for pacing.
- No full kernel QUIC implementation — this is correct design (complexity belongs in userspace).

#### 10.4.7 IPsec

- ESP (RFC 4303), AH (RFC 4302).
- IKEv2 via userspace daemon (strongSwan/Libreswan).
- Kernel provides: xfrm framework for transform/policy database.
- Algorithms: AES-GCM-128/256, ChaCha20-Poly1305, SHA-256/384/512.
- Modes: transport, tunnel.

### 10.5 Netfilter / nftables

- **nftables:** modern packet filtering framework.
  - Tables, chains (input/output/forward/prerouting/postrouting), rules, sets, maps.
  - Atomic ruleset replace.
  - JIT compilation of rules to native code.
- **iptables:** compatibility shim via `iptables-nft` userspace.
- **conntrack:** connection tracking for stateful firewalling.
- **NAT:** MASQUERADE, SNAT, DNAT via nftables NAT expressions.

### 10.6 Routing

- FIB (Forwarding Information Base): IPv4 trie, IPv6 radix tree.
- Policy routing: multiple routing tables (up to 255), rules evaluated in priority order.
- Multipath routing: ECMP with hash-based flow selection.
- BIRD / FRRouting run in userspace for BGP/OSPF/RIP.

### 10.7 XDP & eBPF Networking

- XDP: eBPF programs at driver receive hook. Actions: PASS, DROP, TX, REDIRECT.
- TC eBPF: packet classification and modification at traffic control layer.
- Socket filtering: `SO_ATTACH_BPF` on sockets.
- AF_XDP: zero-copy packet delivery to userspace via shared memory rings.

### 10.8 DNS / DHCP (Userspace)

- Kernel provides raw socket + packet socket for DHCP.
- systemd-resolved or Unbound for DNS in userspace.
- Not a kernel concern.

**Closed when:** iperf3 achieves line rate on 100GbE, TCP passes packetdrill tests, IPsec tunnel stable, nftables stateful NAT operational.

---

## 11. SECURITY MODEL

### 11.1 Scope
All security mechanisms from hardware to application layer.

### 11.2 Threat Model

**Threats addressed:**
- Unprivileged user escalation to root.
- Kernel exploits from userspace (syscall vulnerabilities).
- Driver compromise.
- Physical memory attacks (DMA, cold boot).
- Side-channel attacks (Spectre, Meltdown, MDS).
- Supply chain (unsigned code).
- Container escape.

### 11.3 Linux Security Module (LSM) Framework

- Hooks at all security-sensitive kernel operations.
- Multiple LSMs stackable.

**Implemented LSMs:**
1. **Capability (always enabled):** POSIX capabilities split root privileges into 38 capabilities.
2. **Landlock:** unprivileged sandboxing via ruleset file descriptors.
3. **SecComp:** system call filtering via BPF programs.
4. **AppArmor** (optional): path-based MAC.
5. **Custom LSM:** for hardware-specific policies.

### 11.4 Capabilities

Full POSIX capabilities implementation (CAP_CHOWN through CAP_CHECKPOINT_RESTORE).

Capability sets per thread: permitted, effective, inheritable, bounding, ambient.

No-new-privileges flag: `prctl(PR_SET_NO_NEW_PRIVS)` — prevents gaining capabilities via setuid/setcap.

### 11.5 SecComp

**Modes:**
- `SECCOMP_MODE_STRICT`: only read/write/exit/sigreturn allowed.
- `SECCOMP_MODE_FILTER`: BPF program filters syscalls.

**Filter actions:** `ALLOW`, `KILL_PROCESS`, `KILL_THREAD`, `TRAP`, `ERRNO`, `TRACE`, `LOG`.

SecComp filters inherited by children (unless `SECCOMP_FILTER_FLAG_NEW_LISTENER`).

### 11.6 Kernel Hardening

| Mechanism | Protection |
|---|---|
| KASLR | Randomize kernel base address |
| SMEP | Prevent kernel executing user pages |
| SMAP | Prevent kernel accessing user pages without guard |
| UMIP | Prevent userspace reading SGDT/SIDT/SLDT/SMSW/STR |
| Stack canaries | Detect stack buffer overflows |
| FORTIFY_SOURCE | Detect buffer overflows in string functions |
| CFI (Shadow Call Stack) | Prevent return address corruption |
| KASAN | Kernel address sanitizer (debug builds) |
| KCFI | Kernel control-flow integrity |
| Spectre mitigations | retpoline, IBRS, STIBP, IBPB, SSBD |
| Meltdown mitigation | KPTI (kernel page-table isolation) |
| MDS mitigation | VERW flush on return to userspace |

### 11.7 Cryptographic Subsystem (Crypto API)

**Algorithms (hardware-accelerated where available):**
- Symmetric: AES-128/256 (ECB/CBC/CTR/GCM/XTS), ChaCha20-Poly1305.
- Hash: SHA-256, SHA-384, SHA-512, SHA3-256, BLAKE2b, BLAKE3.
- MAC: HMAC, CMAC, GHASH, Poly1305.
- AEAD: AES-GCM, AES-CCM, ChaCha20-Poly1305.
- KDF: HKDF, PBKDF2, scrypt.
- Asymmetric: RSA-2048/4096, EC-DSA (P-256/P-384/P-521), Ed25519, X25519.
- RNG: DRBG (CTR/Hash/HMAC), getrandom() syscall.

**Hardware acceleration:** AES-NI (x86_64), ARMv8 Crypto Extension, RISC-V Zkn extension.

**Keyring subsystem:**
- Thread, process, session, user, persistent keyrings.
- Key types: symmetric, asymmetric (X.509 certificates), keyring, user, logon.
- TPM-backed keys: key material in TPM, operations via TPM command interface.

### 11.8 Secure Boot Chain

1. UEFI Secure Boot: firmware verifies bootloader signature.
2. Bootloader verifies kernel signature (Ed25519, embedded certificate).
3. Kernel verifies kernel modules (if `CONFIG_MODULE_SIG_FORCE`).
4. Kernel verifies initrd via dm-verity or IMA.
5. System partition: dm-verity with offline root hash in TPM PCR.

**IMA (Integrity Measurement Architecture):**
- Measures file hashes at execution/open time.
- Logs to TPM PCR[10].
- Policy: `measure` (log), `appraise` (verify), `audit` (log to audit subsystem).

### 11.9 Audit Subsystem

- Kernel audit framework: logs security-relevant events.
- Events: syscall execution (with args), file access, user auth, SE/AppArmor decisions.
- `auditd` userspace daemon reads from netlink socket, writes to log.
- Tamper-resistant log via remote audit server.

**Closed when:** CVE tests pass, kernel passes KSPP hardening checklist, SecComp verified with syzkaller, IMA+Secure Boot chain tested end-to-end.

---

## 12. VIRTUALIZATION & CONTAINERS

### 12.1 KVM (Kernel-based Virtual Machine)

**Scope:** Type-1 hypervisor functionality integrated in kernel.

**Hardware requirements:** Intel VMX or AMD SVM (x86_64); ARM VHE (ARM64); RISC-V H extension.

**KVM API (userspace interface):**
```
/dev/kvm → KVM_CREATE_VM → vm_fd → KVM_CREATE_VCPU → vcpu_fd
vcpu_fd → mmap() → kvm_run struct (shared memory for vcpu state)
KVM_RUN ioctl → enter guest
```

**Memory:** `KVM_SET_USER_MEMORY_REGION` maps host memory into guest physical address space.

**Devices:** virtio (paravirtual), vhost (kernel-side virtio backend for zero extra copy), VFIO (PCI passthrough).

**VMExit handling:** each VM exit reason handled: MMIO, PIO, CPUID, MSR, interrupts, EPT violations.

**QEMU / cloud-hypervisor:** userspace VMM using KVM API — not part of kernel.

### 12.2 Containers (Namespaces + Cgroups)

**Cgroups v2:**
- Unified hierarchy (one tree).
- Controllers: `cpu`, `memory`, `io`, `pids`, `rdma`, `hugetlb`, `cpuset`, `freezer`, `perf_event`.
- Interface: `/sys/fs/cgroup/` hierarchy.

**CPU controller:**
- `cpu.weight`: proportional share (1–10000).
- `cpu.max`: hard limit (`quota period`).
- `cpu.pressure`: PSI (Pressure Stall Information) metrics.

**Memory controller:**
- `memory.max`: hard limit — OOM kill on exceed.
- `memory.high`: soft limit — reclaim before reaching max.
- `memory.low`: protection from reclaim.
- `memory.swap.max`: swap limit.

**IO controller:**
- `io.weight`: proportional share per device.
- `io.max`: IOPS and bandwidth limit per device.
- `io.latency`: target latency (best-effort).

**Container runtime (not in kernel):** containerd, CRI-O use kernel namespaces + cgroups + seccomp + capabilities.

### 12.3 VFIO (Virtual Function I/O)

- Exposes PCI devices to userspace (for QEMU passthrough).
- IOMMU group isolation: device cannot DMA outside its group.
- `vfio-pci` driver unbinds device from native driver, binds to VFIO.
- `vfio_iommu_type1`: manages IOMMU mappings for userspace.

### 12.4 virtio

- Paravirtual device standard (OASIS spec).
- Devices: virtio-net, virtio-blk, virtio-scsi, virtio-gpu, virtio-input, virtio-fs, virtio-vsock.
- Transport: virtio-pci, virtio-mmio.
- virtqueue: split queue (legacy) and packed queue (modern).

**Closed when:** KVM boots Linux guest on all three host architectures; containers with full namespace isolation operational; cgroup v2 resource limits enforced; VFIO passthrough tested with NIC.

---

## 13. USERSPACE & ABI

### 13.1 C Standard Library (libc)

**Alternatives:**
1. **musl libc** — small, correct, static-link friendly. Missing GNU extensions.
2. **glibc** — full GNU compatibility, large, widely tested.
3. **custom libc** — maximum control, massive effort.

**Recommended:** glibc for primary ABI (maximum application compatibility) + musl for static binaries and containers.

**ABI stability contract:**
- Stable syscall numbers per architecture (never change).
- Stable struct layouts for kernel-exported types (no internal kernel structs in ABI).
- Symbol versioning in shared libraries.
- Deprecated symbols kept for minimum 2 major releases.

### 13.2 Dynamic Linker

- `/lib64/ld-linux-x86-64.so.2` (x86_64), `/lib/ld-linux-aarch64.so.1` (ARM64).
- Lazy binding default (`PLT` / `GOT`); `BIND_NOW` for security-critical binaries.
- `LD_PRELOAD`, `LD_LIBRARY_PATH` honored (disabled for setuid).
- RUNPATH over RPATH.
- Auditing hooks: `LD_AUDIT`.

### 13.3 POSIX Compliance

**Target:** POSIX.1-2024 (Issue 8).

**Required:**
- All mandatory interfaces.
- Real-time extensions (POSIX 1003.1b): aio, timers, semaphores, shared memory, message queues.
- Threads (POSIX 1003.1c): pthreads, attributes, TLS.
- Sockets (POSIX 1003.1g).

**Not implemented:** legacy XSI extensions deprecated in POSIX 2024.

### 13.4 Init System

**Alternatives:**
1. **SysVinit** — legacy, shell scripts, sequential.
2. **OpenRC** — parallel, dependency-based, no socket activation.
3. **systemd** — parallel, socket/D-Bus activation, journal, cgroups integration.

**Recommended:** systemd — tight integration with cgroups v2, D-Bus, socket activation, and modern desktop/server requirements.

**PID 1 responsibilities:**
- Mount essential filesystems.
- Start all services via unit files.
- Reap zombie processes.
- Handle system shutdown/reboot/suspend.
- Socket activation for lazy service start.

### 13.5 D-Bus

- Inter-process communication bus for system and session.
- System bus: privileged services (NetworkManager, logind, systemd).
- Session bus: desktop applications.
- Modern implementation: dbus-broker (not dbus-daemon).

### 13.6 Shell & Core Utilities

- **Shell:** bash (POSIX sh + extensions) + dash (lightweight /bin/sh).
- **Core utilities:** GNU coreutils (ls, cp, mv, cat, etc.) or busybox for embedded.
- **Text processing:** sed, awk (gawk), grep.
- **Build tools:** make, cmake, ninja.

**Closed when:** full POSIX test suite passes; glibc and musl both produce working binaries; dynamic linker correct under ldd, valgrind, address sanitizer.

---

## 14. TOOLCHAIN & BUILD SYSTEM

### 14.1 Compiler Toolchain

**Primary:** LLVM/Clang 18+ (all three architectures from single toolchain).
**Secondary:** GCC 14+ (for GCC-specific code compatibility).

**Components:**
- Clang (C/C++ frontend)
- LLVM (optimizer + backends for x86_64/AArch64/RISCV)
- lld (linker — faster than GNU ld, LTO-aware)
- llvm-ar, llvm-nm, llvm-objcopy, llvm-strip
- compiler-rt (runtime library: builtins, sanitizers, profile)
- libc++ (C++ standard library, optional — libstdc++ also supported)
- libc++abi, libunwind

**Kernel build:** uses Clang by default (LLVM=1). GCC fallback.

**Cross-compilation:** all three target architectures built from single x86_64 host via LLVM multi-target.

### 14.2 Build System

**Kernel:** Kbuild (Make-based, established, not replaced).

**Userspace packages:** CMake + Ninja (primary), Meson (secondary for GNOME stack).

**Custom build system for OS image:**
```
build/
  arch/         # arch-specific config
  packages/     # package build recipes
  rootfs/       # rootfs assembly
  image/        # disk image generation
  Makefile      # top-level orchestration
```

**Reproducible builds:**
- Locked toolchain version.
- Pinned package hashes.
- BUILD_DATE normalized.
- Binary artifacts bit-for-bit reproducible given same inputs.

### 14.3 Debugging Tools

- **GDB** with gdbserver for remote debugging.
- **LLDB** as alternative.
- **Kernel KGDB** over serial or network.
- **perf** for CPU profiling (sampling, tracing, hardware counters).
- **ftrace** kernel function tracer (in-kernel).
- **BPF-based tools:** bpftrace, bcc tools (execsnoop, opensnoop, tcpconnect, etc.).

**Closed when:** full kernel builds with Clang and GCC on all three targets; cross-compilation tested; reproducible builds verified.

---

## 15. PACKAGE, UPDATE & RECOVERY

### 15.1 Package Manager

**Alternatives:**
1. **RPM/DNF** — Red Hat ecosystem, rich dep resolution.
2. **DPKG/APT** — Debian ecosystem, widely known.
3. **pacman** — simple, fast, binary-focused.
4. **custom** — full control, large effort.

**Recommended:** Custom package manager with OSTree-based atomic updates (see below) for system packages + flatpak for user applications.

**Package format:**
```
package.pkg (tar.zst archive)
  MANIFEST    # metadata: name, version, arch, deps, files, checksums
  DATA/       # files to install
  HOOKS/      # pre-install, post-install, pre-remove, post-remove scripts
```

**Dependency resolution:** SAT solver (z3 or minisat) for correct dependency satisfaction.

### 15.2 Atomic Updates (OSTree)

- System root is an OSTree repository.
- Updates: pull new commit, deploy as new root, set bootloader default.
- Rollback: set bootloader to previous deployment.
- Never partial: system is either fully updated or not at all.
- `/etc` is mutable (3-way merge on update). `/var` is persistent.

**Boot entries:** two entries in bootloader (current + previous) for instant rollback.

### 15.3 Update Server

- Content-addressed object store (like OSTree remote).
- Delta updates: only changed objects transferred.
- TLS + signature verification on all downloaded content.
- Update policy: staged rollout (1% → 10% → 100%).

### 15.4 Recovery

**Recovery partition:**
- Separate partition with minimal OS image.
- Boots independently of main system.
- Capabilities: factory reset, OS reinstall, filesystem repair, network recovery.

**Recovery trigger:**
- Bootcount: if boot fails N consecutive times, boot into recovery.
- Explicit: recovery mode menu entry in bootloader.
- Remote: recovery mode via signed remote command (for fleet management).

**Closed when:** atomic update tested (apply → reboot → verify → rollback → verify); recovery boots independently; 10 consecutive failed updates handled gracefully.

---

## 16. OBSERVABILITY: LOGGING, TRACING, PROFILING

### 16.1 Logging

**Kernel log:**
- `printk` ring buffer, 4MB default.
- Log levels: EMERG, ALERT, CRIT, ERR, WARNING, NOTICE, INFO, DEBUG.
- `/dev/kmsg` for userspace access.
- `dmesg` utility.

**Userspace structured logging:**
- systemd Journal: binary, indexed, structured (key-value fields).
- `journalctl` for querying.
- Remote: journal → syslog-ng / rsyslog → GELF / Loki / Elasticsearch.

**Log levels:** EMERG (0) through DEBUG (7). Rate limiting per log origin.

### 16.2 Tracing

**Kernel tracing infrastructure:**
- **ftrace:** function tracer, function graph tracer, event tracing.
- **Tracepoints:** static instrumentation points in kernel code.
- **kprobes/uprobes:** dynamic instrumentation at any kernel/user address.
- **perf events:** hardware + software + tracepoint + kprobe events.

**eBPF tracing:**
- bpftrace: DTrace-like high-level tracing language.
- bcc: Python/C frontend to eBPF.
- libbpf: low-level eBPF CO-RE (Compile Once, Run Everywhere).

**User-visible trace interface:**
- `/sys/kernel/debug/tracing/` — tracefs.
- `perf record/report/stat/top`.
- `bpftrace -e 'tracepoint:syscalls:sys_enter_read { printf("%s\n", comm); }'`.

### 16.3 Profiling

**CPU profiling:**
- Sampling: `perf record -g -F 99 -p PID` — captures call stacks at 99Hz.
- Flame graphs: `perf script | stackcollapse-perf | flamegraph.pl`.
- Hardware counters: cycles, instructions, cache-misses, branch-misses.

**Memory profiling:**
- Heap: jemalloc / tcmalloc with profiling enabled.
- DRAM bandwidth/latency: Intel PCM, perf mem.
- `/proc/[pid]/smaps` for detailed per-VMA stats.

**I/O profiling:**
- `blktrace` / `blkparse` for block layer events.
- `iolatency` (bcc) for per-device latency histogram.
- `biotop` for top processes by I/O.

### 16.4 Metrics

- **Kernel:** `/proc/meminfo`, `/proc/stat`, `/proc/net/dev`, `/proc/diskstats`.
- **Userspace collection:** node_exporter (Prometheus) or collectd.
- **Scrape:** Prometheus → Grafana.
- **Alerting:** Alertmanager rules on CPU, memory, disk, network thresholds.

**Closed when:** full trace pipeline from kernel event to Grafana dashboard working; bpftrace programs load without error; flame graphs producible for any process.

---

## 17. SUBSYSTEM MAP

```
OS
├── Boot
│   ├── UEFI Bootloader (bootx)
│   │   ├── ELF Loader
│   │   ├── Signature Verifier
│   │   ├── Memory Map Acquisition
│   │   ├── GOP Framebuffer Init
│   │   └── ACPI RSDP Locator
│   └── Kernel Early Init (kmain)
│       ├── GDT/IDT Setup (x86_64)
│       ├── Exception Vector Setup (ARM64/RISC-V)
│       ├── Page Table Setup
│       └── SMP Bringup
├── Kernel
│   ├── Memory Management
│   │   ├── PMM (Buddy + PCP)
│   │   ├── VMM (VMA + Page Fault)
│   │   ├── KMA (SLUB)
│   │   ├── Swap + zswap
│   │   ├── THP / Huge Pages
│   │   └── Memory Protection (NX/SMEP/SMAP/PKU/MTE)
│   ├── Process & Thread
│   │   ├── Process Lifecycle (fork/exec/exit)
│   │   ├── Thread Model (1:1)
│   │   ├── Namespaces (PID/Mount/Net/UTS/IPC/User/Cgroup/Time)
│   │   ├── Job Control
│   │   ├── Signals
│   │   └── Syscall Dispatch
│   ├── Scheduler
│   │   ├── EEVDF (SCHED_NORMAL)
│   │   ├── SCHED_DEADLINE (EDF+CBS)
│   │   ├── SCHED_FIFO / SCHED_RR
│   │   ├── Load Balancer (NUMA-aware)
│   │   └── cpufreq (schedutil)
│   ├── IPC
│   │   ├── Pipes / FIFOs
│   │   ├── Unix Domain Sockets
│   │   ├── Shared Memory (POSIX + SysV + memfd)
│   │   ├── Semaphores + Futex
│   │   ├── Message Queues
│   │   ├── io_uring
│   │   └── eventfd / timerfd / signalfd
│   ├── Filesystem Stack
│   │   ├── VFS (Superblock/Inode/Dentry/File)
│   │   ├── Page Cache + Writeback
│   │   ├── ext4
│   │   ├── btrfs
│   │   ├── tmpfs
│   │   ├── FAT32 / exFAT
│   │   ├── procfs / sysfs / devtmpfs
│   │   ├── FUSE
│   │   ├── fscrypt
│   │   └── fsverity
│   ├── Driver Model
│   │   ├── PCI/PCIe (ECAM, MSI-X, SR-IOV, AER)
│   │   ├── USB (xHCI, USB4)
│   │   ├── Platform Bus (DT-based)
│   │   ├── I2C / SPI / UART / GPIO
│   │   ├── Interrupt Management (APIC/GIC/PLIC)
│   │   ├── DMA + IOMMU
│   │   ├── Storage (NVMe, AHCI, blk-mq, dm)
│   │   ├── Network Drivers (NAPI, XDP, RSS)
│   │   ├── GPU/DRM (KMS, GEM, fences)
│   │   └── Power Management (runtime PM, suspend, thermal)
│   ├── Network Stack
│   │   ├── Socket Layer
│   │   ├── TCP (CUBIC/BBR/RACK, TFO, MPTCP)
│   │   ├── UDP / UDP-Lite
│   │   ├── IPv4 / IPv6 (dual-stack)
│   │   ├── ICMP / ICMPv6 / NDP
│   │   ├── SCTP
│   │   ├── IPsec (xfrm, AH, ESP)
│   │   ├── Netfilter / nftables / conntrack
│   │   ├── Routing (FIB, policy, ECMP)
│   │   └── XDP / eBPF / AF_XDP
│   ├── Security
│   │   ├── LSM Framework
│   │   ├── Capabilities
│   │   ├── SecComp (BPF filters)
│   │   ├── Landlock
│   │   ├── AppArmor (optional)
│   │   ├── Kernel Hardening (KASLR/SMEP/SMAP/CFI/Spectre)
│   │   ├── Crypto API (algorithms + keyring)
│   │   ├── Secure Boot Chain (UEFI → kernel → modules → rootfs)
│   │   ├── IMA / Appraise
│   │   └── Audit Subsystem
│   ├── Virtualization
│   │   ├── KVM (VMX/SVM/VHE/H-ext)
│   │   ├── Cgroups v2 (cpu/memory/io/pids)
│   │   ├── VFIO (PCI passthrough)
│   │   └── virtio (net/blk/gpu/fs/vsock)
│   └── Observability
│       ├── printk / kmsg
│       ├── ftrace / tracepoints / kprobes / uprobes
│       ├── eBPF (bpftrace / libbpf / bcc)
│       ├── perf events
│       └── PSI (Pressure Stall Info)
└── Userspace
    ├── libc (glibc + musl)
    ├── Dynamic Linker
    ├── Init (systemd)
    ├── D-Bus (dbus-broker)
    ├── Package Manager + OSTree
    ├── Recovery System
    ├── Toolchain (LLVM/Clang + GCC)
    └── Core Utilities (coreutils, bash)
```

---

## 18. IMPLEMENTATION ROADMAP

### Phase 1: Foundation (Months 1–4)

**Goal:** Boot to kernel shell on x86_64.

1. UEFI bootloader (`bootx`) — ELF loading, ACPI, memory map, framebuffer.
2. Kernel early init — GDT, IDT, page tables, BSS clear, stack setup.
3. PMM — buddy allocator, zones, basic alloc/free.
4. KMA — SLUB allocator on top of PMM.
5. VMM — kernel address space, vmalloc.
6. Serial UART driver — early `printk`.
7. Interrupt controller — APIC (x86_64), basic IDT handlers.
8. Timer — HPET or TSC-based `udelay`, `msleep`.
9. Basic process/thread model — kernel threads only.
10. Scheduler — minimal round-robin, no SMP.

**Exit criteria:** kernel boots, runs kernel threads, `printk` works, no memory leaks in KMA.

### Phase 2: Core Kernel (Months 5–9)

**Goal:** Full kernel subsystems, single-CPU, no userspace.

1. Full VMM — VMA, page faults, mmap, CoW.
2. Syscall dispatch — all entry points for x86_64.
3. SMP — AP bringup, per-CPU data, IPI, spinlocks, RCU.
4. EEVDF scheduler — replace round-robin, load balancer.
5. Namespace infrastructure — PID, Mount, UTS.
6. VFS — superblock/inode/dentry/file, page cache.
7. tmpfs — needed for initrd mount.
8. initrd loading and mounting.
9. PCI/PCIe enumeration — ECAM, MSI/MSI-X.
10. NVMe driver — basic block I/O.
11. Basic network driver — single NIC.

**Exit criteria:** mounts initrd, runs first userspace ELF binary, NVMe readable, TCP ping-pong works.

### Phase 3: Userspace Foundation (Months 10–14)

**Goal:** Full POSIX userspace, shell, package manager.

1. All 350 syscalls implemented.
2. glibc port — dynamic linker working.
3. Fork, exec, wait, signals — full POSIX process model.
4. Full namespace support (all 8 types).
5. Cgroups v2 — cpu, memory, io controllers.
6. ext4 read/write.
7. devtmpfs + udev.
8. Unix domain sockets.
9. Full TCP/IP stack — IPv4 + IPv6.
10. systemd port — boots to multi-user target.
11. Package manager MVP — install, remove, upgrade.
12. OSTree atomic update base.
13. SSH (openssh) — remote access.

**Exit criteria:** multi-user system, SSH login, package install, full shell environment.

### Phase 4: Security Hardening (Months 15–18)

**Goal:** Production security baseline.

1. All kernel hardening flags (KASLR, SMEP, SMAP, KPTI, CFI, Spectre mitigations).
2. SecComp filters on all system services.
3. Capabilities — all services drop to minimum caps.
4. LSM — Landlock + AppArmor policies.
5. IMA — measure all executed files.
6. Secure Boot chain — end-to-end.
7. Crypto API — all algorithms, hardware acceleration.
8. Keyring + TPM integration.
9. Audit subsystem.
10. fscrypt on user data partition.
11. dm-verity on system partition.

**Exit criteria:** KSPP hardening checklist pass; Secure Boot + dm-verity verified; audit logs complete; CVE test suite clean.

### Phase 5: ARM64 & RISC-V Ports (Months 19–22)

**Goal:** All three architectures at parity.

1. ARM64 early init — MMU, exception vectors, GICv3.
2. ARM64 Device Tree parsing.
3. ARM64 full driver support.
4. ARM64 KVM (VHE).
5. RISC-V 64 early init — Sv48 paging, PLIC, CLINT.
6. RISC-V Device Tree parsing.
7. RISC-V full driver support.
8. Cross-compilation pipeline for all three.
9. CI: boot tests on QEMU for all three architectures on every commit.

**Exit criteria:** identical test suite pass rate on x86_64, ARM64, RISC-V.

### Phase 6: Virtualization & Containers (Months 23–26)

**Goal:** Full container and VM support.

1. KVM — full VM lifecycle, live migration.
2. virtio devices — net, blk, fs, gpu.
3. VFIO — PCI passthrough.
4. vhost — kernel-side virtio backend.
5. Container runtime integration (containerd).
6. Full cgroup v2 resource enforcement.
7. Network namespaces + veth + bridge + NAT.
8. OCI runtime compliance.

**Exit criteria:** Docker/containerd runs containers; QEMU boots VMs on KVM; resource limits enforced; container isolation verified.

### Phase 7: Observability & Production Readiness (Months 27–30)

**Goal:** Full observability stack, production deployment.

1. Full eBPF subsystem — verifier, JIT for all three architectures.
2. bpftrace working on all architectures.
3. perf events + flame graphs.
4. systemd Journal → remote log aggregation.
5. Prometheus node_exporter + Grafana dashboards.
6. PSI metrics.
7. Crash dump (kdump/kexec) — capture kernel crash, write to disk.
8. Recovery partition — factory reset, reinstall.
9. Staged update rollout system.
10. 30-day continuous integration soak — automated boot/stress/security tests.
11. Performance benchmarks — iperf3 line rate, fio NVMe, sysbench CPU.

**Exit criteria:** 99.9% uptime in 30-day soak; full observability pipeline; rollback tested; all benchmarks at >90% of Linux baseline.

---

*Document version 1.0.0 — Complete specification. All branches closed. No open-ended sections.*
