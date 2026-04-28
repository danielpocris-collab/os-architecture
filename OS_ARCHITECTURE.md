# AXON-OS — Specificație de Arhitectură (Production-Grade, 2026+)

> Document tehnic master. Codename intern al sistemului: **AXON**.
> Scope: sistem de operare 64-bit pentru x86_64, ARM64, RISC-V64, construit de la zero, production-grade, fără compromisuri MVP / toy / hobby.
> Versiune document: 1.0 (în curs de scriere pe părți).
> Limba: română tehnică.

---

## 0. Convenții ale documentului

- **MUST / MUST NOT / SHOULD / MAY** se folosesc în sensul RFC 2119.
- Fiecare ramură tehnică este descrisă pe șablon fix:
  1. Scop exact
  2. Responsabilități
  3. Sub-sisteme interne
  4. Sub-sub-sisteme interne
  5. Interfețe publice și private
  6. Structuri de date principale
  7. Algoritmi recomandați
  8. Fluxuri de execuție
  9. Stări posibile
  10. Politici de securitate
  11. Politici de eroare și recovery
  12. Dependințe
  13. Limite de design
  14. Edge cases
  15. Teste necesare
  16. Criterii de producție (DoD — Definition of Done)
  17. Ce NU trebuie implementat
  18. Condiții de închidere a ramurii
- O ramură este **închisă** când toate cele 18 puncte sunt completate, toate testele de la (15) trec, criteriile (16) sunt satisfăcute integral, și nu există referințe „TODO", „etc.", „vezi mai târziu" în textul ramurii.
- Unde există variante alternative, sunt enumerate, comparate, una recomandată, cu justificare.
- Toate stivele de protocol și formatele binare sunt **little-endian-first**, dar cu suport explicit pentru big-endian la nivel de I/O atunci când protocolul (rețea, dispozitive externe) o cere.
- Toate timpii sunt **TAI monotonic** intern; UTC este vedere derivată.
- Toate dimensiunile de buffer sunt explicite, nu „implicite din platformă".

---

## 1. Tabla de cuprins (master)

**Partea I — Principii globale**
- 1.1 Filosofia de design
- 1.2 Modelul de încredere și amenințare (threat model)
- 1.3 Arhitectura macro: framekernel cu izolare în spațiu de adrese
- 1.4 Limbaje și reguli de implementare
- 1.5 Modelul de versionare, ABI și compatibilitate

**Partea II — Boot & Early Init**
- 2.1 Lanțul de boot (firmware → bootloader → kernel)
- 2.2 Bootloader AXON-Boot
- 2.3 Early init (pre-MMU, pre-SMP)
- 2.4 Handoff către kernel
- 2.5 Measured boot, attestation, Secure Boot

**Partea III — Kernel Core**
- 3.1 Hardware Abstraction Layer (HAL) per arh
- 3.2 Memory Management (PMM, VMM, KASAN, KMSAN, slab)
- 3.3 Process / Thread / Task Model
- 3.4 Scheduler (CFS-class + sched_ext-class BPF)
- 3.5 IPC (synchronous calls, async channels, shared memory regions)
- 3.6 Capability subsystem
- 3.7 Time, timers, clocksources
- 3.8 Interrupts, IRQ routing, MSI/MSI-X, GIC, PLIC, APIC
- 3.9 SMP, NUMA, CPU hotplug, energy model
- 3.10 Kernel object model & handle table

**Partea IV — Driver Model**
- 4.1 Driver framework (user-mode by default, kernel-mode privileged)
- 4.2 Bus subsystems (PCIe, USB, NVMe, Virtio, MMIO, I2C, SPI, GPIO)
- 4.3 Device tree / ACPI / SMBIOS
- 4.4 Power management & DVFS
- 4.5 Hot-plug & live driver replacement
- 4.6 Driver SDK (Rust-first, C-compatible)

**Partea V — Filesystem Stack**
- 5.1 VFS layer
- 5.2 Local FS: AXFS (default), ext4-compat, XFS-compat, exFAT, ISO9660, UDF
- 5.3 Network FS: NFSv4.2, SMB3.1.1, 9P2000.L, AXFS-net
- 5.4 Pseudo FS: procfs, sysfs, devfs, ramfs, tmpfs, cgroupfs
- 5.5 Storage stack: block layer, multi-queue, NVMe, NVMe-oF, CXL memory tiering
- 5.6 Volume management, snapshots, encryption-at-rest

**Partea VI — Network Stack**
- 6.1 NIC layer & XDP-equivalent fast path
- 6.2 L2 (Ethernet, VLAN, bridge, bond)
- 6.3 L3 (IPv6-first, IPv4 dual-stack, segment routing SRv6)
- 6.4 L4 (TCP-BBRv3, UDP, QUIC, SCTP)
- 6.5 Sockets & io_uring-style async
- 6.6 Netfilter-equivalent firewall (eBPF-class)
- 6.7 TLS 1.3 + post-quantum (ML-KEM hybrid), kTLS offload
- 6.8 Routing daemons API, RDMA, DPDK-class user fast path

**Partea VII — Security Model**
- 7.1 Capability-based access control
- 7.2 Mandatory Access Control (label-based)
- 7.3 Sandboxing & seccomp-equivalent
- 7.4 Cryptography stack (FIPS-aligned + PQC)
- 7.5 Key management (TPM 2.0, fTPM, Pluton-class, AMD ASP, ARM RoT)
- 7.6 Confidential computing (TDX, SEV-SNP, ARM CCA, RISC-V CoVE)
- 7.7 Audit, integrity (IMA-class), measured boot continuum
- 7.8 Vulnerability response & coordinated disclosure pipeline

**Partea VIII — Userspace**
- 8.1 libax (libc-class): Rust core + C ABI compat (POSIX-2024 superset)
- 8.2 PAL (Platform Abstraction Layer) pentru ELF & PE/COFF
- 8.3 Init system (axinit) — service supervisor
- 8.4 Session, login, multi-user, multi-seat
- 8.5 Display stack (Wayland-class compositor, headless server mode)
- 8.6 Audio stack (low-latency pipeline, USB-Audio, BT-Audio)
- 8.7 Input stack (libinput-class)
- 8.8 Internationalization, locale, time zones, IDN

**Partea IX — Compatibility & ABI**
- 9.1 Native ABI (AXON-ABI)
- 9.2 Linux ABI compat layer (syscall translation)
- 9.3 Windows PE/COFF compat layer (Win32-subset)
- 9.4 POSIX certification path
- 9.5 Container runtime (OCI-compatible)
- 9.6 WASI runtime (WebAssembly host)

**Partea X — Toolchain**
- 10.1 Compiler stack (LLVM-based, Rust + C/C++ + Go-compat)
- 10.2 Linker (lld-fork), static & dynamic
- 10.3 Debug formats (DWARF5, CodeView import)
- 10.4 Sanitizers (ASan, TSan, MSan, UBSan, KASAN, KCSAN)
- 10.5 SDK & headers
- 10.6 Cross-build matrix

**Partea XI — Build / Packaging / Update / Recovery**
- 11.1 Reproducible build system (axbuild)
- 11.2 Package format (axpkg) & signing
- 11.3 Repository & mirror protocol
- 11.4 A/B image updates + delta + rollback
- 11.5 Recovery partition & rescue shell
- 11.6 Factory reset & secure wipe

**Partea XII — Virtualizare**
- 12.1 Type-1 hypervisor mode (axhv)
- 12.2 Type-2 user-mode VMM
- 12.3 Paravirt drivers (virtio-class)
- 12.4 Confidential VM host & guest
- 12.5 Live migration

**Partea XIII — Observability**
- 13.1 Logging (structured, persistent, signed)
- 13.2 Tracing (USDT-class, kernel tracepoints, eBPF tracing)
- 13.3 Profiling (perf-class, sampled & instrumented)
- 13.4 Metrics (OpenTelemetry-native)
- 13.5 Crash dump & coredump pipeline
- 13.6 Live debugging (kgdb-class, user-mode gdbserver)

**Partea XIV — Testing & Quality Gates**
- 14.1 Unit, integration, system, fuzz, property-based
- 14.2 Hardware-in-the-loop labs
- 14.3 Compliance (POSIX, FIPS, Common Criteria EAL4+ target)
- 14.4 Performance regression gates

**Partea XV — Hartă globală + Roadmap de implementare**

---

# Partea I — Principii globale

## 1.1 Filosofia de design

### Scop exact
Definirea axiomelor care guvernează toate deciziile arhitecturale ulterioare. Orice conflict între o decizie locală și o axiomă globală se rezolvă în favoarea axiomei.

### Axiome
1. **Memory safety prin construcție.** Tot codul nou — kernel și userspace — se scrie în Rust (ediția 2024+) cu `unsafe` permis numai în module marcate explicit, aprobate prin review de doi reviewers, și acoperite de sanitizers (KASAN, KCSAN, MIRI pe testele unit). C este permis numai în (a) shim-uri ABI, (b) wrappere către hardware care nu au binding Rust validat, (c) cod portat dintr-un proiect upstream (compat layer).
2. **Capability-first.** Nicio resursă (fișier, soclu, pagină de memorie partajată, IPC channel, device node) nu este accesibilă prin nume global ambient. Accesul cere o **capabilitate** (handle neprivilegiabil, neforjabil, transferabil controlat). Nu există `root` ca identitate omnipotentă; există roluri care colectează capabilități.
3. **Least privilege la nivel de proces.** Un proces pornește cu setul minim de capabilități declarate în manifestul său (axmanifest). Drop-uri ulterioare sunt permise; escalada cere o operație IPC explicită către Capability Broker, care decide pe baza politicii.
4. **Async-first I/O.** Toate syscall-urile blocante au un dual asincron prin coada `axring` (succesor de design față de io_uring, vezi 3.5 și 6.5). Codul kernel nu blochează thread-uri pentru I/O; folosește continuații.
5. **Determinism reproductibil.** Build-ul, image-ul, layout-ul de adrese (cu ASLR seed-at-boot, dar log-at-boot pentru reproducere debug), semnăturile și hash-urile sunt deterministe. Două build-uri identice ale aceluiași commit pe aceeași toolchain produc artefacte bit-identice.
6. **Observability ne-opțională.** Logging structurat, tracing și metrics sunt parte a ABI-ului, nu add-on. Nu există modul „silent în producție"; există niveluri și sampling.
7. **Crypto-agile.** Toate primitivele criptografice sunt referite prin algoritm-ID, nu hard-coded. Tranziția la PQC (ML-KEM, ML-DSA, SLH-DSA) este nativă, hibridă cu X25519/Ed25519 până în 2030, apoi PQC-only opțional per policy.
8. **Confidential-by-default-capable.** Kernelul rulează nativ atât pe metal cât și ca guest TDX / SEV-SNP / CCA-Realm / CoVE-TVM, fără ramuri de cod separate; diferența e doar în init și attestation.
9. **No global mutable singletons.** Fiecare subsistem este un obiect cu lifecycle explicit, injectat în consumatorii săi. Nu există `extern` mutables în kernel.
10. **Fail-stop la nivel de subsistem, fail-soft la nivel de sistem.** Un driver care intră în stare invalidă este oprit și restartat; sistemul continuă cu funcționalitate degradată anunțată explicit.
11. **No backwards-compat hacks în nucleu.** Compatibilitatea Linux/Windows trăiește în compat layers izolate (Partea IX), nu pătrunde în kernel core.
12. **64-bit only, forever.** Nu există suport 32-bit în kernel, drivere, libc, toolchain target. Codul condițional `#[cfg(target_pointer_width = "32")]` este o eroare de build.

### Anti-axiome (ce NU acceptăm ca principiu)
- „Performance înainte de safety." Respins; safety este precondiție, performance se obține în interiorul ei.
- „Compatibilitate la nivel binar cu un OS existent ca scop primar." Respins; este produs lateral al compat layers.
- „Un singur limbaj rezolvă totul." Respins; Rust este default, dar există limite (vezi 1.4).

### Ce NU trebuie implementat aici
- Detalii de subsistem — aparțin părților III+.
- Marketing, comparații cu sisteme concurente.

### Condiții de închidere a ramurii 1.1
- Toate axiomele numerotate de la 1 la 12 sunt formulate fără ambiguitate.
- Există cel puțin un test sau gate automat în CI care verifică fiecare axiomă falsificabilă (ex: gate de „no global mutable in kernel" implementat ca lint custom).
- Un document „Architectural Decision Record" (ADR) este creat pentru fiecare axiomă, cu data, autorul, alternativele respinse.

---

## 1.2 Modelul de încredere și amenințare

### Scop exact
A defini ce considerăm trusted, untrusted, și ce atacuri trebuie să reziste în fiecare zonă. Toate deciziile de securitate ulterioare se referă la acest model.

### Zone de încredere (TCB tiers)
- **T0 — Hardware root of trust.** CPU + RoT (TPM 2.0 / Pluton / AMD ASP / ARM TrustZone RoT / RISC-V Zkr+RoT). Considerat trusted; compromisul T0 = compromis total, în afara scope-ului OS-ului.
- **T1 — Firmware.** UEFI / coreboot / OpenSBI. Verificat la boot prin lanț de semnături ancorat în T0. Compromis T1 = atestare invalidă, OS refuză să continue în mod „Verified Mode".
- **T2 — Bootloader AXON-Boot.** Semnat, măsurat în PCR-uri / equivalent.
- **T3 — Kernel core (hipervizor / framekernel privilegiat).**
- **T4 — System services privilegiate (Capability Broker, axinit, key services, attestation agent).** Rulează în userspace, dar cu capabilități extinse.
- **T5 — Drivere user-mode și servicii sistem normale.** Izolate prin spațiu de adrese, privilegii minime.
- **T6 — Aplicații user.**
- **T7 — Cod neîncrezut sandbox-uit (WASM, container neprivilegiat, plugin browser).**

Regulă: codul dintr-un tier inferior **niciodată** nu poate să forțeze cod dintr-un tier superior să-i acorde mai multe drepturi decât policy-ul T4 permite.

### Adversari modelați
- **A1 — Atacator local neprivilegiat (T6).** Vrea escaladare la T5/T4. Sistemul rezistă prin capability isolation, KASLR, CFI, shadow stack, privesc-zero policy.
- **A2 — Atacator remote pre-auth (rețea).** Vrea RCE în servicii expuse. Sistem rezistă prin parser hardening, sandbox per-connection, mTLS-only services, network namespace per-service.
- **A3 — Atacator cu cod malițios într-o aplicație instalată (T6 cu manifest aprobat).** Vrea să acceseze date ale altui T6. Capability isolation, no ambient FS, per-app data store.
- **A4 — Atacator cu acces fizic temporar (laptop furat, evil-maid).** Sistem rezistă prin full-disk encryption legată de T0, measured boot, refuz auto-unlock fără PIN/biometrie + atestare.
- **A5 — Atacator de furnizor cloud (host malițios pentru un VM).** Sistem rezistă prin confidential computing (TDX/SEV-SNP/CCA/CoVE), memory encryption, attestation remote.
- **A6 — Atacator cu acces fizic îndelungat și echipament (DPA, fault injection, decap).** **Out-of-scope** la nivel OS; mitigarea aparține hardware-ului T0.
- **A7 — Atacator post-cuantic (recordat-acum-decriptat-mai-târziu).** Sistem rezistă prin PQC hibrid pentru toate canalele de date persistente sau cu confidențialitate pe termen lung (>5 ani).
- **A8 — Insider cu acces la build pipeline.** Mitigare prin reproducible builds, two-person rule pentru semnături release, transparență (rekor-class log).
- **A9 — Supply chain (dependență compromisă).** SBOM obligatoriu, dependency pinning cu hash, vendoring pentru dependențe critice, audit periodic.
- **A10 — Side-channel (Spectre/Meltdown-class, MDS, RowHammer, port-contention).** Mitigare prin: page-table isolation per process domain, SMT-aware scheduling pentru sensitive workloads (separate-core policy), DRAM ECC + refresh policy, mitigation runtime configurable per CPU vendor advisory.

### Out of scope
- Atacuri quantum pe T0 hardware keys (responsabilitatea producătorului HW).
- Coerciție umană („rubber-hose cryptanalysis").
- Atacuri pe canalul de alimentare la nivel de tranzistor.

### Condiții de închidere a ramurii 1.2
- Fiecare tier T0–T7 are un document scris cu intrările și ieșirile sale de încredere.
- Fiecare adversar A1–A10 are listat cel puțin un control de securitate concret, referit prin secțiunea care îl implementează.
- Există un „STRIDE-per-component" tabel pentru toate componentele de la 3.x în sus (creat ulterior, dar gate de release).

---

## 1.3 Arhitectura macro: framekernel cu izolare în spațiu de adrese

### Scop exact
A alege și fixa modelul fundamental: monolitic, microkernel pur, hibrid, framekernel, exokernel, unikernel. Decizia este definitorie pentru toate părțile următoare.

### Variante analizate

| Variantă | Pro | Contra | Verdict |
|---|---|---|---|
| Monolitic clasic (Linux-style) | performanță, ecosistem | TCB enorm, drivere kernel-mode, exploatabilitate | respins |
| Microkernel pur (L4-class, seL4) | TCB minim, izolare | overhead IPC, complexitate ABI, ecosistem mic | respins ca model unic |
| Hibrid (XNU-style) | compromis | moștenește slăbiciuni din ambele | respins |
| Exokernel | flexibilitate maximă | abstractizare slabă, hard de standardizat | respins |
| Unikernel | mic, rapid | un singur app, neportabil ca OS general | respins ca model unic |
| **Framekernel (Asterinas-class)** | TCB mic în partea „verificabilă", performanță aproape de monolitic, drivere izolate, safe-Rust scheduler și fs core | model nou, ecosistem mic, dar adoptabil | **ales** |

### Decizia
**Framekernel.** Definiție AXON: un kernel cu două straturi clar separate:
- **OSTD (OS Standard) layer** — strict `unsafe`-ul minimal posibil, scrie primitivele fundamentale (paginare, switch de context, IPC, capabilități, atomic ops). Codul aici este auditat exhaustiv, formal-verifiable target pe perimetru critic (proof în Coq/Lean pentru subseturi).
- **Service layer** — pure safe Rust: scheduler policies, VFS, network stack, drivere kernel-resident (numai cele care MUST stay in kernel: IRQ dispatch, timer, MMU). Trăiește în același spațiu de adrese cu OSTD pentru performanță, dar este verificat de compilator să nu folosească `unsafe`.
- **User-mode services** — driver framework, fs implementations, network protocols complexe (TCP-stack opțional userspace), display, audio: rulează în T5, comunică prin axring + capability handles.

### Sub-sisteme care MUST rămâne în kernel
- MMU & paging
- Scheduler core (dispatch, run queue), policies pot fi BPF user-defined (vezi 3.4)
- IPC primitive (axring, axport)
- Capability table
- Interrupt routing
- Timer & clock
- Loader-ul de imagine executabilă (ELF/PE) la nivel de mapping inițial — parsarea full a header-elor se face **userspace** într-un service izolat, kernelul primește doar layout-ul validat
- Hipervizor primitives (Partea XII), opțional încărcate

### Sub-sisteme care MUST rula userspace
- Drivere de rețea, storage, USB, GPU, audio, input (toate)
- Filesystem-uri (cu o excepție: cache-ul de pagini și block layer rămân în kernel pentru perf; fs-ul în sine — în userspace, pe model FUSE-class dar cu zero-copy)
- Stack-ul de rețea complet de la L3 în sus (L2 NIC ring poll este în kernel)
- Compositor grafic, audio server
- Init, login, package manager

### Justificare alegere framekernel
Date 2025–2026: Asterinas demonstrează că această topologie oferă performanță în 2–8% diferență față de Linux pe workloads server, cu un TCB de safe-Rust de ~100k LOC (vs. >25M LOC kernel Linux). Combinat cu izolarea drivere-userspace (Redox-style) și cu capabilities (seL4-style), AXON minimizează simultan TCB și cost IPC.

### Condiții de închidere a ramurii 1.3
- Lista exhaustivă de subsisteme kernel vs userspace este congelată (vezi 3.x și 4.x — orice adăugare cere ADR).
- Există un instrument de build care numără linii `unsafe` în OSTD și rejectează PR-ul dacă crește.
- Există un test care verifică că nu există `unsafe` în service layer (lint `forbid(unsafe_code)` la nivel de crate).

---

## 1.4 Limbaje și reguli de implementare

### Limbaje permise
- **Rust 2024+** — default pentru tot codul nou. Toolchain bootstrapped local (vezi Partea X), nu depindem de canalul stable upstream pentru build de release.
- **C17** — permis în: shim-uri ABI (compat layers), porturi `libc` legacy în compat, headere publice pentru consumatori C ai SDK-ului.
- **Assembly (per arh)** — permis în: trampoline boot, switch context, vector tables, atomic primitives nemapate de Rust intrinsics, crypto core (constant-time).
- **C++20** — permis numai în compat layer pentru a rula aplicații existente; nu în kernel, nu în userspace nou.
- **Zig** — interzis în nucleu; permis în tooling auxiliar.
- **Go, Python, JavaScript/TypeScript** — interzise în kernel și T4. Permise în userspace, tooling, aplicații.

### Reguli generale
- `unsafe` Rust: doar în crate-uri marcate `axon-unsafe-allowed` în Cargo metadata. Fiecare bloc `unsafe` cere comentariu `// SAFETY:` care enumeră invarianții menținuți. Lint custom blochează `unsafe` fără comentariu.
- Panic: kernelul folosește `panic = "abort"`. Userspace T4 — la fel. Userspace T5+ — `panic = "unwind"` permis.
- `alloc`-free în OSTD core (no-heap în path-urile de IRQ și switch context).
- FFI: numai prin headere autogenerate de `cbindgen` / `bindgen`; nu se scriu manual.

### Stil
- `rustfmt` cu config fix, gate CI.
- `clippy` la nivel `deny(warnings)` pentru întreg arborele.
- `cargo-deny` pentru licențe (allowed: MIT, Apache-2.0, BSD-3-Clause, ISC, MPL-2.0, MIT-0; denied: GPL în orice variantă pentru cod în kernel/userspace shipped — GPL permis numai în tooling extern).

### Ce NU se face
- Nu se folosește `std::collections` în kernel — există `axcollections`.
- Nu se folosește `tokio` în kernel — există `axexec`.
- Nu se folosește `serde` în path-uri hot — se folosește `axwire` (zero-copy).

### Condiții de închidere a ramurii 1.4
- Toolchain-ul pinned (commit hash exact LLVM, Rust) este consemnat în `toolchain.lock`.
- CI verifică toate regulile prin lints custom.
- Documentul `CONTRIBUTING.md` reflectă punct cu punct aceste reguli.

---

## 1.5 Versionare, ABI, compatibilitate

### Schema de versionare
- Versiune produs: `MAJOR.MINOR.PATCH` semantic.
- Versiune ABI: `ABI-N` (entire număr). ABI-uri schimbă rar; coexistă maxim 2 ABI live (ABI-N și ABI-(N-1)) timp de o release-major.
- Versiune syscall: numbers stabile per ABI; deprecated syscalls returnează `ENOSYS_DEPRECATED` într-o fereastră tranzitorie.
- Versiune package format `axpkg`: separat versionat, garantat backwards-readable timp de 2 majors.

### Tipuri de compatibilitate
- **Source compat (SDK)** — garantată pe MINOR.
- **Binary compat (ABI)** — garantată pe MAJOR.
- **On-disk format compat (FS, package, image)** — garantată pe 2 MAJORS.
- **Network protocol compat** — fiecare protocol propriu are versiune negociată; serverul AXON rulează „N" și acceptă „N-1".

### Promisiuni explicite
- Kernelul nu schimbă semantica unui syscall existent fără număr nou.
- ELF AXON-native rulează pe orice kernel cu ABI compatibil.
- PE/COFF compat layer (Partea IX) nu este parte din ABI core; poate evolua independent.

### Promisiuni explicit NEFĂCUTE
- Nu garantăm compat la nivel de format de log binar între MINORs (logul are auto-descriere prin schema embedded).
- Nu garantăm compat la nivel de internal driver IPC (driverele și serviciile lor se versionează împreună).

### Condiții de închidere a ramurii 1.5
- Tabel complet de „ABI surfaces" cu owner per fiecare.
- Tooling `axabi-check` rulează în CI și diff-ează ABI-ul față de baseline-ul ultimei MAJOR.

---

# Partea II — Boot & Early Init

## 2.1 Lanțul de boot

### Scop exact
A defini, pas cu pas, drumul de la pornirea hardware-ului până la primul proces userspace (`axinit`), cu garanții de integritate verificabile la fiecare pas.

### Lanțul (per arh, abstractizat)
1. **Power-on / RoT.** CPU pornește în mod definit de arh. RoT (TPM/Pluton/ASP/RMM/Zkr+RoT) măsoară firmware-ul.
2. **Firmware.** UEFI 2.10+ pe x86_64 și ARM64. OpenSBI v1.5+ pe RISC-V64. Coreboot acceptat alternativ pe x86_64 dacă urmat de un payload UEFI sau de bootloaderul AXON-Boot direct.
3. **AXON-Boot.** Bootloader propriu (vezi 2.2). Verifică semnătura kernelului (Ed25519 + ML-DSA hibrid), încarcă în memorie, măsoară în PCR-uri (sau echivalent), pregătește handoff structure.
4. **Kernel early entry.** Pre-MMU stub per-arh (assembly minimal), apoi salt în Rust early init.
5. **Kernel early init.** Setează identitate-mapping minimal, parsează handoff, construiește page tables pentru kernel proper, activează MMU în mod final.
6. **Kernel mid init.** Pornește subsisteme: PMM, VMM, scheduler core, IRQ controller, timer, console.
7. **SMP bring-up.** AP-urile (application processors) sunt aduse online una câte una; fiecare validează propria atestare (pe TDX/SEV-SNP/CCA: validează vCPU-ul).
8. **Kernel late init.** Pornește IPC, capability table root, virtual filesystem root, încarcă initramfs.
9. **Init handoff.** Kernel mapează `axinit` (din initramfs) ca primul user process cu UID=system, capabilities root-set, predă controlul.
10. **axinit.** Montează rootfs final, pornește servicii din `service.d/` în ordinea declarațiilor `requires:`/`after:`.
11. **Login / target boot.** După atingerea targetului `multi-user` sau `graphical`, sistemul este considerat „ready".

### Stări posibile pe parcurs
`POWERED_OFF → ROT_MEASURED → FW_LOADED → BOOTLOADER_RUNNING → KERNEL_HANDOFF → EARLY_INIT → MID_INIT → SMP_UP → LATE_INIT → INIT_USERSPACE → MULTI_USER → GRAPHICAL_USER`

Fiecare tranziție are un PCR / event log entry corespondent.

### Politici de eroare
- Eșec verificare semnătură kernel: bootloader intră în „Recovery prompt" (vezi 11.5), nu boot.
- Eșec parsare handoff: kernel emite cod de eroare via debug port (UART/IPMI/SoL) și halt.
- Eșec SMP bring-up al unui AP: continuăm cu N-1 CPU; loghează, atenționează la primul `dmesg`.
- Eșec montare rootfs: kernel revine la initramfs și pornește `axrescue` shell (consolă serial / VGA).

### Condiții de închidere a ramurii 2.1
- Diagrama de stare completă cu PCR-uri / event log per tranziție.
- Test integration care injectează eșec la fiecare pas și verifică recovery path.

---

## 2.2 Bootloader AXON-Boot

### Scop exact
Singurul bootloader oficial al AXON. Înlocuiește GRUB / systemd-boot / U-Boot pentru target-uri AXON. Rulează ca aplicație UEFI pe x86_64/ARM64 și ca payload OpenSBI pe RISC-V64.

### Responsabilități
- Citește configurația (`/boot/axon-boot.toml` semnat).
- Listează entry-urile de boot (kernel + initramfs + cmdline + measurement policy).
- Verifică semnături (hibrid Ed25519+ML-DSA).
- Encrypted boot: dezvăluie cheia LUKS-class (axcrypt) după ce TPM eliberează cheia legată de PCR-uri.
- Construiește `axhandoff` structure (vezi 2.4).
- Predă controlul kernelului.

### Sub-sisteme interne
- **Config parser** — TOML, strict, fără floats, fără date relative.
- **Signature verifier** — pluggable algoritmi prin algorithm-ID.
- **Storage backend** — VFAT, AXFS-boot variant (subset minim), iSCSI boot, HTTP(S) boot (network boot cu TLS+PQC).
- **Disk decryptor** — interacțiune TPM, PIN prompt, recovery key flow.
- **Console UI** — text-only (consola UEFI / EFI GOP framebuffer / serial).
- **Measured-boot logger** — scrie events în TPM event log conform TCG PC Client spec.

### Interfețe publice
- CLI `axon-boot-mkimage` pentru a crea o imagine bootabilă.
- Format `axon-boot.toml` documentat.

### Interfețe private
- Handoff struct cu kernelul (vezi 2.4).

### Structuri principale
```rust
struct BootEntry {
    title: String,
    kernel_path: PathOnBootMedium,
    initramfs_path: PathOnBootMedium,
    cmdline: BoundedString<4096>,
    expected_kernel_hash: [u8; 32],   // SHA-256 (PQC: SHA3-256 alternativ)
    expected_kernel_sig: Signature,   // Ed25519 + ML-DSA hibrid
    measurement_policy: MeasurementPolicy,
}

struct AxHandoff {
    magic: u64,                       // 0x41584F4E_BOOT_0001
    abi_version: u32,
    arch: Arch,
    memory_map: &'static [MemRegion],
    acpi_rsdp: Option<PhysAddr>,
    dtb: Option<PhysAddr>,
    framebuffer: Option<Framebuffer>,
    rng_seed: [u8; 64],               // de la firmware RNG + RoT
    cmdline: &'static str,
    initramfs: PhysRange,
    tpm_event_log: PhysRange,
    confidential: ConfidentialMode,   // None | Tdx | SevSnp | Cca | CoVE
    ...
}
```

### Algoritmi recomandați
- Verificare semnătură: Ed25519 + ML-DSA-65 hibrid (ambele MUST verifica).
- Hash: SHA-256 (compat) + SHA3-256 (PQC-aliniat).
- KDF: HKDF-SHA-256 (compat) + KMAC-256 (PQC-aliniat).

### Politici de securitate
- Refuz boot dacă semnătura nu se verifică pe AMÂNDOI algoritmii hibrid.
- Refuz dacă measurement policy nu se potrivește cu PCR-urile așteptate (modul `enforcing`).
- Modul `permissive` (doar log, nu blocare) este disponibil DOAR pentru build-uri `dev`, niciodată în imagini de release.

### Politici de eroare
- Eroare disk read: retry de 3 ori, apoi fallback la entry-ul `recovery`.
- Eroare semnătură: refuz boot, intră în `axrescue-prompt` (interfață read-only, fără rețea).
- Eroare TPM: dacă policy cere TPM, refuz; altfel continuă cu `attestation_unverified=true` în handoff.

### Dependințe
- UEFI runtime services pentru NVRAM (variabile boot).
- TPM 2.0 / fTPM / Pluton driver embedded.
- Bibliotecă crypto (subset, no_std).

### Limite de design
- Imagine bootloader < 4 MB.
- Heap maxim runtime < 16 MB.
- Nu execută cod neprivilegiat (no plugins, no scripts).

### Edge cases
- Disk encryption + network boot: cheia poate veni de la un attestation server; dacă rețeaua nu e disponibilă, fallback la PIN.
- Multi-monitor framebuffer: alege cel marcat `primary` în EDID; dacă niciunul, primul listat.
- Memorie fragmentată sub 4 GB pe x86_64 (necesar pentru anumite drivere legacy in compat): rezervă obligatoriu 64 MB sub 4 GB pentru handoff.

### Teste necesare
- Unit: parser TOML, parser signature, KDF.
- Integration: boot real pe QEMU x86_64/ARM64/RISC-V cu TPM emulat.
- Fuzzing: parser config (cargo-fuzz, 24h gate per release).
- Negative: imagini stricate, semnături false, PCR mismatch.

### Criterii de producție
- 100% acoperire branch pe parser.
- 0 panics pe corpus de fuzz (24h continuu).
- Boot reușit pe matrix: 3 arch × {UEFI/coreboot/OpenSBI} × {TPM2/fTPM/Pluton/sim}.

### Ce NU se implementează
- Multiboot1 / Multiboot2 (legacy).
- BIOS legacy boot.
- 32-bit anything.
- Plugins / module externe.

### Condiții de închidere a ramurii 2.2
- Toate testele de mai sus rulează verde de 30 zile consecutive în CI.
- Documentul `axon-boot.toml(5)` man page complet.
- `axon-boot` reușește boot reproducibil bit-identic pe trei mașini diferite ale aceluiași model.

---

## 2.3 Early init (pre-MMU, pre-SMP)

### Scop exact
Codul minim necesar între intrarea în kernel și activarea MMU + activarea primului scheduler tick. Codul aici este `unsafe` aproape integral și auditat manual.

### Faze
1. **Trampoline assembly per-arh.** Setează stack inițial, registru frame pointer, încarcă `axhandoff` ptr.
2. **Validate handoff.** Magic, ABI version, arch match, memory map well-formed, no overlapping regions.
3. **Setup early console.** UART (8250 / PL011 / SBI console), printk early.
4. **Setup early identity mapping.** Două range-uri: kernel image, handoff regions.
5. **PMM bootstrap.** Construiește bitmap-ul de frame-uri libere. Primul allocator: bump-allocator pe regiunea „free_for_kernel".
6. **Setup final page tables.** Kernel mapping (higher-half: `0xFFFF_8000_0000_0000` pe x86_64, similar ARM64/RISC-V), direct map, fixmap.
7. **Activează MMU.** Switch la page tables noi. De aici, codul rulează în higher-half.
8. **Setup IDT/IVT/Trap vectors.** Per arh.
9. **Initializează RNG.** Seed din `rng_seed` handoff + RDRAND/RDSEED/HWRNG/SBI `rand_get_random`.
10. **Predă către `kernel_main()`** (Rust safe).

### Stări
`ENTRY → HANDOFF_VALIDATED → CONSOLE_UP → IDENT_MAPPED → PMM_BOOTSTRAPPED → PT_BUILT → MMU_ON → TRAPS_INSTALLED → RNG_SEEDED → KERNEL_MAIN`

### Edge cases
- Memory map raportează 0 regiuni utilizabile: panic cu cod 0x01.
- TPM event log nu încape în regiunea handoff: trunchiere cu warning în log persistent.
- Quirk Intel: SMM region overlap cu o regiune marcată `usable` — corectăm prin a-i scădea din mapă.

### Politici de eroare
- Orice eroare în această fază = panic cu cod numeric afișat pe consolă (UART) și triplu-fault dacă consola nu există. Nu există recovery; bootloader-ul refuza re-loop, sistem rămâne halt.

### Teste necesare
- QEMU + GDB scripts: breakpoint la fiecare tranziție de stare, validare registre.
- Fault injection: handoff cu câmpuri invalide.

### Ce NU se face
- Nu se alocă heap aici.
- Nu se folosesc flotante (FPU off).
- Nu se accesează rețeaua, disk-ul, alte CPU-uri.

### Condiții de închidere a ramurii 2.3
- Codul early init are < 2000 LOC per arh, audit complet semnat de doi reviewers.
- Toate path-urile testate cu fault injection.

---

## 2.4 Handoff către kernel

### Scop exact
A specifica formatul exact al `AxHandoff`, garanțiile sale, și regulile de evoluție.

### Format binar
Definit în 2.2 (struct `AxHandoff`). Layout `repr(C)`, padding explicit, total < 64 KB exclusiv regiunile referite.

### Garanții
- Bootloader-ul setează `magic` ultim, după ce toate celelalte câmpuri sunt scrise. Kernel verifică `magic` întâi.
- Toate referințele de memorie din handoff sunt în regiuni marcate `BootloaderHandoff` în memory map; kernelul nu le eliberează până nu termină consumul.
- Câmpuri `Option`-like sunt reprezentate ca tuplu `(present: u8, ...)` cu `present == 0` ⇒ absent.

### Versionare
- `abi_version` număr crescător. Kernel acceptă strict versiunea sa și versiunea N-1 (compat).
- Câmpurile noi se adaugă la sfârșit; câmpurile vechi nu se elimină în interiorul aceleiași MAJOR.

### Edge cases
- Bootloader vechi + kernel nou: kernel refuză cu mesaj clar.
- Bootloader nou + kernel vechi: bootloader detectează prin metadata kernel image și emulează formatul vechi.

### Condiții de închidere a ramurii 2.4
- Documentul `axhandoff.h` (autogenerat) și `axhandoff.rs` sincronizate prin script de build.
- Test compat încrucișat (matrix de versiuni vechi/noi).

---

## 2.5 Measured boot, attestation, Secure Boot

### Scop exact
A face boot-ul **verificabil** și **atestabil** local și remote.

### Sub-sisteme
- **Measured Boot.** Fiecare componentă (firmware, bootloader, kernel, initramfs, kernel cmdline, axinit binary, primii N service-binaries) este hash-uită și extinsă într-un PCR (sau register echivalent — RTMR pe TDX, vTPM pe SEV-SNP, REM pe CCA).
- **Secure Boot.** Verificare semnături la fiecare predare de control. Lanțul: HW RoT cert → Firmware cert → AXON-Boot cert → Kernel cert → Initramfs sig → axinit sig → service sigs.
- **Local Attestation.** Aplicațiile T5/T6 pot solicita un *attestation token* care leagă identitatea lor (hash-ul executabilului + cmdline + capabilities atribuite) de PCR-urile sistemului, semnat de un service `axattest`.
- **Remote Attestation.** Format cross-platform: hibrid TCG DICE + IETF RATS. Format token: COSE-Sign1 cu PQC hibrid.

### Algoritmi
- Hash: SHA-256 + SHA3-256 (extindere paralelă în PCR-uri separate).
- Semnătură: Ed25519 + ML-DSA-65.
- Atribute: cert chain X.509 v3 + extensii de attestation.

### Politici de securitate
- Mod `Verified Boot Enforcing`: orice eșec → halt + recovery shell.
- Mod `Verified Boot Permissive`: eșecuri logate, dar boot continuă; flag `attestation_invalid` propagat în token-uri.
- Modul permissive nu trebuie să existe în imagini cu eticheta `release` (gate de build).

### Edge cases
- Firmware actualizat între boots: PCR-urile se schimbă, sealed keys nu se mai deschid; AXON cere PIN/recovery key și re-sigilează.
- Kernel update: bootloader-ul cunoaște perechi (hash_vechi, hash_nou) prin `pending_update.toml`, deschide cheia cu valoarea așteptată post-update.
- VM live-migrate (TDX/SEV-SNP): attestation token se invalidează; serviciile T5/T6 abonate la `axattest` primesc event `ATTESTATION_INVALIDATED` și pot decide policy (suspend, refresh).

### Teste necesare
- Toate path-urile permissive vs enforcing.
- Toate combinațiile algoritm hibrid (success/fail per algoritm).
- Remote attestation cu un verifier referință (open-source, in-tree).

### Ce NU se implementează
- Suport pentru TPM 1.2.
- Atestare „measured-only fără signature".

### Condiții de închidere a ramurii 2.5
- Suite de attestation E2E rulează verde pe toate cele 4 confidential modes (None/TDX/SEV-SNP/CCA) plus baremetal.
- Documentul „AXON Attestation Profile" publicat și versionat.

---

---

# Partea III — Kernel Core

## 3.1 Hardware Abstraction Layer (HAL)

### Scop exact
A izola codul kernelului dependent de arhitectură (x86_64, ARM64, RISC-V64) într-un singur strat cu interfață stabilă, astfel încât service layer-ul (scheduler, MM policies, IPC, fs core) să fie 100% portabil, scris o singură dată.

### Responsabilități
- Abstrage CPU init și per-CPU state.
- Abstrage MMU (page table format, TLB shootdown, page sizes — 4K/2M/1G x86, 4K/16K/64K + 2M/32M/512M ARM, 4K/2M/1G RISC-V Sv48/Sv57).
- Abstrage IRQ controller (APIC/x2APIC, GIC v3/v4, PLIC/AIA).
- Abstrage timer (TSC+HPET, generic timer ARM, RISC-V `time` CSR + `sstc`).
- Abstrage atomic & memory ordering (mapează la Rust `core::sync::atomic` + per-arh fence intrinsics).
- Abstrage context switch (registru save/restore, FPU/SIMD lazy, vector regs ARM SVE2 / RVV).
- Abstrage cache mgmt (clean/invalidate, DMA coherence — relevant ARM/RISC-V cu non-coherent IO).
- Abstrage trap entry/exit, syscall entry, exception classes.

### Sub-sisteme interne
- `hal::cpu` — boot AP, mpidr/apicid, CPU features detection (CPUID, ID_AA64*_EL1, RISC-V `misa`/`mvendorid`/profile bits).
- `hal::mmu` — `PageTable`, `MapFlags`, `flush_tlb_*`, `walk()`.
- `hal::irq` — `IrqChip` trait, masking, EOI, distribution to CPUs.
- `hal::timer` — `Clocksource`, `ClockEvent`, deadline-set, oneshot/periodic.
- `hal::trap` — `TrapFrame`, `enter_user`, `return_to_user`.
- `hal::syscall` — number conventions (vezi 1.5), arg passing.
- `hal::cache` — `cache_clean_va_range`, `cache_invalidate_pa_range`.
- `hal::hwrng` — RDRAND/RDSEED, ARMv8.5-RNG, RISC-V Zkr.
- `hal::perf` — PMU access (Intel PMU v5, ARMv8 PMUv3, RISC-V Sscofpmf).

### Sub-sub-sisteme
- `hal::cpu::topology` — package/die/cluster/core/thread, eficient/performant cores (Intel hybrid, ARM big.LITTLE, RISC-V `cluster` extension).
- `hal::mmu::asid` — ASID/PCID alloc per-CPU, recycling.
- `hal::mmu::shootdown` — IPI-based, batched, deferred per-CPU.
- `hal::irq::msi` — MSI-X allocator, IRTE/ITS pe ARM, AIA IMSIC pe RISC-V.
- `hal::trap::nested` — nested trap counting (panic dacă > N).

### Interfețe publice (către service layer)
```rust
pub trait Arch: 'static + Send + Sync {
    type PageTable: PageTable;
    type TrapFrame: Send;
    type CpuId: Copy + Eq + Hash;
    fn current_cpu() -> Self::CpuId;
    fn cpu_count() -> usize;
    fn enable_irq();
    fn disable_irq() -> IrqGuard;
    fn halt_until_irq();
    fn flush_tlb_all();
    fn flush_tlb_va(va: VirtAddr, asid: Asid);
    fn read_timestamp() -> u64;        // monotonic ticks
    fn ticks_per_sec() -> u64;
    fn hwrng_fill(buf: &mut [u8]) -> Result<()>;
    fn send_ipi(target: IpiTarget, kind: IpiKind);
}
```

### Interfețe private
- Macro-uri `arch_asm!` per arh, niciodată exportate înafara crate-ului `hal_<arch>`.

### Structuri de date
- `PageTable` (per arh): radix tree fix-depth (4 sau 5 nivele x86_64; 4 ARM64 cu 48b VA; 5 RISC-V Sv57). Operațiuni: `map`, `unmap`, `protect`, `walk`, `clone_kernel_half`.
- `TrapFrame`: union-like per source (exception/IRQ/syscall), aliniat la cache line, contains GPRs, PC, SP, mode, exception cause/syndrome, optional FPU pointer.
- `CpuLocal<T>`: alocator per-CPU, accesabil cu IRQs off prin `with_cpulocal`.

### Algoritmi recomandați
- TLB shootdown: **batched IPI cu acknowledgment counter atomic**, fallback la full-flush dacă batch > 64 entries (împărțim costul de IPI overhead vs. flushul complet).
- ASID/PCID: **slab-style allocator cu generation counter**; la wraparound, full TLB flush global.
- Context switch: **lazy FPU/SIMD save** (TS bit pe x86, FPSIMD trap pe ARM, FS=Off pe RISC-V) doar când thread-ul nou folosește registre vectoriale.

### Fluxuri de execuție
- **Trap entry**: HW push exception frame → arch trampoline salvează GPRs în `TrapFrame` pe stack-ul de kernel per-CPU → activează full kernel context → dispatch la `handle_trap(kind, frame)` în service layer.
- **Syscall entry**: variantă optimizată; doar registrii caller-saved și GPRs argument; rapid pe SYSCALL/SVC/ECALL.
- **IPI**: emitator scrie în doorbell (ICR x86, GIC SGI ARM, AIA IMSIC RISC-V) → target intră în handler → procesează coadă de mesaje IPI (TLB shootdown, reschedule, panic-broadcast).

### Stări
- CPU: `OFFLINE → BOOTING → ONLINE → IDLE | RUNNING_KERNEL | RUNNING_USER → SUSPENDING → SUSPENDED → RESUMING → ONLINE | OFFLINING`.
- IRQ controller: `UNINIT → INIT → ENABLED → MASKED_GLOBAL → DISABLED`.

### Politici de securitate
- W^X strict pentru toate mapping-urile kernel; nu există mapping RWX.
- KASLR: per-boot, seed din handoff RNG; layout consemnat în logul de crash dump.
- KPTI-equivalent pe x86_64 dacă CPU vulnerable Meltdown (detectat); pe ARM/RISC-V — KPTI off (nu necesar pe nucleul actual).
- SMAP/SMEP echivalent: PAN/UAO ARM, sstatus.SUM RISC-V — toate active default; access la user memory din kernel doar prin `copy_from_user`/`copy_to_user` care comută temporar.
- CFI hardware: Intel CET (IBT + Shadow Stack), ARM BTI + PAC (PA codes pentru cod și date sensitive), RISC-V Zicfilp + Zicfiss. Toate active.
- Speculation barriers: `lfence`/`dsb sy`/`fence.i+sfence.vma` la trap-uri kernel↔user.

### Politici de eroare și recovery
- Double fault / nested fault > 2: panic cu dump complet pe debug port.
- TLB shootdown care nu se confirmă în 100ms: marchează CPU-ul țintă ca `STUCK`, declanșează NMI watchdog.
- IRQ controller iese din sync (interrupt storm): rate-limit per linie, dezactivează linia după prag, log eveniment.

### Dependințe
- `axhandoff` pentru memory map și firmware tables.
- `core::sync::atomic` (intrinsics LLVM).
- Intrinsics arh — nici o dependență externă în afara LLVM builtins.

### Limite de design
- Maxim 4096 CPU-uri logice per imagine (pentru a încadra bitmap-urile în alocări fixe).
- Maxim 32 niveluri de IRQ priority.
- Page sizes suportate: doar `{4K, 2M, 1G}` pe x86_64 și RISC-V; `{4K, 2M, 1G}` pe ARM64 cu translation granule 4K (granule 16K/64K — out of scope MVP, dar arhitectura acceptă extensia).

### Edge cases
- CPU hotplug în timpul TLB shootdown: emitator filtrează `online_mask` atomic înainte de a aștepta confirmări.
- Generation wrap pentru ASID/PCID: stop-the-world TLB flush, garantat o dată la 2^16 procese pe core.
- Hardware non-coherent DMA (frecvent ARM/RISC-V embedded server): driverele MUST cere `dma_alloc_coherent` sau `dma_map_*` explicit; HAL refuzează acces direct la fizic.
- CPU cu erratum cunoscut: tabela `cpu_errata.rs` per-arh, aplicată la boot AP.

### Teste necesare
- Unit: `PageTable::map/unmap/walk` cu fuzz pe range-uri și flag-uri.
- Property: `flush_tlb_va` followed by `walk` returnează always-fault.
- Stress: 4096 CPU emulate (KVM/QEMU TCG) cu shootdown storm.
- HIL: pe HW real x86_64 (Intel Sapphire Rapids+, AMD Zen 4+), ARM64 (Neoverse N2/V2), RISC-V (SiFive P670 / SG2042).

### Criterii de producție
- Latency P99 trap entry+exit < 200 ns pe CPU contemporan.
- Latency P99 syscall fast-path (ex. `getpid`-equivalent) < 80 ns.
- TLB shootdown cross-128-CPU < 50 µs P99.
- 0 unsafe în service layer (hardgated).

### Ce NU se implementează
- 32-bit modes / compat modes (fără long-mode-only x86, AArch64 only — fără AArch32 EL0, RV64 only).
- PAE, segmentation x86 (segmente set la flat).
- ARMv7, ARMv8.0 (cerem v8.5+ pentru PAN/RNG/SSBS).
- RISC-V baseline fără Zicsr/Zifencei/Zicbom (cerem profile RVA23+).

### Condiții de închidere a ramurii 3.1
- Trei implementări `Arch` finalizate, audit semnat, suite de test verde.
- Documentul „HAL Surface Specification" versionat ca interfață stabilă (modificări cer ADR).
- Lint custom enforce: `service` crates nu importă `hal_<arch>` direct, doar prin trait-ul `Arch`.

---

## 3.2 Memory Management

### Scop exact
A oferi un model unificat de memorie fizică, virtuală, kernel și userspace, cu garanții de safety, observabilitate, și suport pentru memorie tier-uită (DRAM + CXL + persistent memory).

### Responsabilități
- Gestionarea memoriei fizice (Page Frame Allocator, NUMA-aware).
- Gestionarea spațiilor virtuale (per proces și kernel).
- Alocator slab pentru obiecte kernel.
- Page cache pentru fișiere mapate.
- Anonymous memory (heap, stack, COW fork).
- Shared memory regions cu capabilities.
- Memory accounting per cgroup-equivalent (`axgroup`).
- Compaction, swap, zswap-equivalent, demand paging.
- Memory tiering (CXL hot/warm/cold tiers) cu page promotion/demotion.

### Sub-sisteme
- **PMM** (Physical Memory Manager) — buddy allocator cu O(log N), NUMA per-node free lists.
- **VMM** (Virtual Memory Manager) — `AddressSpace`, `VmArea`, fault handler.
- **Slab** — `axslab` cu magazine per-CPU (Bonwick-style + magazine layer Hoard-influenced).
- **Page cache** — radix tree per `Inode`, range locks, writeback workers.
- **Anon** — folio-based (1+ pages aggregate), PTE-shared via reverse map.
- **Shmem** — backed de tmpfs intern, cu capabilități.
- **Swap** — swap file/partition, axcrypt-encrypted obligatoriu.
- **Compaction** — proactivă în idle, target-driven la fragmentation > prag.
- **Tiering** — daemon `axtier` care migrează pagini între DRAM și CXL pe baza access bits + PEBS/SPE/CMO sampling.

### Sub-sub-sisteme
- `pmm::buddy` — orders 0..MAX_ORDER (default 11 = 4 MB max contig).
- `pmm::reserve` — regiuni rezervate (DMA32, contiguous-mem-allocator pentru drivere).
- `pmm::numa` — distance matrix, fallback policy (`local → near → far → any`).
- `vmm::fault` — minor (COW, demand-zero, demand-fill from cache), major (read from disk), userfault delivery prin `axuserfault`.
- `vmm::policy` — `mmap` flags MAP_PRIVATE/SHARED/ANON/FIXED/POPULATE/HUGETLB/NORESERVE.
- `vmm::khole` — kernel virtual address allocator (vmalloc-equivalent).
- `slab::magazine` — depot global + magazines per-CPU (M=2, capacity tunabil).
- `slab::redzone` — debug build doar; redzone + poisoning + SLUB-style guard.
- `pagecache::writeback` — dirty thresholds (low/high watermark), background flush + fdatasync explicit.
- `swap::cluster` — alloc per-cluster ca ext-style.
- `tier::sampler` — Intel PEBS / ARM SPE / RISC-V Sscofpmf — gather hot pages.
- `tier::migrator` — page migration cu page-table fix-up și TLB shootdown lazy.

### Interfețe publice
```rust
// PMM
pub fn alloc_pages(order: u8, flags: AllocFlags, node: NumaHint) -> Result<PageHandle>;
pub fn free_pages(handle: PageHandle);

// VMM
pub fn map(as_: &AddressSpace, va: VirtAddr, len: usize, prot: Prot, flags: MapFlags, source: VmSource) -> Result<VirtRange>;
pub fn unmap(as_: &AddressSpace, range: VirtRange) -> Result<()>;
pub fn protect(as_: &AddressSpace, range: VirtRange, prot: Prot) -> Result<()>;

// Slab
pub fn slab_create<T: SlabSafe>(name: &'static str, cfg: SlabCfg) -> SlabHandle<T>;
pub fn slab_alloc<T>(h: &SlabHandle<T>) -> Result<Owned<T>>;
```

### Interfețe private
- `pmm::__alloc_unchecked` — folosit doar de OSTD bootstrap.
- `vmm::__raw_pte` — manipulare PTE directă, doar din HAL.

### Structuri principale
- `PageHandle` — refcount + index în array global de `struct page` (8 bytes per 4K pagină = 0.2% overhead).
- `AddressSpace` — root page table + `BTreeMap<VirtRange, VmArea>` + ASID + lock.
- `VmArea` — range, prot, flags, source (`File | Anon | Shmem | Device`), accounting tag.
- `Folio` — 1+ contig pages tratate ca unitate (compound page).
- `RmapNode` — reverse mapping, pentru a găsi toți consumatorii unei pagini la migrare/swap-out.
- `Slab<T>` — partial/full/empty lists, magazine per-CPU.

### Algoritmi recomandați
- **Buddy allocator** clasic cu lazy splitting și coalescing — alegere standard, simplă, predictibilă.
- **Slab cu magazine** — Bonwick + per-CPU magazine; varianta SLUB monolitică respinsă (mai puțin observabilă), varianta SLAB clasică respinsă (overhead memory).
- **Reverse mapping**: object-based (rmap on-demand), nu PTE-chain (overhead memorie). Alternative respinse: Linux PTE chain (1990s) — depășită.
- **Page replacement**: Multi-Generational LRU (MGLRU-style), 4 generations + tiers, cu access bit sampling. Alegere: superior 2Q/CLOCK la latency tail. Respinsă: ARC (patent issue + complexitate), simple LRU (thrash sensibil).
- **Compaction**: proactive + reactive, scan în ambele direcții (free scanner sus, migrate scanner jos), opresc la întâlnire.
- **Tiering**: AutoNUMA-like + PEBS-driven; threshold migration cost / benefit calculat din `cycles_to_access` per tier.

### Fluxuri de execuție
- **Page fault user**: trap → HAL → `vmm::fault::handle(va, cause)` → găsește VmArea → dispatch (`anon → alloc + zero`, `file → cache lookup → readahead → fill`, `cow → check refcount → break`) → install PTE → return user.
- **mmap**: syscall → validate → alloc `VmArea` → optional populate → return base.
- **fork (COW)**: clonă `AddressSpace`, mark all writable PTEs read-only, increment refcount per pagină, install rmap.
- **Slab alloc fast path**: per-CPU magazine pop → if empty: refill from depot → if depot empty: alloc slab from PMM.
- **Tiering migrate**: sampler hot list → migrator selectează victim cold pe DRAM → alloc pe DRAM, copy, atomic switch PTE, free old.

### Stări
- Pagină: `Free → Allocated → Mapped(N) → Dirty → WritebackInProgress → Clean → Reclaimable → Reclaimed → Free`.
- VmArea: `Created → Mapped → Modified → Unmapping → Freed`.
- Slab: `Empty → Partial → Full → Partial → Empty (free)`.

### Politici de securitate
- Toate paginile freed sunt zeroite la free **sau** la alloc (configurable; default zero-on-free pentru kernel slab cu sensitive flag).
- KASAN built-in în builds debug + canary; disabled în release dar cu hooks pentru on-demand.
- KMSAN (uninit detection) — în builds CI.
- Heap guard pages între slab caches diferite.
- Allocator hardening: freelist pointer ofuscat (XOR cu per-slab secret), double-free detection.
- User memory access din kernel doar prin `copy_from_user` care setează SMAP/PAN/SUM-off temporar și verifică VA range.
- Speculative load hardening pentru `copy_from_user` (LLVM SLH).

### Politici de eroare și recovery
- OOM: invocă `axoom` policy daemon (userspace), care decide victim (LRU per cgroup, oom_score_adj). Dacă userspace nu răspunde în 5s, kernel folosește fallback hardcoded (cel mai mare cgroup non-critic).
- Fragmentation severă (alloc order > 3 fail repetat): trigger compaction sincron.
- Slab corruption detectat: panic în debug, log + isolate slab + alert în release.

### Dependințe
- HAL (`PageTable`, TLB).
- Capability subsystem (pentru shmem cu capabilities).
- Cgroup-equivalent pentru accounting.

### Limite de design
- Maxim 256 TB RAM per imagine (encoded în structuri).
- Maxim 65535 NUMA nodes.
- VA space user: 128 TB pe x86_64 (canonical), 256 TB pe RISC-V Sv57, 256 TB pe ARM64 LVA.

### Edge cases
- Memorie hot-plug în timpul OOM: pause OOM până memoria nouă e online.
- Pagina mapată în 1000+ procese: rmap node folosește layout B-tree, nu listă.
- Persistent memory (CXL.mem cu durabilitate): tratat ca tier separat, flush prin `clwb` x86 / `dc cvap` ARM / `cbom.clean` RISC-V.

### Teste necesare
- Unit: buddy split/merge, slab magazine, rmap operations.
- Property-based: `mmap+fault+access` invariants.
- Stress: alloc/free 1B operations cu fragmentation tracking.
- Regression: corpus de bug-uri istorice (e.g., COW security CVE-uri pe Linux re-aplicate ca tests negative).
- Fuzz: syscall-uri mmap/mprotect/munmap.

### Criterii de producție
- Slab alloc fast path < 30 ns per alloc (no contention).
- Page fault P99 minor < 1.5 µs.
- Page fault P99 major (NVMe) < 200 µs.
- 0 unsafe în service-layer MM (toate `unsafe` în OSTD `pmm`/`vmm` core, < 5000 LOC).

### Ce NU se implementează
- Swap pe HDD rotativ ca prim-class (presupunem SSD/NVMe min).
- Hugetlbfs separat (unificat în mmap cu MAP_HUGETLB + fallback transparent huge pages).
- Memory ballooning pentru host (rezervat virtualizare, Partea XII).

### Condiții de închidere a ramurii 3.2
- Toate testele verde 30 zile consecutive.
- Coverage branch > 90% pe MM core.
- Documentul „MM Internals" versionat.

---

## 3.3 Process / Thread / Task Model

### Scop exact
A defini abstracțiile de execuție: process (container de resurse), thread (unitate de execuție), job (grup de procese cu lifecycle comun), task (denumire generică internă pentru thread schedulabil).

### Concepte
- **Process** (`AxProc`): container de adresă spațiu + capability table + handle table + identity (UID-equivalent: `Principal`) + manifestul de execuție.
- **Thread** (`AxThread`): instanță de execuție în interiorul unui proces; partajează AS, capabilities, handles.
- **Job** (`AxJob`): grup logic, lifecycle: terminarea jobului termină procesele membre. Înlocuiește conceptul Linux session/process group + Windows job objects, unificat.
- **Task** (`AxTask`): nume generic pentru entitatea schedulabilă (= thread).

### Sub-sisteme
- **Lifecycle manager** — create, exec, exit, wait.
- **Identity** — `Principal`, `Role`, `Capability set`.
- **Handle table** — referințe la kernel objects (vezi 3.10).
- **Manifest loader** — citește `axmanifest` la `exec` (declarații capabilities, services depended on, resource caps).
- **Signal-equivalent** — `axsignal`: numai entries explicite (Term, Stop, User1..N), fără ambiguitățile POSIX (nu există SIGSEGV care omoară silent — exceptia hardware merge prin trap → user-mode handler instalat explicit prin capability `RegisterTrap`).

### Sub-sub-sisteme
- `proc::manifest` — TOML semnat, parsare strictă.
- `proc::exec` — ELF/PE loader (mapping în AS nou), validare manifest, drop capabilities.
- `thread::tls` — TLS per arh (FS x86_64, TPIDR ARM, tp RISC-V).
- `job::tree` — DAG de jobs cu cancellation propagation.
- `signal::userhandler` — handlers înregistrați explicit, nu inheriting fork-style.

### Interfețe publice (syscall-level)
```
ax_proc_create(manifest_handle, env, args) -> ProcessHandle
ax_proc_exec(proc, image_handle) -> ()
ax_proc_wait(proc, options) -> ExitStatus
ax_proc_kill(proc, exit_code, reason) -> ()
ax_thread_create(proc, entry, stack, arg) -> ThreadHandle
ax_thread_exit(code) -> ! 
ax_thread_join(thread) -> ExitStatus
ax_job_create(parent_job?) -> JobHandle
ax_job_attach(proc, job)
ax_job_terminate(job, code)
ax_signal_send(target, sig, payload?) -> ()
ax_signal_register(sig, handler_cap) -> ()
```

### Structuri principale
- `AxProc { id, parent, job, as: AddressSpace, principal: Principal, caps: CapTable, handles: HandleTable, threads: SmallVec<[ThreadHandle; 4]>, manifest: Arc<Manifest>, state: ProcState, exit: OnceCell<ExitStatus> }`
- `AxThread { id, proc: Weak<AxProc>, kstack, tls, sched_entity: SchedEntity, state: ThreadState, signal_mask: BitSet<SignalCount> }`
- `AxJob { id, parent: Weak<AxJob>, members: Vec<Weak<AxProc>>, deadline: Option<Instant>, cancellation: Token }`

### Algoritmi
- ID alloc: 64-bit monotonic, niciodată reciclat în viața bootului. (alternativă respinsă: short ID cu reuse — confuzie observabilitate / log replay).
- Exit propagation: post-order DFS pe `JobTree`, cu rate-limit 1ms per nivel.
- Manifest validation: signature check + schema check + capability declarations vs. allowed set per role.

### Fluxuri
- **Create + exec**: parent obține `ImageHandle` (handle la binar verificat) → `ax_proc_create(manifest=image.manifest)` → kernel construiește `AxProc` cu AS gol, capabilities din manifest INTERSECTAT cu setul parintelui → `ax_proc_exec(proc, image)` → loader mapează ELF/PE → entry thread creat → schedulat.
- **Exit**: thread call `ax_thread_exit` → resource cleanup (handles drop, TLS free) → dacă ultimul thread, proces termină → notify job → wakeup waiters.
- **Job cancel**: `ax_job_terminate(job, code)` → traversare DFS → fiecare proces primește `SIG_TERM_JOB` → grace period 5s default → `SIG_KILL_JOB` (no handler).

### Stări
- Process: `Spawning → Running → Exiting → Zombie → Reaped`.
- Thread: `Created → Runnable → Running → Blocked(reason) → Runnable → … → Dying → Dead`.
- Job: `Active → Cancelling → Drained → Closed`.

### Politici de securitate
- Manifest semnat obligatoriu pentru imagini din `release` repos; build-uri locale dev trebuie marcate `unverified` și restricționate de policy implicită.
- Capabilities NU se moștenesc automat la `exec`; manifestul trebuie să le declare; orice nou-cerută peste set obține `EDENIED`.
- Signal `SIG_KILL_JOB` nu este interceptabil (analog SIGKILL).
- `setuid`-equivalent NU există; tranziția de identitate se face prin re-`exec` printr-un binar dedicat care își declară `RoleTransition` în manifest.

### Politici de eroare / recovery
- Exec fail după AS construit: revert AS, propagă eroare.
- OOM la fork: returnează `ENOMEM`, fără kill-the-parent.
- Zombie acumulare: dacă `>` 1024 zombies neclamați per proces, alertă log; după 65k, kernel forțează reaping cu warning.

### Dependințe
- MM (AddressSpace).
- Capability subsystem.
- Loader (binar).

### Limite de design
- 2^32 procese live max per imagine.
- 2^32 threads live max.
- Per-proces: max 65536 threads default (configurable per manifest).

### Edge cases
- Fork-vs-exec race: nu există `fork` clasic; oferim `ax_proc_create` direct cu `ImageHandle`. (Eliminăm clasa de bug-uri „post-fork-pre-exec".)
- Zombie cu parent reaped: re-parented la `axinit` (PID 1 echivalent).
- Exec din thread non-leader: permis, dar leader devine acel thread.

### Teste necesare
- Unit: state machine transitions.
- Property: lifecycle invariants (no leak, no double-free, refcount consistency).
- Stress: 100k procese spawn/exit/sec.
- Negative: manifest invalid, capability escalation attempts.

### Criterii de producție
- `ax_proc_create + exec(/bin/true)` < 1.5 ms P99.
- `ax_thread_create` < 30 µs P99.
- 0 race CVE-uri în lifecycle pe 12 luni de fuzz continuu.

### Ce NU se implementează
- POSIX `fork()` clasic. (compat layer Linux îl emulează prin copy-on-exec; vezi Partea IX.)
- Setuid/setgid bits pe filesystem.
- POSIX signal mask herding cross-thread complex (în compat layer doar).

### Condiții de închidere a ramurii 3.3
- Toate testele verde.
- Documentația ABI completă pentru toate syscall-urile listate.
- Lint custom: niciun cod în service layer nu inventează propriul concept de „task".

---

## 3.4 Scheduler

### Scop exact
A planifica execuția thread-urilor pe CPU-uri, optimizând latency, throughput, fairness, și consum energetic, cu policies extensibile.

### Arhitectură
- **Core dispatch** în kernel (OSTD-ish), `unsafe` minimal, o coadă per-CPU.
- **Scheduling classes** (de la prioritate înaltă la joasă):
  1. `axrt-deadline` — EDF cu admission control (real-time).
  2. `axrt-fifo` / `axrt-rr` — POSIX-style RT (prioritar fix).
  3. `axfair` — CFS-class, virtual-time fair scheduler (default pentru workloads generale).
  4. `axext` — extensibil prin programe BPF-class (sched_ext-equivalent), instalabil de userspace cu capability `SchedPolicyInstall`.
  5. `axidle` — idle injection / energy-saving.
- **Energy model** — per CPU topology (P-cores, E-cores), DVFS, EAS-class placement.
- **Load balancer** — periodic + idle-balance, NUMA-aware, cluster-aware (ARM big.LITTLE, Intel hybrid, AMD CCD).

### Sub-sub-sisteme
- `sched::core::runqueue` — per-CPU, lock-free fast paths (single-producer/consumer pentru wakeup local), spinlock cross-CPU.
- `sched::fair::vruntime` — red-black tree ordered by virtual time.
- `sched::deadline::admission` — utilization sum < 1 per CPU/cluster.
- `sched::ext::bpf` — BPF programs cu helpers, signed and verified before load (vezi 7.2).
- `sched::balancer::domains` — sched domains tree per-topology.
- `sched::idle::cstates` — invocă HAL `cpu_idle(deepest_safe_state)`.
- `sched::eas::placement` — calcul energie per task placement candidate (prefer E-core dacă < threshold util).

### Interfețe publice
```
ax_sched_set_class(thread, class, params) -> ()
ax_sched_yield()
ax_sched_set_affinity(thread, cpuset) -> ()
ax_sched_install_policy(bpf_blob, signing_chain) -> PolicyHandle    // requires CapSchedPolicyInstall
ax_sched_attach_policy(thread/job, PolicyHandle) -> ()
ax_sched_metrics(thread) -> Metrics
```

### Structuri
- `RunQueue { cpu: CpuId, classes: [ClassQueue; 5], current: Option<TaskRef>, last_balance: Instant, ... }`
- `SchedEntity { class: ClassTag, weight: u32, vruntime: u64, deadline: Option<Instant>, on_rq: bool, ... }`
- `SchedDomain { cpus: CpuMask, level: TopologyLevel, parent: Option<&SchedDomain>, balance_interval: Duration }`

### Algoritmi
- **Fair (default)**: CFS variant cu min-heap (alegere O(log N) pe enqueue/dequeue, mai cache-friendly decât rb-tree de Linux pe N mic). Vruntime weight per nice level (tabelă fixă), gran 1ms tunabil.
- **Deadline**: EDF + CBS (Constant Bandwidth Server) pentru izolare.
- **RT**: bitmap 100 priorități × FIFO/RR.
- **Ext (BPF)**: program execută `select_cpu`, `enqueue`, `dispatch` callbacks; safety prin verifier + sandbox.
- **Load balance**: periodic `balance_interval` per domain level (1 ms LLC, 4 ms NUMA), plus pull-on-idle. Migration cost calculat (cache footprint estimate).
- **Wakeup placement**: `wake_affine` heuristic — prefer CPU pe care a rulat ultima oară dacă LLC-cald + nu suprasolicitat.

### Fluxuri
- **Wakeup**: `try_to_wake_up(t)` → alege CPU (`select_task_rq`) → enqueue → dacă need_resched → IPI.
- **Tick**: timer tick → update vruntime / deadline budget → check preempt → dacă da → reschedule.
- **Schedule**: dispatch entry → pick highest-class non-empty → from class queue pick task → context switch.
- **Idle**: pick `axidle` → `wfi`/`hlt`/`wfi` cu deepest safe C-state.

### Stări task
`Runnable → OnRQ → Running → Blocked → Wakeup → OnRQ → … → Dying`.

### Politici de securitate
- BPF policies semnate, verificate, rulate cu helpers limitate (no arbitrary memory).
- RT priorities require `CapRtSchedule`.
- Deadline admission previne starvation.

### Erori / recovery
- Policy BPF în loop: watchdog (deadline 100 µs per callback), kill policy + revert la default.
- Domain inconsistent (CPU offline mid-balance): retry idempotent, log.

### Limite
- Max 100 RT priorities.
- Max 5 ext policies live per imagine.
- Max 65536 tasks runnable per CPU (limită pragmatic).

### Edge cases
- Priority inversion: support PI-mutex cu boost (mecanism dedicat).
- Big.LITTLE migration: nu migrăm niciodată un thread RT pe E-core decât dacă manifest cere explicit.
- Deadline task on overloaded core: admission rejectat.

### Teste necesare
- Microbenchmarks: schbench-style, sleepy-stress, cyclictest pentru RT (max latency P99.99).
- Long-run fairness: schedstat verification, no starvation > 100ms pentru fair.
- Property: invariants (sum runtime ≈ wallclock × ncpus).
- BPF policy fuzz.

### Criterii de producție
- Context switch fast path < 700 ns.
- RT wakeup-to-run latency P99 < 30 µs (preempt RT enabled).
- Fair schedstat: max idle imbalance < 10% on 95% of measurement windows.
- 0 deadlocks via PI-mutex în 1 an testing.

### Ce NU se implementează
- BFS, MuQSS (deprecated alternatives).
- Cooperative-only scheduler.
- Single-runqueue global (nescalabil).

### Condiții de închidere a ramurii 3.4
- Toate cele 5 classes implementate, testate, documentate.
- BPF verifier pentru `axext` formal-modeled (subset).
- Suite de RT certification pass (Linux PREEMPT_RT-equivalent gates).

---

## 3.5 IPC

### Scop exact
A oferi mecanisme de comunicare inter-proces sigure, performante, cu varianta sincronă (call/response cu identitate) și asincronă (queue-based, batch, zero-copy).

### Mecanisme
- **axport** — synchronous IPC, fast-path direct switch (L4-style), pentru mesaje mici (<= 256 B in-register / 4 KB inline).
- **axring** — asynchronous SQ/CQ pair (io_uring-class evolved), pentru I/O batch, throughput ridicat.
- **axshm** — shared memory regions cu capabilities + descriptori (mapped into multiple AS).
- **axevent** — event objects (binary/counting semaphore), wait/wake cu poll.
- **axdoor** — RPC service registration: un proces deschide o „door", clienții fac `call` → kernel face fast-path direct switch în thread server preallocat.

### Sub-sub-sisteme
- `ipc::port::registry` — name → cap (named capabilities), per-namespace.
- `ipc::ring::sqe/cqe` — Submission Queue Entry / Completion Queue Entry, fixed-size (64B), aligned.
- `ipc::ring::backend` — handlers per opcode (file, network, timer, signal, future ops).
- `ipc::shm::region` — refcounted mapping descriptors.
- `ipc::event::futex` — kernel-supported user-mutex-equivalent (wait/wake) cu PI support.
- `ipc::door::handoff` — direct context switch de la client la server pe același CPU dacă posibil.

### Interfețe publice
```
ax_port_create(name?, opts) -> PortHandle
ax_port_call(port, msg, reply_buf) -> Result<MsgInfo>     // sync
ax_port_recv(port, buf) -> Result<MsgInfo>
ax_port_reply(handle, buf) -> ()

ax_ring_create(entries: u32, flags) -> RingHandle
ax_ring_register_buf(ring, buf, ...) -> ()
ax_ring_submit(ring, sqe) -> ()
ax_ring_wait(ring, min_complete, timeout) -> Vec<Cqe>

ax_shm_create(size, flags) -> ShmHandle
ax_shm_map(shm, as, addr_hint) -> Result<VirtRange>

ax_event_create(opts) -> EventHandle
ax_event_wait(ev, timeout) -> ()
ax_event_signal(ev) -> ()

ax_door_open(name) -> DoorHandle
ax_door_call(door, req, resp_buf) -> Result<MsgInfo>
```

### Structuri
- `Port { name, queue: BoundedQueue<Msg>, server: Option<ThreadHandle>, capability_filter: CapMask }`
- `Ring { sq: MmappedRegion, cq: MmappedRegion, kthread: Option<KThreadHandle>, opcodes: BitSet }`
- `ShmRegion { folio_list: Vec<FolioRef>, refcount: AtomicUsize, capabilities: CapHandle }`
- `Door { name, server_pool: Vec<ServerThread>, max_inflight: u32 }`

### Algoritmi
- **axport fast-path**: dacă receiver blocked în `port_recv` și pe același CPU, switch direct fără pass prin scheduler (handoff scheduling) — < 700 ns round-trip.
- **axring**: lock-free SPSC queues; coalescing CQEs.
- **axshm**: COW opțional, page-table install batch (un singur TLB shootdown pentru region map).
- **axdoor**: pool de threads pre-warm, receive cu thread reuse, CPU-affine.

### Fluxuri
- **Port call**: client `ax_port_call(p, msg)` → kernel verify cap → enqueue → handoff to server → server `port_recv` returns → server processes → `port_reply` → kernel handoff back to client.
- **Ring submit**: user writes SQE in user-mapped queue → user `ax_ring_submit` (sau eventfd-equivalent kicks kthread) → kthread reads SQE → executes opcode (e.g., file read) → writes CQE → wake user.
- **Shm map**: process A creates → exports cap → process B claims cap → maps with `ax_shm_map`.

### Stări
- Port: `Open → Ready → Recving → Replying → Closed`.
- Ring: `Created → Running → Quiescing → Closed`.

### Politici de securitate
- Toate IPC-urile cer capabilities. Nu există „all processes can see this".
- `axshm` regiunile au `Prot` distinct per consumator (un proces poate avea RO, altul RW).
- `axdoor` servers verifică identity-ul callerului prin `MsgInfo.principal`.
- Confidential mode (TDX/SEV-SNP/CCA): IPC păstrează izolarea memoriei encrypted; shared regions cer atestare reciprocă.

### Erori / recovery
- Server moare în mijlocul unui call: client primește `EIO_SERVER_GONE`.
- Ring overflow: `ax_ring_submit` returnează `EAGAIN`; user retry sau wait completion.
- Shm consumer crash cu mapping activ: refcount descrește; sursa decide cleanup când refcount=0.

### Dependințe
- Capability subsystem.
- MM (shm).
- Scheduler (handoff).

### Limite
- Port message inline max 4 KB; mai mare = atașează un `axshm` handle.
- Ring depth max 65536 entries.
- Door max servers per door 1024.

### Edge cases
- Caller și callee în confidential VMs diferite: refuzat default; permis numai dacă există atestare reciprocă explicit configurată.
- Cyclic call (A→B→A): detectat prin call-stack tracking; permis dar limitat la depth 16.

### Teste necesare
- Unit: queue invariants.
- Microbench: round-trip ping-pong (port, door, ring).
- Property: capability enforcement.
- Stress: 1M ops/sec, mix de IPC.

### Criterii de producție
- Port round-trip < 1 µs P99 same-core.
- Ring throughput > 10 M ops/sec/core (no-op SQE).
- Door dispatch < 1.5 µs P99.

### Ce NU se implementează
- System V IPC (semaphores, shm, msg queues legacy) — only emulat în compat layer.
- Pipes anonyme ca primitive separat — emulate peste `axring` cu socket-pair opcode.

### Condiții de închidere a ramurii 3.5
- Toate 5 mecanisme implementate, testate.
- Documentația protocolului ABI cu schema mesaje.
- Capability enforcement audit trecut.

---

## 3.6 Capability subsystem

### Scop exact
A oferi unitatea fundamentală de autorizare: capabilități (handles) neforjabile, transferabile controlat, care reprezintă dreptul de a executa o operație asupra unui obiect.

### Concepte
- **Capability** = (object_id, rights_mask, attenuation_metadata).
- **Handle** = referință locală a procesului către o capability din `CapTable`.
- **Capability transfer** = doar prin IPC explicit (`axport` cu attached handles list, sau prin `axdoor`).
- **Attenuation** = un handle poate fi derivat dintr-altul cu drepturi reduse, niciodată majorate.

### Sub-sub-sisteme
- `cap::table` — per-process slab of `CapEntry`.
- `cap::object` — registry global de obiecte capabilizable, refcounted.
- `cap::derive` — creare derivate cu rights restricted.
- `cap::broker` — userspace service `axbroker` decide policy pentru request-uri „give me cap to X".
- `cap::audit` — toate operațiunile cap pot fi loghate (configurable per object class).

### Interfețe publice
```
ax_cap_derive(parent: CapHandle, restrict: Rights, attenuation: Attenuation) -> CapHandle
ax_cap_revoke(cap: CapHandle) -> ()       // revoke cascade
ax_cap_transfer(port_msg, caps: &[CapHandle]) -> ()
ax_cap_inspect(cap: CapHandle) -> CapInfo
```

### Structuri
- `CapEntry { object: ObjectId, rights: Rights, gen: u32, parent: Option<CapHandle>, children: Vec<CapHandle> }`
- `Object { kind: ObjectKind, ref_caps: AtomicUsize, ... }`

### Algoritmi
- Revoke: traversare children DFS, mark gen invalid; lookup-urile incrementale invalidează.
- Derive: O(1) inserție.

### Fluxuri
- **Initial caps la exec**: din manifest, intersected cu set parent (least-of-requested-and-granted).
- **Request runtime**: `axbroker` verifică policy + user prompt (pentru privilegii sensitive) → eliberează cap.

### Stări
- `Live → Revoked → Reaped`.

### Politici securitate
- Transfer doar prin IPC, niciodată inferred.
- Confused deputy: serverul `axdoor` poate cere `MsgInfo.original_caps` pentru a evita să folosească propriile drepturi în numele clientului — provide explicit `cap_propagation`.
- All revocation cascades.

### Erori
- Derive cu rights > parent: `EDENIED`.
- Operation pe cap revoked: `EREVOKED`.

### Limite
- Max 2^20 caps per process.

### Edge cases
- Cycle detection în derive chain: kernel previne loops.
- Cross-domain transfer (proces în VM diferit): permis doar prin axport semnat de attestation.

### Teste
- Property: rights monotonicity (derived ≤ parent).
- Fuzz: derive/transfer/revoke combinations.
- Negative: forge attempts.

### Criterii producție
- Cap derive < 200 ns.
- Revocation cascade pe 10k descendenți < 10 ms.

### NU se implementează
- POSIX user IDs ca primitive (există `Principal` la layer mai înalt, mappabil din UID în compat).
- Ambient capabilities (Linux capabilities-style).

### Închidere ramură 3.6
- Audit trail complet pe operațiuni cap.
- Documentul „AXON Capability Model" publicat.

---

## 3.7 Time, timers, clocksources

### Scop exact
Timp monotonic precis, multiple clocksources, timer scalabil, deadline-based wakeups, suport pentru high-res și real-time.

### Sub-sisteme
- `time::clocksource` — selector între TSC (x86, validat invariant), generic timer (ARM), `time` CSR + `Sstc` (RISC-V).
- `time::clock` — clock IDs: `CLOCK_MONOTONIC`, `CLOCK_REALTIME` (TAI), `CLOCK_BOOTTIME`, `CLOCK_PROCESS`, `CLOCK_THREAD`.
- `time::timer_wheel` — hierarchical timing wheel pentru bulk timer-e.
- `time::deadline_tree` — red-black tree pentru next-expiration cu rezoluție ns.
- `time::ptp` — PTP/IEEE 1588 hardware sync support.
- `time::ntp` — userspace `axntpd`.

### Interfețe
```
ax_clock_get(id) -> Time
ax_timer_create(clock_id, callback_cap) -> TimerHandle
ax_timer_arm(t, deadline) -> ()
ax_timer_disarm(t) -> ()
ax_sleep_until(deadline) -> ()
```

### Algoritmi
- Timing wheel pentru >1ms timers (O(1) insert), heap pentru < 1ms (O(log N)).
- TSC sync cross-CPU prin per-boot calibration + offset adjustment.
- Leap second handling: policy „smear" (gradual adjust 1s peste 24h) sau „step" (configurable).

### Politici securitate
- `CLOCK_REALTIME` adjust requires `CapClockAdjust`.

### Edge cases
- TSC nestabil (some old VM hosts): fallback HPET / paravirt clock.
- Suspend/resume drift: `BOOTTIME` continuă, `MONOTONIC` se recalibrează vs PTP/RTC dacă disponibil.

### Limite
- Max 2^24 timers active simultan.

### Teste
- Latency: timer fire jitter < 5 µs P99.
- Long-run drift < 100 ppm vs PTP source.

### Criterii producție
- TSC reads < 20 ns.
- Timer fire P99 < 10 µs.

### Închidere 3.7
- Validare cu cyclictest-class peste 7 zile run.

---

## 3.8 Interrupts și IRQ routing

### Scop
Recepția, dispatching și ack-ul întreruperilor hardware, pe model multi-arh.

### Sub-sisteme
- `irq::chip` — `IrqChip` trait per controller (LAPIC/x2APIC + IOAPIC, GIC v3/v4 + ITS, PLIC + AIA APLIC/IMSIC).
- `irq::msi` — alocare vectori MSI/MSI-X cu IOMMU/SMMU/IOMMU-RV mapping.
- `irq::desc` — `IrqDesc { handler, target_cpu, flags, count, last_time }`.
- `irq::affinity` — manual + automatic balancing (irqbalance-equivalent in-kernel).
- `irq::threaded` — handlers care rulează în thread-uri kernel (înlocuiește bottom-halves clasice).

### Interfețe
```
ax_irq_request(line, handler_cap, flags) -> IrqHandle
ax_irq_set_affinity(irq, cpumask) -> ()
ax_irq_threaded(irq, true/false) -> ()
```

### Algoritmi
- Thread-irq default policy (rulează handler în kthread cu prioritate ridicată), top-half doar `wake_up(thread)` + EOI rapid.
- Storm protection: dacă > 10k IRQs/sec pe linie, mask + log + delay.
- Affinity balance: round-robin la nivel cluster cu locality (NUMA + LLC).

### Politici securitate
- Doar drivere semnate cu cap `IrqRequest` pot lua IRQ-uri.

### Edge cases
- Spurious IRQs: count, threshold, mask.
- Shared IRQ legacy: doar pe device-uri legacy declarate; toate noile MSI-X.

### Limite
- Max 4096 IRQ vectors per CPU.

### Teste
- HIL: storm injection, spurious injection.
- Latency: IRQ-to-handler < 5 µs.

### Producție
- 0 IRQ leaks pe stress 1M ops/sec.

### Închidere 3.8
- Toate 3 controllere IRQ implementate cu suite testat HIL.

---

## 3.9 SMP, NUMA, CPU hotplug, energy

### Scop
A scala execuția pe multi-socket, multi-NUMA, big.LITTLE, cu suport hotplug și management energetic.

### Sub-sisteme
- `smp::bringup` — cod AP boot per arh.
- `smp::topology` — discover via ACPI SRAT/SLIT, DT, CPUID.
- `numa::policy` — local-first, interleave, preferred-node.
- `cpu::hotplug` — online/offline cu drain coadă.
- `energy::dvfs` — P-states, T-states, ARM/RISC-V equivalents; governor `performance | schedutil | powersave | conservative`.
- `energy::idle` — C-states cu poll-vs-mwait-vs-deep selection.

### Interfețe
```
ax_cpu_online(cpu) / ax_cpu_offline(cpu)
ax_numa_set_policy(thread, NumaPolicy)
ax_energy_governor(cpu, governor)
```

### Algoritmi
- DVFS schedutil-class: util.signal driven, dampening LP filter.
- C-state selector: predictie idle-residency (statistic moving average) + breakeven energy table.

### Politici
- `CapEnergyAdmin` cere pentru governor change.

### Edge cases
- CPU offline cu IRQs vinde: migrate IRQ affinities.
- Hot-add NUMA node: rebuild sched domains.

### Limite
- Max 256 NUMA nodes.

### Teste
- Hotplug stress: online/offline cycle 10k ori.
- Energy: SPECpower-class benchmarks pass criteria.

### Producție
- Migrate la C8 < 2% extra wakeup latency.
- Hotplug op < 100 ms P99.

### Închidere 3.9
- Verificat pe HW real cu 2 sockets, 256 cores total min.

---

## 3.10 Kernel object model & handle table

### Scop
Toate resursele kernel exposed userspace sunt obiecte cu handle, nu file descriptors-only.

### Object kinds
`Process, Thread, Job, Port, Ring, Shm, Event, Door, Timer, IrqHandler, Capability, AddressSpace, File, Socket, Device, BpfProg, ...`

### HandleTable
- Per-process, slab-allocated, max 2^20 entries default.
- Lookup O(1) by index; gen counter previne reuse-after-free across forks.

### Interfețe
```
ax_handle_close(h)
ax_handle_dup(h, new_rights_subset?) -> HandleNew
ax_handle_inspect(h) -> HandleInfo { object_kind, rights, ... }
```

### Politici
- Toate handle-urile au `rights`; intersecție cu cap-ul subiacent.
- `dup` poate doar restrânge.

### Edge cases
- Handle leaks: limită hard + warning la 80% full.
- Cross-process pass: doar prin IPC, vezi 3.5.

### Teste
- Property: handle uniqueness, gen invalidation post-close.

### Producție
- Lookup < 30 ns.
- Close < 50 ns.

### Închidere 3.10
- Tabel canonical de tipuri obiect documentat și versionat.

---

---

# Partea IV — Driver Model

## 4.1 Driver framework

### Scop exact
A oferi un cadru standard pentru drivere astfel încât majoritatea (target: > 95%) să ruleze în userspace (T5) cu privilegii minime, cu un set restrâns rămas în kernel doar acolo unde latency / acces direct la HW o cer.

### Clasificare
- **Kernel-resident drivers** (KRD) — IRQ controllers, timers, MMU/IOMMU/SMMU/IOMMU-RV setup, console early. Lista închisă, modificabilă doar prin ADR.
- **User-mode drivers** (UMD) — toate celelalte: storage, network, USB, GPU, audio, input, sensors, BT, Wi-Fi, NIC offload, FPGA, accelerators (NPU/TPU-class). Rulează ca procese în T5 cu capabilities `IoPort`, `MmioRange`, `IrqLine`, `DmaRegion`.
- **Hybrid drivers** — un thin shim în kernel (data plane) + control plane userspace. Permis numai după ADR (ex.: NIC ring poll, NVMe SQ/CQ doorbell).

### Responsabilități framework
- Discovery: enumerare bus + match driver↔device.
- Binding: pornire driver process (UMD) sau load module verificat (KRD restrans).
- Resource grant: capabilities pentru I/O, MMIO, IRQ, DMA, restrânse la regiunile devicului.
- IOMMU/SMMU programming pentru DMA confined.
- Lifecycle: probe, start, suspend, resume, stop, remove.
- Hot-plug events.
- Power management coordination.
- Health: watchdog, restart-on-crash policy.

### Sub-sisteme
- `drv::core` — Driver Manager service `axdrvmgr` (T4).
- `drv::match` — match prin `(vendor, device, class, compatible-string, DT-node, ACPI _HID)`.
- `drv::resource_broker` — distribuie capabilities de IO/MMIO/IRQ/DMA per match.
- `drv::iommu` — programare IOMMU/SMMU/IOMMU-RV pentru DMA scoping.
- `drv::supervisor` — restart with backoff, crash dump capture.
- `drv::sdk` — librării standard: `axdrv-rs` și headere C.
- `drv::shim` — kernel-side stubs pentru hybrid drivers (data plane fastpath, validate userspace control structures).

### Sub-sub-sisteme
- `drv::core::registry` — directory `/system/drivers/` cu manifeste declarative.
- `drv::core::dependency` — DAG dependențe driver-driver (ex.: NVMe driver depinde de PCIe enumeration).
- `drv::iommu::groups` — device groups (Intel VT-d, ARM SMMUv3 stream IDs, RISC-V IOMMU process IDs), passthrough rules.
- `drv::supervisor::backoff` — exponential 100ms..30s, capped.
- `drv::sdk::dma` — `DmaPool`, `DmaBuffer`, `dma_map`, `dma_unmap`, with cache-coherence ops.

### Interfețe publice
```rust
// Driver manifest (TOML, semnat)
[driver]
name = "axnvme"
abi = "axdrv/1"
match = [
  { class = "0x010802" },                       // PCIe NVMe
  { vendor = "0x8086", device = "0xF1A8" },     // explicit
]
capabilities_required = ["MmioRange", "IrqLine", "DmaRegion", "PciConfig"]
isolation = "user-mode"
restart_policy = "exponential-backoff"
manifest_signature = "..."

// SDK runtime
pub trait Driver: Send {
    fn probe(&mut self, dev: DeviceHandle) -> Result<()>;
    fn start(&mut self) -> Result<()>;
    fn suspend(&mut self, level: SuspendLevel) -> Result<()>;
    fn resume(&mut self) -> Result<()>;
    fn stop(&mut self) -> Result<()>;
    fn handle_irq(&mut self, line: u32) -> IrqDisposition;
}
```

### Interfețe private
- Kernel ↔ axdrvmgr prin `axport` cap-ate.
- Kernel ↔ shim pentru hybrid prin descriptor de „control plane area" + validation hook.

### Structuri principale
- `Device { id, kind, parent_bus, resources: Resources, status, owner: Option<DriverInst> }`
- `Resources { mmio: Vec<MmioRange>, ioport: Vec<IoRange>, irq: Vec<IrqLine>, dma: DmaConstraints }`
- `DriverInst { manifest, process: ProcessHandle, port: PortHandle, watchdog: Timer }`
- `IommuGroup { id, devices: Vec<DeviceId>, asid: Asid, page_table: IommuPageTable }`

### Algoritmi
- Match: longest-specific-first (vendor+device > class > compatible). Tie → manifest priority field.
- IOMMU page-table: 2-level pe ARM SMMUv3, 4-5 level pe Intel VT-d, similar pe IOMMU-RV.
- Restart backoff: exponential cu jitter ±20%.
- Crash classification: signal categorize (`MEMORY_FAULT`, `WATCHDOG`, `POLICY_VIOLATION`) → log + decide policy (continue, isolate, halt-class).

### Fluxuri de execuție
- **Probe**: bus enumerator descoperă device → trimite `DeviceFound` la `axdrvmgr` → match → spawn driver process cu manifest → grant capabilities (MMIO/IRQ/DMA scoped la device) → driver `probe()` → success → `start()`.
- **IRQ delivery**: kernel IRQ controller → IPI la CPU țintă → kthread driver-shim wake → trimite event prin `axring` la driver UMD → driver lucrează în userspace, fără context kernel.
- **DMA setup**: driver cere `DmaBuffer` → SDK alocă pagini din pool → `axdrvmgr` programează IOMMU să mapeze `bus_addr → phys_addr` doar pentru device-ul respectiv → buffer returnat cu `(virt, bus)` pereche.
- **Driver crash**: supervisor detectează → captează dump → restart backoff → reprobe → în caz repetat `> N`, marcheaz device `Quarantined`, alert.

### Stări
Device: `Discovered → Probing → Bound → Active → Suspended → Resuming → Active → Stopping → Removed | Quarantined | Failed`.
DriverInst: `Loading → Ready → Running → Crashed(reason) → Restarting → Running | Disabled`.

### Politici de securitate
- Driver fără manifest semnat = refuzat la load (în Verified Mode).
- Capabilities scoped strict; SDK previne acces în afara granted ranges (verifică la fiecare MMIO/DMA op).
- DMA fără IOMMU = refuzat. Sistemele fără IOMMU eligibil sunt marcate „degraded security" la boot și anumite drivere refuză să pornească.
- Driver crash repetat → quarantine policy previne tampering loop.
- Hybrid drivers: shim-ul kernel validează fiecare structură de control care vine din userspace (no trust).

### Politici de eroare și recovery
- Probe fail: log + continue cu altele.
- Driver hang (watchdog timeout): kill + restart.
- IOMMU fault: log fault address + driver, isolate device.
- Bus error: device marcat `Failed`, removed din liste active.

### Dependințe
- IPC (axport/axring).
- Capability subsystem.
- IOMMU/SMMU per arh (HAL).
- Bus subsystems (4.2).
- ACPI/DT (4.3).

### Limite de design
- Max 65536 devices live.
- Max 4096 driver instances live.
- Driver manifest binar (subset declarations) max 64 KB.

### Edge cases
- Device fără IOMMU group (legacy bus, e.g., I2C without bus master): permis fără IOMMU dar fără DMA.
- Driver care declară `capabilities_required = ["RawIo"]` (fallback foarte restrâns): permis numai cu signing key special („vendor-blob" key) și cu warning persistent în log.
- Device hot-removal în mijlocul DMA: IOMMU înghite cererile suspendate; driver primește `EREMOTEIO`, drainage protocol.

### Teste necesare
- Unit: match logic, manifest parser.
- Integration: full probe-bind-IRQ-DMA cycle pe HW emulat (QEMU PCIe + virtio).
- HIL: 50 device classes pe matrix de bus reale.
- Fuzz: manifest, capability requests.
- Crash injection: kill -9 driver process la fiecare fază.

### Criterii de producție
- Driver probe-to-active < 200 ms median.
- Hot-plug detect-to-bound < 500 ms P99.
- Crash recovery (restart) < 2s P99.
- 0 escape din capability sandbox într-un an de fuzz.

### Ce NU se implementează
- Driver loading din web/URL fără semnătură.
- „Universal driver" stub-uri care iau toate device-urile.
- Driver care rulează parțial în T3 (kernel core), parțial în T5 fără shim formal.
- Linux kernel module compat — out of scope (complexity vs. risc enorm).

### Condiții de închidere 4.1
- Cele 3 mode-uri (KRD, UMD, hybrid) au reference drivers funcționale.
- SDK Rust + C documentat.
- HIL gate verde pe matrix HW.

---

## 4.2 Bus subsystems

### Scop exact
A enumera și abstrage bus-urile fizice și virtuale prin care device-urile sunt descoperite și controlate.

### Bus-uri suportate
- **PCIe** (Gen3..Gen6, single-root + multi-root, P2P opțional, AER/DPC error reporting).
- **USB** (USB 2.0, USB 3.x, USB 4 / Thunderbolt 4 / Thunderbolt 5).
- **NVMe** (peste PCIe; NVMe-oF peste TCP/RDMA — vezi 5.5).
- **Virtio** (legacy + 1.x + 1.3 features, MMIO + PCI transports, vDPA-class).
- **MMIO** simplu (DT/ACPI declared platform devices).
- **I2C / I3C**, **SPI**, **GPIO**, **PWM**, **CAN**, **MIPI CSI/DSI**, **SDIO/eMMC**, **UART**, **PS/2 (legacy compat layer only)**.
- **CXL** (1.1, 2.0, 3.x): tipuri 1/2/3, memory pooling.

### Sub-sub-sisteme (per bus)
- `bus::pcie::enum` — config space cycles, BAR allocation, hotplug events.
- `bus::pcie::msi_x` — alocare vectori, pin-based legacy (rare).
- `bus::pcie::aer` — error reporting handler, DPC.
- `bus::pcie::ats_pri_pasid` — Address Translation Service + PASID pentru SVA (Shared Virtual Addressing).
- `bus::usb::xhci` — Host controller standard.
- `bus::usb::topology` — hubs, port routing, descriptor cache.
- `bus::usb::class` — HID, MSC, CDC-ACM, Audio, Video, BT — ca drivere class (UMD).
- `bus::nvme::admin` — admin queue per controller.
- `bus::virtio::transport` — pci/mmio/channel-io.
- `bus::cxl::dvsec` — CXL DVSEC discovery, CDAT processing, dynamic capacity device protocol.

### Interfețe publice
```
ax_bus_scan(bus_id) -> Vec<DeviceId>
ax_bus_get_resources(dev_id) -> Resources
ax_bus_subscribe_events(bus_id, EventMask) -> EventStream
```

### Algoritmi
- PCIe enumeration: BFS pe (bus, device, function), recursivă în bridges.
- BAR alloc: best-fit per memory region (32-bit, 64-bit-prefetchable, 64-bit-non-pref).
- USB enumerate: standard set_address → get_descriptors → match class+vendor.
- CXL DCD: alloc/release dynamic capacity prin axdrvmgr policy.

### Politici de securitate
- ATS/PASID activate doar dacă device pe lista validă (SR-IOV care suportă, accelerators).
- Hot-plug PCIe: require user confirmation (pentru evil-maid Thunderbolt) configurable per port.
- USB: la portul exterior, default „authorized=0" până user/admin permite (BadUSB mitigation).

### Edge cases
- PCIe device cu BAR 64-bit non-canonical: refuz, log.
- USB descriptor crafted: parser în UMD, sandbox-uit.
- CXL hot-add cu memory error: izolează tier, raportează la MM.

### Limite
- Max 256 PCIe segments.
- Max 65536 USB devices live (impractic, dar limită sanity).

### Teste
- Fuzz parser-e descriptor (USB, PCIe extended cap, CXL CDAT).
- HIL pe HW real per bus.

### Producție
- Enumerate full PCIe tree pe server cu 100+ devices < 1s.
- USB hotplug detect-to-event < 100 ms.

### NU se implementează
- Bus AGP, ISA non-platform-driver (legacy mort).
- FireWire (IEEE 1394).
- LPC bus exposed userspace (rămâne intern firmware).

### Închidere 4.2
- Toate bus-urile listate au driver(e) reference, suite teste verde.

---

## 4.3 Device tree, ACPI, SMBIOS

### Scop exact
A integra mecanisme firmware-side de descriere a HW-ului: ACPI (x86_64, ARM64-server), DT (ARM64 embedded, RISC-V), SMBIOS (toate, pentru identitate platformă).

### Sub-sisteme
- `fw::acpi` — parser tabele (RSDP/XSDT/MADT/SRAT/SLIT/MCFG/HMAT/CEDT/IORT/SPCR/DBG2), AML interpreter, _OSI/_OSC negotiation.
- `fw::dt` — flattened DT parser, overlay support, of-match.
- `fw::smbios` — DMI tables parsing pentru chassis identification, BIOS info.
- `fw::iort` — ARM IORT pentru SMMU + ITS topology.
- `fw::cedt` — CXL CEDT pentru CFMWS.

### AML interpreter (ACPI)
- Subset: control methods needed for boot, hotplug, suspend/resume, thermal, battery.
- Implementare în Rust safe; full safety, no ACPI table memory write-through to physical bypass MM.

### Interfețe
```
ax_fw_get_table(name) -> &[u8]
ax_fw_acpi_eval(method_path, args) -> AmlResult
ax_fw_dt_query(node_path) -> DtNodeRef
```

### Politici securitate
- AML eval gated (`CapAcpiEval`).
- DT overlays signed (overlay manifest).

### Edge cases
- ACPI table corruptions: refuz tabel, fallback la default.
- DT cyclic phandle: detect & abort parse with error.

### Limite
- AML method depth max 256.

### Teste
- Corpus parsare pe ACPI/DT real-world tables (Linux fw blobs).
- Fuzz AML interpreter.

### Producție
- 0 panics pe corpus 100k tables.

### NU se implementează
- ACPI 1.x legacy (cerem 6.5+).
- AML escape la fizic.

### Închidere 4.3
- Suite ACPI/DT verde pe matrix server + embedded.

---

## 4.4 Power management & DVFS

### Scop exact
A coordona consumul energetic la nivel sistem: device PM, CPU PM (vezi și 3.9), suspend system, hibernate.

### Suspend modes
- **s2idle** (light sleep, OS oprește activitate, CPU idle deep).
- **s2ram** (suspend-to-RAM, devices off, RAM refresh).
- **s2disk** (hibernate, image scrisă encrypted pe disk, system off).

### Sub-sisteme
- `pm::devices` — PM domains, runtime PM.
- `pm::system` — orchestrator suspend/resume, ordered freeze of services.
- `pm::hibernate` — image creator, ML-DSA semnat, axcrypt-encrypted.
- `pm::thermal` — passive (DVFS down) + active (fan, throttle) zones.
- `pm::battery` — userspace `axbatd` reads from drivers.

### Algoritmi
- Suspend: 4-phase freeze (userspace → kernel threads → drivers → CPUs).
- Hibernate image: page-fragment scan; dirty-only pe re-hibernate (incremental).
- Thermal zones: PID controller pe temp target.

### Politici securitate
- Hibernate image semnată + criptată; resume verifică ambele.
- `CapSystemPower` necesar pentru suspend/hibernate command.

### Edge cases
- Device refuză suspend (active DMA): abort suspend, restore.
- Wakeup source neașteptat: log + continue.

### Limite
- Hibernate image < 75% RAM (pentru a încăpea metadata).

### Teste
- Suspend/resume cycles 10k.
- Hibernate cycle 1k.
- Thermal stress.

### Producție
- s2ram resume < 500 ms.
- s2disk resume < 5s P99 (NVMe).

### Închidere 4.4
- Suite PM verde pe HW reference per arh.

---

## 4.5 Hot-plug & live driver replacement

### Scop exact
A susține adăugarea/eliminarea de hardware în timpul rulării și înlocuirea unui driver UMD fără restart sistem.

### Mecanisme
- Bus hotplug (PCIe, USB, CXL).
- Driver hot-swap: orchestrator `axdrvmgr` poartă state minim între versiuni; noul driver primește handoff structurat.
- Quiesce → handoff state → swap → resume.

### Algoritm handoff
1. `axdrvmgr` notifică driver vechi: `prepare_handoff()` → returnează blob `OpaqueState`.
2. Pause IRQs and pending IO via shim (kernel queues continue, but not drained to old driver).
3. Spawn new driver process, pass `(DeviceHandle, OpaqueState)`.
4. New driver `adopt(state)` → drains pending → re-arms IRQs.
5. Old process exit clean.

### Politici securitate
- Noul driver semnat și capabilities ≤ vechi.

### Edge cases
- New driver `adopt` fail: rollback la vechi (dacă încă alive) or restart cycle.
- DMA in-flight: drain prin IOMMU pause + flush.

### Teste
- Live swap pe nvme storage cu IO continuu (0 erori vizibile filesystem).

### Producție
- Driver swap window cu IO pauză < 50 ms.

### Închidere 4.5
- Reference live-swap pe NVMe + NIC validat.

---

## 4.6 Driver SDK

### Scop exact
A oferi developerilor de drivere o suită completă: librării Rust (default) și C (compat), code generators, simulator hw, certification harness.

### Componente SDK
- `axdrv-rs` — runtime: trait `Driver`, helpers MMIO/DMA/IRQ/IPC.
- `axdrv-c` — header-only C API (compat).
- `axdrv-mock` — emulator de bus pentru unit tests.
- `axdrv-cert` — certification suite obligatoriu pentru repo oficial.
- `axdrv-gen` — generator boilerplate din schema device.
- Documentație: „AXON Driver Author Guide", „SDK Reference".

### Reguli code style
- `unsafe` doar în SDK în primitive MMIO; toate driverele scriu safe Rust.
- Lints custom: no global mutable, no panic in IRQ path.

### Test harness
- Unit tests obligatorii > 80% line coverage.
- Cert suite: probe/IRQ/DMA/PM/error injection scenarios.

### Producție
- Driver developer poate scrie un driver virtio-net minimal funcțional în < 500 LOC.

### Închidere 4.6
- SDK publicat cu versiune, exemple, doc, suite cert verde.

---

---

# Partea V — Filesystem Stack

## 5.1 VFS layer

### Scop exact
A oferi un strat de abstractizare unificat peste toate filesystem-urile (locale, rețea, pseudo) astfel încât userspace-ul să interacționeze prin handle-uri și operațiuni standard, fără cunoaștere a backend-ului.

### Responsabilități
- Tabel global de mount points (per namespace).
- Path resolution cu suport `..`, simbolic links, bind mounts, overlay.
- Object cache: dentry cache, inode cache, page cache (delegat MM).
- Permission check (DAC + capability layer).
- Notification: inotify-class (`axwatch`).
- Quotas, atribute extinse (xattr), ACL-uri.
- Async I/O: integrare cu `axring` (toate operațiunile au varianta async).

### Sub-sisteme
- `vfs::namespace` — per-process FS namespace tree.
- `vfs::mount` — mount tree, propagation flags (private/shared/slave/unbindable).
- `vfs::dcache` — dentry hash + LRU.
- `vfs::icache` — inode hash + reclaim.
- `vfs::pagecache` — interfață către MM page cache.
- `vfs::perm` — DAC + capability check.
- `vfs::xattr` — namespaced (`security.*`, `user.*`, `system.*`, `trusted.*`).
- `vfs::watch` — event delivery prin `axring`.
- `vfs::quota` — per-user, per-project, per-cgroup.

### Sub-sub-sisteme
- `vfs::namespace::clone` — `unshare(NS_FS)`-equivalent.
- `vfs::mount::propagation` — pe modelul Linux peer groups.
- `vfs::dcache::rcu` — read-side fără lock; update RCU.
- `vfs::pagecache::readahead` — predictiv (sequential, file-pattern).
- `vfs::pagecache::writeback` — dirty thresholds, periodic + sync.

### Interfețe publice
```
ax_open(path, flags, perms?) -> FileHandle           // sync wrapper
ax_openat(dir_handle, path, ...) -> FileHandle
ax_read(fh, buf, offset?) / ax_write(fh, buf, offset?)
ax_pread/ax_pwrite (positional)
ax_ring_submit(ring, sqe { op: read|write|fsync|... })  // async path
ax_stat(fh|path) -> Stat
ax_fstatat(dir, path, flags) -> Stat
ax_unlink/ax_link/ax_symlink/ax_rename
ax_mkdir/ax_rmdir
ax_xattr_get/_set/_list/_remove
ax_mount(source, target, fstype, opts) -> ()        // requires CapMount
ax_umount(target, flags) -> ()
ax_watch_create() / ax_watch_add(fh, mask) / ax_watch_events(ring)
```

### Structuri principale
```rust
struct Mount { id, root: DentryRef, fs: FsRef, parent: Option<MountId>, propagation: PropFlags }
struct Dentry { name: SmallString, parent: WeakDentryRef, inode: Option<InodeRef>, children: HashMap<...> }
struct Inode { id, fs, kind: InodeKind, mode, owner: Principal, size, blocks, times, xattrs }
struct File { inode: InodeRef, pos: AtomicU64, flags, capabilities: CapHandle }
```

### Algoritmi
- Path lookup: RCU walk, fallback ref-walk pe miss; loop detection prin `symlinks_followed` counter (max 40).
- Dentry cache: LRU + negative entries; eviction priority bias (negative entries first).
- Readahead: 2-mode (sequential + random) auto-detect prin gap analysis.
- Writeback: per-inode dirty list; flushers per device cu I/O scheduler awareness.

### Fluxuri
- **open**: namespace lookup → resolve path (mount-cross-aware) → permission check → fs `lookup` → install File handle → return.
- **read async**: SQE submitted → axring backend invokes fs op → page cache hit fast path; miss → block layer read → CQE.
- **rename**: cross-fs interzis (returnează `EXDEV`); intra-fs: fs `rename` cu lock ordering canonic (parent dirs ordered by inode id).

### Stări
- File: `Open → ReadingOrWriting → Syncing → Closed`.
- Mount: `Mounting → Active → Unmounting → Detached`.

### Politici de securitate
- Toate accesele au check DAC + capability `Read|Write|Exec` din handle.
- Mount cere `CapMount` plus că target-ul nu e protejat de policy MAC.
- xattr `security.*` cere `CapXattrSecurity`.
- Symlink cross-namespace blocked default.

### Politici de eroare/recovery
- ENOSPC: returnat la write; pagecache nu acumulează dirty fără fallback.
- I/O error la writeback: marchează inode `IO_ERROR`, propagă la `fsync`.
- Mount fail: rollback complet, namespace neschimbat.

### Dependințe
- MM (page cache).
- Capability subsystem.
- Block layer (5.5).

### Limite
- Path max 4096 bytes.
- Filename max 255 bytes (UTF-8).
- Open files per process: 65536 default (configurabil).
- Mount points per namespace: 65536.

### Edge cases
- Symlink loop: max depth 40 → `ELOOP`.
- Filename conflicts între encodings: enforced UTF-8 NFC normalize la create (nu reject pe lookup).
- Unmount cu open handles: `EBUSY` sau detach lazy (`MNT_DETACH`-equivalent).

### Teste
- POSIX FS test suite (xfstests-like).
- Property-based: rename invariants, link counts.
- Concurrency stress: 1k threads pe același fs.
- Fuzz: path parser, xattr names.

### Producție
- `open+stat+close` pe path 8 components, cache hit < 1.5 µs.
- 1M ops/sec pe single-fs cache hot.
- 0 dentry leaks în 1 an testing.

### NU se implementează
- Implicit case-insensitive globally (FS specific opt-in).
- ACL-uri NFSv4 ca model unic — POSIX ACL este modelul primar; NFSv4 ACL doar peste NFS.

### Închidere 5.1
- POSIX-2024 conformance suite verde.
- Toate operațiunile au varianta async în axring.

---

## 5.2 Local filesystems

### Scop exact
A oferi filesystem-uri locale pentru date persistente, cu AXFS ca implementare nativă recomandată și suport read/write pentru ext4 și XFS, plus read-only pentru formate de schimb.

### Filesystem-uri suportate
- **AXFS** (default, nativ): copy-on-write, snapshots, checksums, encryption, integrare directă cu page cache & ML-DSA-signed transaction log. Inspirat de Btrfs/ZFS/bcachefs cu safe-Rust core.
- **ext4-compat**: read/write, journal mode default, fsck inclus.
- **XFS-compat**: read/write, large-volume optimized.
- **exFAT**: read/write pentru media externe.
- **ISO9660 + UDF**: read-only optical/image.
- **FAT32 (VFAT)**: read/write doar pentru ESP/boot media.
- **NTFS-compat**: read/write via NTFS3-class driver (UMD).

### Variante alternative analizate (pentru AXFS)
| Candidat | Pro | Contra | Verdict |
|---|---|---|---|
| ZFS | mature | licență CDDL incompat | respins |
| Btrfs | flexibil | stabilitate variabilă | inspirational |
| bcachefs | modern | tânăr | inspirațional |
| AXFS (nou, Rust) | safe, taylor pentru AXON | trebuie scris | **ales** |

### Sub-sisteme AXFS
- `axfs::on_disk_format` — superblock + chunk tree + extent tree + inode tree + metadata B-trees, all CoW.
- `axfs::transaction` — atomic group commit, journal-of-trees, ML-DSA semnat per transaction batch.
- `axfs::checksum` — BLAKE3 per block (data + metadata).
- `axfs::compression` — Zstd (default level 3), LZ4 (latency-sensitive).
- `axfs::encryption` — per-file or per-subvolume; AES-256-XTS data + AES-256-GCM metadata, key from `axkms` (vezi 7.5).
- `axfs::snapshot` — atomic, instant, free; differential block lists.
- `axfs::send_recv` — incremental snapshot streaming.
- `axfs::scrub` — background checksum verify + auto-repair from replica/RAID.
- `axfs::raid` — built-in RAID 0/1/10/5/6/Z (RAID-Z double parity), stripe + mirror.

### Interfețe publice (CLI și API)
```
axfs format /dev/X --features encryption,compression=zstd
axfs subvolume create /mnt/sub
axfs snapshot /mnt/sub /mnt/snap-2026-04-28
axfs scrub start /mnt
axfs send /mnt/snap-1 | axfs recv /backup
```

### Algoritmi
- B-tree generic CoW, leaf size 16 KB.
- Extent encoding: variable length, tail packing pentru small files (< 4 KB inline în inode).
- Compression: per-extent decision based on entropy heuristic; abort dacă ratio < 0.9.
- Free space: bitmap + B-tree of extents (hybrid pentru O(log N) alloc).
- Scrub: priority-queue oldest-first, rate-limited.

### Fluxuri
- **Write path**: data → page cache dirty → writeback → compress (opțional) → encrypt (opțional) → checksum → CoW write → journal commit (atomic update root).
- **Read path**: page cache hit → fastpath; miss → extent lookup → block read → checksum verify → decrypt → decompress → cache.
- **Snapshot**: marchează tree-urile root ca shared, COW pe modificări ulterioare.
- **Scrub**: walk tree → verify checksum → if mismatch + RAID redundancy → reconstruct + rewrite.

### Stări
- Volume: `Mounting → Active → Quiescing → Unmounted`.
- Subvolume: `Created → Active → Snapshotted → Deleted`.
- Transaction: `Open → Committing → Committed`.

### Politici securitate
- Encryption key vine de la `axkms`; nu este stocată pe disc clar.
- Transaction journal semnat ML-DSA pentru tamper-evidence (recovery refuză journals semnate invalid).
- Scrub semnalează „silent corruption" cu timestamp + sector ca eveniment auditabil.

### Erori/recovery
- Power-loss: journal replay; never inconsistent on-disk.
- Block I/O error: try replica/RAID; if none, mark inode degraded; surface error to user.
- Checksum mismatch fără replica: refuse read, return `EIO` cu detail.
- Catastrofic (superblock corrupt): backup superblocks copies (4 locuri); fsck cu rebuild de tree-uri.

### Limite
- Volume max: 2^64 bytes (efectiv exabytes).
- File max: 16 EB (limitat de inode size encoding).
- Subvolumes per fs: 2^32.
- Snapshots: 2^48.

### Edge cases
- Spațiu plin la commit: rezervă 1% emergency pentru metadata; transactions blocked but readable.
- Rapid snapshot/delete: scrub coordonează cu reclaim.
- TRIM/discard: emis în background batch.

### Teste
- xfstests-equivalent pe AXFS.
- Power-fail injection (zfs-style ztest).
- Long-run scrub valid.
- Corpus de bug-uri istorice ext4/btrfs ca regresii negative.

### Producție
- Sync write 4K random < 100 µs P99 pe NVMe.
- Sequential write throughput ≥ 95% bandwidth bare device.
- Snapshot creation < 50 ms even cu 100k subvolume existente.
- 0 silent corruption în 1 an testing.

### Compat layers ext4/XFS
- Drivere UMD separate, port din implementări upstream cu wrapper Rust.
- Goal: read/write fidelitate; nu adăugăm features proprii care break compat.

### NU se implementează
- ReiserFS, JFS, ZFS-on-Linux, Btrfs ca driver upstream (out of scope).
- F2FS (mobile-specific, pot evalua în viitor).

### Închidere 5.2
- AXFS reference + ext4/XFS compat verde pe xfstests.
- Power-loss zero-corruption garanție validată cu 100k cycles.

---

## 5.3 Network filesystems

### Scop exact
Filesystem-uri remote ca clienți; serverele lor sunt servicii userspace separate.

### Suport
- **NFSv4.2** client + server: state, file delegation, RDMA transport opțional, kerberos + ML-KEM hibrid auth.
- **SMB 3.1.1** client + server: signing + sealing obligatoriu, multichannel, RDMA (SMB Direct).
- **9P2000.L**: pentru VM-uri (host↔guest), virtio-9p transport.
- **AXFS-net**: protocol nativ (Cap'n Proto-class wire format), zero-copy RDMA, end-to-end PQC, sub-RPC (operations granulare).

### Sub-sisteme
- `nfs::client` (UMD service `axnfsd-client`).
- `smb::client` (`axsmbcd`).
- `axfs_net::client` și `::server`.
- `9p::client/server`.
- Cache layer: client-side caching cu lease/delegation pentru consistency.

### Algoritmi
- NFSv4.2 stateID management, recovery la server reboot.
- SMB lease oplock cu negociere.
- AXFS-net: leases capability-based, invalidări push.

### Politici securitate
- Toate: TLS 1.3 + ML-KEM hibrid pentru transport.
- Mount cere capability + autentificare server (cert pin sau Kerberos).

### Edge cases
- Server reboot: client recovery prin sequence id/state.
- Network partition: cache → stale-data sigur; require revalidation pe trigger.

### Teste
- Connectathon-class tests pentru NFS.
- SMB cifs-test-suite.
- Long-haul network with packet loss.

### Producție
- NFSv4.2 client throughput > 80% throughput AXFS local pe RDMA.

### NU se implementează
- NFSv2/v3 (legacy).
- AFP, NCP (deprecated).

### Închidere 5.3
- Suite per protocol verde.

---

## 5.4 Pseudo filesystems

### Scop exact
Filesystem-uri virtuale care expun obiecte kernel/sistem.

### Tipuri
- **`procfs`** (`/proc`): per-process info read-only.
- **`sysfs`** (`/sys`): device tree, parameters, buses.
- **`devfs`** (`/dev`): device nodes, dynamic.
- **`ramfs/tmpfs`** (`/run`, `/tmp`): RAM-backed cu folio-based.
- **`cgroupfs`** (`/sys/fs/axgroup`): hierarchies pentru `axgroup` (cgroup-equivalent).
- **`bpffs`** (`/sys/fs/bpf`): pinned BPF objects.
- **`tracefs`/`debugfs`** (gated): observability.
- **`configfs`-like**: declarative configuration of kernel objects.

### Politici
- `/proc`/`/sys` cu DAC + cap; sensitive entries hidden by default in unconfigured namespaces.
- `tracefs`/`debugfs` require `CapTrace`/`CapDebug`.

### Edge cases
- Iteration with concurrent process exit: dentry release safely; lookup returns `ENOENT`.
- Massive `/proc` tree on 100k procese: streaming reader, no full materialization.

### Teste
- Stress concurrent reads.
- Per-namespace isolation.

### Închidere 5.4
- Tabel canonical de pseudo files documentat și versionat.

---

## 5.5 Storage stack: block layer, multi-queue, NVMe, NVMe-oF, CXL tiering

### Scop exact
A oferi un strat de I/O block performant, multi-queue, cu suport NVMe nativ, NVMe-oF (TCP/RDMA/FC opțional), și integrare cu memory tiering CXL.

### Sub-sisteme
- `block::core` — `BlockDevice`, request queue per CPU.
- `block::mq` — multi-queue (analog Linux blk-mq), I/O scheduler pluggable (none, kyber-class, deadline).
- `block::pluggers` — request batching pe submit side.
- `block::dm` — device mapper: linear, stripe, mirror, snapshot, crypt, integrity, zero, error, multipath.
- `block::nvme` — driver UMD principal pentru NVMe local.
- `block::nvmeof` — NVMe over Fabrics (TCP, RDMA RoCE/iWARP).
- `block::cxl_mem_tier` — punte cu MM tiering pentru memorie CXL.mem (Type 3 devices).
- `block::sed` — Self-Encrypting Drive (TCG OPAL) management.
- `block::trim_discard` — coordinator pentru discard requests.

### Sub-sub-sisteme
- `block::mq::sched::kyber` — adaptive batching by latency target.
- `block::mq::sched::none` — pure FIFO, ideal pentru NVMe SSD-uri rapide.
- `block::dm::crypt` — `axcrypt` integration with `axkms`.
- `block::dm::integrity` — Merkle tree integrity per sector (HMAC-SHA-256 / KMAC-256).
- `block::nvme::sva` — Shared Virtual Addressing când controllerul suportă.

### Interfețe
```
ax_block_open(dev_path, flags) -> BlockHandle
ax_block_io(bh, op, lba, buf, axring_sqe) -> ()        // async via axring
ax_block_flush/ax_block_discard
ax_dm_create(name, table, opts) -> DmHandle
```

### Algoritmi
- Multi-queue: cpu→queue map; locking-free fast path per queue.
- Plug/unplug: batching pe submit cu unplug timeout 100 µs sau queue size threshold.
- Kyber-class scheduler: latency target (ex 200 µs), throttle issue rate adaptive.
- CXL tiering: hot pages stay în DRAM, cold migrate la CXL.mem; controlled de daemon `axtier` (3.2).

### Fluxuri
- **Write IO**: app → axring SQE → block layer → optional dm_crypt encrypt → NVMe SQE → doorbell → completion → CQE → app.
- **NVMe-oF**: același flow, transport diferit (TCP frame sau RDMA WRITE/READ).

### Stări
- Block device: `Discovered → Active → Quiescing → Removed | Failed`.
- Multipath: `Active(N paths) → Degraded(failing path) → Restored`.

### Politici securitate
- Encryption-at-rest mandatory pentru volume marcate „sensitive" (policy în axkms).
- SED keys held in TPM / axkms.
- NVMe sanitize/secure-erase comandă cu cap dedicată.

### Erori/recovery
- Path failure (multipath): failover instant.
- Drive failure: dm-mirror/RAID rebuild background.
- Integrity mismatch: error to caller cu sector + LBA.

### Limite
- Max 4096 block devices live.
- Max 1024 queues per device.

### Edge cases
- Drive cu LBA 0 unaligned (some SATA legacy): refuz format AXFS, accept ca legacy ro.
- NVMe-oF disconnect: queue paused, retry policy backoff.

### Teste
- fio matrix mixed RW (4K rand, 1M seq).
- dm-crypt encryption performance.
- NVMe-oF over loopback + over network with chaos injection.

### Producție
- Local NVMe 4K rand-read latency < 50 µs P99.
- 4K rand-IOPS ≥ 90% of bare device max.
- NVMe-oF TCP < 100 µs P99 added latency.

### NU se implementează
- SCSI legacy parallel.
- IDE/PATA.

### Închidere 5.5
- Suite multi-queue + NVMe + NVMe-oF + dm reference verde.

---

## 5.6 Volume management, snapshots, encryption-at-rest

### Scop exact
Layer logic peste device-uri block: volume groups, logical volumes (echiv LVM2), snapshots, integrate cu AXFS native + dm.

### Sub-sisteme
- `vol::pv/vg/lv` — Physical/Volume Group/Logical Volume model.
- `vol::snapshot` — copy-on-write or redirect-on-write (RoW) snapshots la nivel volum.
- `vol::thin` — thin provisioning.
- `vol::cache` — caching layer (SSD over HDD), write-back/-through/-around modes.
- `vol::crypt` — per-volume encryption (axcrypt).
- `vol::integrity` — per-block HMAC.

### Algoritmi
- Allocation: best-fit cu wasteland coalescing.
- Snapshots: pointer tree; reclaim on delete.

### Politici securitate
- Crypt cere cheie via axkms; volumul nu se montează fără.

### Edge cases
- Snapshot chain depth > 1024: rejectă (perf risk); recomandă flatten.

### Teste
- Snapshot/clone consistency.
- Power-fail.

### Producție
- Snapshot creation < 100 ms.
- Thin alloc overhead < 5%.

### Închidere 5.6
- Suite verde + integrare AXFS demonstrată.

---

---

# Partea VI — Network Stack

## 6.1 NIC layer & fast path

### Scop exact
A oferi o cale de date NIC ↔ aplicație performantă, cu suport zero-copy, hardware offload, și extensibilitate prin programe BPF-class la nivel de driver.

### Arhitectură generală
- **Slow path** (control plane): rare, complex, în userspace (configuration, routing daemons, DHCP, ND, ICMP error handling).
- **Fast path** (data plane): hot, pe ring buffers; unul dintre 3 modele:
  1. **Kernel resident TCP/IP** (default, generic).
  2. **axxdp** — programe verificate atașate la driver pentru filter/redirect, asemănător XDP (Linux), dar cu safe-Rust verifier; runtime în driver UMD shim cu helpers limitate.
  3. **User fast path** (`axdpdk-class`) — driver expune ring direct la o aplicație privilegiată (cap `CapNicRaw`), bypass stack pentru NFV/VRouter/load balancers.

### Sub-sisteme
- `net::nic::driver` — drivere UMD per familie (Intel ixgbe/i40e/ice/idpf, Mellanox/NVIDIA mlx5, Broadcom bnxt, Realtek r8169, virtio-net, modern NPU SmartNIC).
- `net::nic::ring` — descriptor ring abstract (RX/TX), event-driven via `axring`.
- `net::nic::offload` — checksum, TSO, GRO, RSS, LRO, GSO partial offload negotiation.
- `net::nic::xdp` (axxdp) — program loader, verifier, helpers.
- `net::nic::kbypass` — direct-attach mode.
- `net::nic::tc` (axtc) — traffic control hook (queue disciplines).
- `net::nic::lag` — Link Aggregation (LACP, active-backup, balance-xor).

### Sub-sub-sisteme
- `net::nic::offload::rss` — multi-queue RX, hash configurable (Toeplitz default; XOR fallback).
- `net::nic::offload::tls` — kTLS inline encrypt/decrypt cu cheie din axkms.
- `net::nic::offload::aRFS` — accelerated Receive Flow Steering.
- `net::nic::xdp::verifier` — analiza statică, bounds checking, no infinite loop, max 1M instructions executed by program.
- `net::nic::xdp::actions` — `Pass | Drop | Tx | Redirect | Trap`.

### Interfețe publice
```
ax_nic_list() -> Vec<NicInfo>
ax_nic_set_state(nic, state) -> ()
ax_nic_attach_axxdp(nic, prog_handle, hook_point) -> ()
ax_nic_kbypass_attach(nic, queue_id, ring_handle) -> ()
ax_tc_attach(nic, qdisc_def) -> ()
```

### Algoritmi
- **Polling vs IRQ**: NAPI-style; budget per poll, switch la IRQ disable când traffic > threshold.
- **GRO**: coalescing TCP segments în skb-equivalent (axbuf).
- **RSS hash**: Toeplitz cu key per-NIC randomizat la boot.

### Fluxuri
- **RX**: NIC DMA in axbuf → IRQ wake driver → driver poll ring → optional axxdp action → if Pass → push către L2 → L3 → L4 → socket queue.
- **TX**: socket → L4 → L3 → L2 → driver TX ring → DMA out → completion.
- **kbypass**: aplicația deține ring; NIC DMA direct în memoria aplicației (mapată cu IOMMU scoped).

### Stări
- NIC: `Down → Initializing → Up | Carrier-down → Active → Suspending → Down`.
- axxdp prog: `Loaded → Verified → Attached → Detached → Unloaded`.

### Politici securitate
- `kbypass` cere cap `CapNicRaw`; permite traffic spoofing logic, deci high-trust.
- axxdp programs semnate sau scrise local cu user prompt.
- TLS offload: cheile NU părăsesc enclava axkms / TPM-derived KEK.

### Erori/recovery
- NIC reset on tx hang (watchdog 5s default).
- Link flap rate-limit; alert at threshold.
- Ring overflow: drop counter + visible în metrics.

### Limite
- Max 4096 NICs per host.
- Max 256 queues per NIC.
- axxdp prog size max 256 KB.

### Edge cases
- MTU mismatch path: PMTUD via ICMP; TCP fall back; UDP raise error.
- Jumbo frames (9K): support, but only if all path supports.
- Hardware GRO bug → fallback software.

### Teste
- pktgen-class injection.
- TCP throughput single-flow target ≥ 95% line-rate (100G NIC).
- Latency P99 RTT loopback < 5 µs.
- Fuzz axxdp programs.

### Producție
- 100 Gbps line-rate forwarding cu axxdp redirect.
- < 0.1% drop pe burst standard (DCB profile).

### NU se implementează
- TX/RX in-kernel cooked sockets cu privilegii ambient.
- Hardware-specific quirks fără manifest semnat.

### Închidere 6.1
- Drivere reference (mlx5, ice, virtio-net, r8169, ixgbe) verde.
- axxdp verifier cu safety proof subset (Coq/Lean).

---

## 6.2 L2 (Ethernet, VLAN, bridging, bonding)

### Scop exact
Layer 2 funcțional complet: framing, VLAN, bridging multi-port, bonding/teaming, STP/RSTP/MSTP opțional pentru server.

### Sub-sisteme
- `net::l2::ethernet` — frame assembly/parse.
- `net::l2::vlan` — 802.1Q + QinQ + 802.1ad.
- `net::l2::bridge` — software bridge cu FDB; integrare cu hw bridge offload (DSA — distributed switch arch — pentru NIC switching).
- `net::l2::stp` — STP/RSTP/MSTP (PVST+ optional).
- `net::l2::lacp` — 802.3ad LAG.
- `net::l2::lldp` — discovery (rulează ca service `axlldpd`).
- `net::l2::macvlan/vlan` — virtual interfaces.
- `net::l2::macsec` — IEEE 802.1AE encryption.

### Politici securitate
- MACsec keys via axkms.
- Bridge port admin cere `CapNet`.

### Edge cases
- VLAN translation cross-bridge.
- LACP partner timeout: failover < 1s.

### Teste
- IEEE conformance suite per protocol.

### Producție
- Bridge FDB lookup < 100 ns.

### Închidere 6.2
- Toate protocoalele cu suite verde.

---

## 6.3 L3 (IPv6-first, IPv4 dual-stack, SRv6)

### Scop exact
Layer 3: routing IPv6 (primar) + IPv4 (compat), neighbor discovery, ICMP, segment routing IPv6 (SRv6), policy routing, multicast.

### Sub-sisteme
- `net::l3::ipv6` — header v6, extension headers, fragment, ND, RA/RS, DAD.
- `net::l3::ipv4` — header v4, fragment, ARP.
- `net::l3::route` — FIB (Forwarding Information Base), LPM trie (mtrie/lpm-trie).
- `net::l3::policy` — multiple routing tables, rules.
- `net::l3::srv6` — SRH parse, segment endpoints, behaviors (End, End.X, End.DT4/6, End.B6).
- `net::l3::mcast` — IGMPv3, MLDv2.
- `net::l3::tunnel` — GRE, IPIP, VXLAN, GENEVE, WireGuard.
- `net::l3::nat` — NAT44, NAT66, NPTv6, conntrack (axconn).

### Algoritmi
- LPM: SAIL/Poptrie-class for FIB; O(1) lookup w/ vector ops on x86_64 (AVX2/AVX-512), NEON pe ARM, RVV pe RISC-V (when avail).
- Conntrack: hash table cu LRU eviction; O(1) lookup.
- ND: stateful per-interface entries with reachability state machine.

### Politici securitate
- IPv6 default: SLAAC privacy extensions; stable identifier optional.
- ARP/ND spoofing detection: log + optional drop.
- ICMP rate limit per source.

### Edge cases
- Fragmentation reassembly cu memory pressure: fastpath drop > threshold.
- SRH adversarial: depth check, segment count cap.

### Teste
- TAHI/IPv6 conformance.
- LPM stress.
- Fuzz parsers.

### Producție
- Forwarding 100 Mpps single core (axxdp path).

### NU se implementează
- IPv4-only stack (stack-ul e dual; IPv4 nu poate fi singur).
- Mobile IPv6 (out of scope).

### Închidere 6.3
- TAHI verde, performance gates trecute.

---

## 6.4 L4 (TCP-BBRv3, UDP, QUIC, SCTP)

### Scop exact
Layer 4 modern: TCP cu BBRv3 + reordering, QUIC nativ kernel-assisted, UDP, SCTP.

### Sub-sisteme
- `net::l4::tcp` — RFC 9293 + extensions (TFO, MPTCP optional, ECN++, ACE).
- `net::l4::tcp::cc` — congestion control: BBRv3 default, CUBIC fallback, plus pluggable BPF-class CC.
- `net::l4::udp` — RFC 768 + GSO/GRO.
- `net::l4::quic` — kernel-assist (encrypted segment offload), majoritatea logicii în userspace lib `axquic`.
- `net::l4::sctp` — RFC 9260, peste IP nativ + tunnels.

### Algoritmi
- TCP send: tx queue cu pacing (BBR pacing rate).
- Receive: SACK, RACK loss detection, ECN-AccECN.
- QUIC ACK frames offload pentru high-throughput streams.

### Politici securitate
- SYN cookies activate la SYN flood detection.
- TCP-MD5 + TCP-AO (RFC 5925) suport.
- QUIC TLS 1.3 obligatoriu (vezi 6.7).

### Edge cases
- TCP zero window persistence.
- Bufferbloat: BBR mitigates; FQ pacing default.
- QUIC migration între interfețe.

### Teste
- packetdrill scripts.
- Long-haul (100ms+ RTT) BDP fill efficiency.
- QUIC interop (IETF interop).

### Producție
- TCP single-flow 25 Gbps full saturation, single core.
- QUIC overhead vs raw UDP < 8% throughput.

### Închidere 6.4
- packetdrill suite verde + interop QUIC verde.

---

## 6.5 Sockets & io_uring-style async

### Scop exact
API socket POSIX-compatibil (compat) + API nativ axring pentru high-perf async.

### Mecanisme
- POSIX sockets: BSD API, BSD addr structs, `socket/bind/listen/accept/connect/send/recv/...`.
- Native: `axring` opcodes pentru `send/recv/sendmsg/recvmsg/accept/connect/sendfile/splice/multishot-accept/multishot-recv`.
- Multishot operations: o singură submisiune produce N completări (accept loop, recv loop).

### Algoritmi
- Submission: batch-friendly; accept-multishot pentru servere.
- Buffer pools: registered buffers pentru zero-copy.
- Provided buffers (axring): kernel ia buffer din pool al user-ului la momentul completării.

### Politici securitate
- Capability per socket family (CapNetInet, CapNetUnix, CapNetRaw).
- Per-socket policy: bind range, connect target restricții.

### Limite
- Max 1M sockets per host.
- Backlog per listener configurable, max 65535.

### Edge cases
- Half-closed connections handled per RFC.
- Rapid accept on saturated server: backlog overflow drops new SYN; visible în metrics.

### Teste
- Long-run echo benchmark (1M conn).
- Socket option matrix.

### Producție
- accept rate > 1M/s pe socket multishot.

### Închidere 6.5
- POSIX-compat suite + native axring suite verde.

---

## 6.6 Firewall & traffic control (eBPF-class)

### Scop exact
Filter, NAT, mark, QoS, observability rețea — implementate prin programe `axbpf` la hook points definite (XDP-class, tc-class, cgroup-class, socket-class).

### Hook points
- `axxdp` (driver level RX).
- `axtc::ingress/egress` (qdisc level).
- `axconn` (conntrack hooks: pre-routing, post-routing, forward, input, output).
- `axsk` (socket-level filtering).
- `axgroup_skb` (per cgroup).

### Sub-sisteme
- `axbpf::loader` cu verifier (vezi 6.1 axxdp verifier).
- `axfw::policy` userspace daemon care compilează policy declarativ → axbpf programs.
- `axfw::rules` UI: rule-based, port + cidr + l7-marker (DPI hook din userspace).

### Algoritmi
- Rule compilation: BDD/decision tree → axbpf program.
- Conntrack: state machine RFC 5382/5508/5382 — full + partial states.

### Politici securitate
- Programs signed sau cap `CapNetAdmin` + user prompt.
- Default deny inbound new (server roles override).

### Edge cases
- Rule explosion: compiler optimizes; warn at > 100k rules.

### Teste
- nftables-style test corpus.

### Producție
- 1M rule eval < 5 µs P99 cu compiled axbpf.

### NU se implementează
- iptables legacy syntax (only declarative axfw policy).

### Închidere 6.6
- Suite firewall + conntrack verde.

---

## 6.7 TLS 1.3 + post-quantum, kTLS offload

### Scop exact
A integra TLS 1.3 ca cetățean primar al stack-ului, cu PQC hibrid default și offload hardware/inline.

### Sub-sisteme
- `tls::core` — protocol în userspace lib `axtls` (Rust, audited).
- `tls::kkt` — kTLS / kQUIC kernel data path post-handshake.
- `tls::pqc` — ML-KEM hibrid X25519+ML-KEM-768 (default), Ed25519+ML-DSA-65 pentru cert auth.
- `tls::ca` — CA store (Mozilla list + system overrides), revocation (CRLite-class + OCSP must-staple).

### Algoritmi
- Cipher suites: TLS_AES_256_GCM_SHA384, TLS_CHACHA20_POLY1305_SHA256.
- Key exchange: hybrid X25519+ML-KEM-768 (preferred), X25519, ML-KEM-768 (PQC-only opt-in).
- Cert algorithms: Ed25519+ML-DSA-65 hybrid (preferred), Ed25519, ECDSA-P256, ML-DSA.

### Politici securitate
- TLS < 1.3 deny.
- SNI required client side default.
- Certificate Transparency required for public PKI.
- Cert pinning available.
- 0-RTT: opt-in per service; require replay protection.

### Edge cases
- Mid-connection rekey.
- PQC negotiation downgrade attempts: detect și abort.

### Teste
- TLS interop matrix (OpenSSL, BoringSSL, NSS, GnuTLS, rustls upstream).
- PQC hybrid interop (per IETF drafts).

### Producție
- kTLS sendfile throughput ≥ 90% raw socket.
- Handshake cu PQC hibrid < 5% latency overhead vs classical.

### Închidere 6.7
- Audit security pe `axtls`.
- PQC hibrid validat în CI continuu.

---

## 6.8 Routing daemons API, RDMA, user fast path

### Scop exact
A integra daemons routing (BGP/OSPF/IS-IS/RIP), RDMA (RoCEv2, iWARP, IB), și fast user-space data plane.

### Routing daemons API
- `axfib` API: install/withdraw routes, batch atomic.
- `axrtnl`-class events: link up/down, addr add/del, route changes.
- Servicii reference: `axfrr` (FRR-class fork), `axbird` (BIRD port).

### RDMA
- `rdma::core` — verbs API.
- `rdma::roce_iwarp_ib` — drivers via UMD with HW privilege.
- Integration with NVMe-oF, AXFS-net, MPI-class workloads.

### User fast path
- `kbypass` (vezi 6.1).
- Use cases: NFV (Snort/Suricata-class IPS), service mesh sidecars, DPDK-class workloads ported to AXON.

### Politici securitate
- RDMA pkeys / GIDs scoped per app + IOMMU enforced.
- Fast path requires `CapNicRaw` + manifest signed.

### Edge cases
- RoCE without lossless fabric: fallback DCQCN with TX pacing.

### Teste
- BGP route convergence < 30s for 1M routes.
- RDMA bandwidth ≥ 95% link rate.

### Producție
- BGP daemon stable for 1M-route Internet table.
- RDMA tail < 5 µs P99 inter-host.

### Închidere 6.8
- Reference daemons + RDMA suite verde.

---

---

# Partea VII — Security Model

## 7.1 Capability-based access control (consolidare)

### Scop exact
Capabilitățile (vezi 3.6) sunt mecanismul fundamental de autorizare. Această secțiune consolidează regulile de policy ce se aplică sistemic și cum interacționează cu identitatea, MAC, sandbox, și auditing.

### Reguli sistemice
- Niciun apel sistem care manipulează resurse externe nu acceptă „nume ambient global"; tot accesul trece prin `Handle`.
- Caps sunt:
  - **Neforjabile**: kernel garantează unicitate (object_id × generation × rights).
  - **Atenuabile**: derived caps au rights ≤ parent.
  - **Revocabile**: cascade DFS instant; consumatorii primesc `EREVOKED`.
  - **Transferabile** doar prin IPC explicit (axport message cu attached caps list).
- Niciun „set capabilities" la nivel proces nu se modifică implicit (no `setcap`-time-magic). Tranzitions sunt explicite prin axbroker.

### Identity model
- `Principal` = (PrincipalId, Role, AuthContext).
- `PrincipalId`: 128-bit, derivat dintr-un identity provider (local user db, enterprise IdP, cloud IAM).
- `Role` = colecție denumită de capabilities, definită declarativ în `axpolicy`.
- `AuthContext` = (auth_method, factor_count, expires_at, attestation_state).

### axbroker (Capability Broker)
Service T4 care:
- Acceptă request-uri runtime: `RequestCap(object_class, rights, justification)`.
- Decide pe baza policy (axpolicy) + opțional user prompt (UI: tray, headless: deny default).
- Audit log cu motivație.

### Politici de securitate
- Default deny la nivel de policy.
- Time-bounded caps default 24h pentru request-uri runtime; long-lived caps explicit declarate în manifest.
- Two-person rule pentru caps cu impact larg (`CapTrustedCa`, `CapPolicyEdit`, `CapKeyExtract`).

### Teste
- Property: monotonic rights derivation.
- Fuzz: cap forge/exfil attempts.
- Red team: confused-deputy scenarios.

### Producție
- 0 cap leaks demonstrate prin audit.

### Închidere 7.1
- Documentul „Capability Reference Catalog" enumeră fiecare cap definit în sistem cu owner + invariant.

---

## 7.2 Mandatory Access Control (label-based)

### Scop exact
Layer ortogonal capabilities: chiar dacă o cap permite o operație, MAC poate refuza. Folosit pentru containment cross-tenant, separation-of-duties, system hardening.

### Model
- **Etichete** atașate obiectelor (proces, fișier, socket, IPC port, device).
- **Reguli** declarative: `subject_label → object_label : op_set`.
- **Tipuri de modele acceptate**:
  - **Type Enforcement** (SELinux-style): default; policy în domeniu/tipuri.
  - **MLS / Bell-LaPadula** opt-in pentru workloads multilevel (gov/defense use).
  - **Biba integrity** opt-in.
- Implementare: `axmac` engine (kernel-resident, dar policy compilat din declarativ).

### Sub-sub-sisteme
- `axmac::engine` — verifică decizia înainte de operație.
- `axmac::loader` — încarcă policy semnată.
- `axmac::transition` — automatic domain transitions la exec.
- `axmac::log` — eveniments AVC-equivalent.

### Interfețe
```
ax_mac_load(policy_blob, sig) -> ()       // requires CapMacAdmin
ax_mac_label_get(handle) -> Label
ax_mac_relabel(handle, new_label) -> ()
```

### Algoritmi
- Decision: hash(subject_label, object_class, op) → bitmap allow.
- Cache decisions per-thread.

### Politici
- Boot intră în `enforcing` mode în Verified Boot; permissive doar dev.

### Edge cases
- New file label: derived from creating subject's transition rule.

### Teste
- Reference policy compile + enforce.
- Negative tests: each rule violation.

### Producție
- MAC overhead < 5% syscall throughput.

### Închidere 7.2
- Reference policy ship-uită; corpus tests verde.

---

## 7.3 Sandboxing & seccomp-equivalent

### Scop exact
A reduce suprafața de atac per proces: lista albă de syscall-uri, namespace-uri, resource limits, filesystem sandbox, network sandbox.

### Mecanisme
- `axfilter` — seccomp-class syscall filter cu programe `axbpf` mici (signed).
- Namespace-uri (PID-equivalent, mount, user, network, IPC, time, cgroup).
- `axsandbox` — service de wrapping (analog firejail/bubblewrap).
- Per-app data store (filesystem isolated under `/apps/<id>`).
- Network sandbox: app primește own netns + proxy explicit.

### Sub-sub-sisteme
- `axfilter::compile` — DSL → axbpf.
- `axsandbox::policy` — declarative profile per app.
- `axsandbox::brokers` — file-open broker, network broker (similar Chromium).

### Politici
- Apps default rulează sandboxed (manifest nu poate cere „no sandbox" decât cu cap special).

### Edge cases
- Syscall added în new ABI: filter implicit `EPERM` necunoscute.

### Teste
- Profile reference per app class (browser, editor, IDE).

### Producție
- Sandbox spawn < 30 ms.
- Filter eval < 50 ns per syscall.

### Închidere 7.3
- Reference profile per app class shipped.

---

## 7.4 Cryptography stack (FIPS-aligned + PQC)

### Scop exact
Single library kernel + userspace, audited, modular, crypto-agile.

### Sub-sisteme
- `axcrypto::core` — primitive: AES (128/256), ChaCha20/Poly1305, SHA-2, SHA-3, BLAKE3, HMAC, KMAC.
- `axcrypto::pkc` — public key: X25519, Ed25519, ECDSA-P256/P384, RSA (compat only, deprecated path).
- `axcrypto::pqc` — ML-KEM (512/768/1024), ML-DSA (44/65/87), SLH-DSA (SHA2/SHAKE), HQC (alt KEM).
- `axcrypto::sym_modes` — AES-GCM, AES-GCM-SIV, AES-XTS (storage), AES-CTR.
- `axcrypto::kdf` — HKDF, PBKDF2 (compat), Argon2id, KMAC.
- `axcrypto::rng` — CSPRNG (Fortuna-class) seeded HW + entropy from interrupts/timing.
- `axcrypto::tls_provider` — backend pentru `axtls`.
- `axcrypto::fips_mode` — opt-in mod care restricționează la algoritmi validați FIPS 140-3.

### Algoritmi recomandați (defaults)
- Sym AEAD: AES-256-GCM (HW), ChaCha20-Poly1305 (no HW).
- Hash: SHA-256 + BLAKE3.
- KDF: HKDF-SHA-256, KMAC-256, Argon2id (passwords).
- Asym sig: Ed25519+ML-DSA-65 hybrid.
- Asym KEM: X25519+ML-KEM-768 hybrid.
- Storage: AES-256-XTS data, AES-256-GCM metadata.

### Hardware acceleration
- AES-NI / VAES / AES-CE / RISC-V Zkne+Zknd.
- SHA-NI / SHA2-CE / RISC-V Zksh.
- AVX-512 / NEON / RVV pentru BLAKE3 + ChaCha20.
- Crypto offload via NIC kTLS și storage SED.

### Politici
- Constant-time enforced pentru toate operațiunile cu secret-dependent flow.
- Zeroize on drop pentru material crypto sensibil.
- No raw RSA new code; RSA only for legacy compat.

### Erori
- Fault detection: dual-execution + compare opțional pentru high-assurance configs (HSM-class workloads).

### Teste
- Wycheproof corpus.
- KAT (Known Answer Tests) per algorithm.
- Side-channel testing (TVLA-class) pentru implementări critice.
- FIPS lab cert path documented.

### Producție
- AES-256-GCM > 50 GB/s aggregate cu hw accel.
- BLAKE3 > 10 GB/s/core.
- 0 timing leaks în TVLA gate.

### NU se implementează
- DES/3DES/RC4/MD5/SHA-1 ca primitive utilizable (doar pentru parsing legacy in compat read-only).
- Custom „rolled" crypto.

### Închidere 7.4
- Audit extern al `axcrypto`.
- FIPS 140-3 path identificat sau cert obținut pentru build dedicat.

---

## 7.5 Key management

### Scop exact
Servicii sistem și aplicații accesează material criptografic prin `axkms` care abstractizează HW root of trust + sealed storage + policy.

### Sub-sisteme
- `axkms::core` — service userspace T4.
- `axkms::backends` — TPM 2.0, fTPM, Microsoft Pluton, AMD ASP, Apple/ARM RoT, RISC-V RoT.
- `axkms::keyring` — sealed key blobs pe disc, legate de PCR-uri.
- `axkms::policy` — when can a key be unsealed (PCR predicates, time, attestation).
- `axkms::api` — `Sign | Verify | Encrypt | Decrypt | Wrap | Unwrap | Derive`. Cheia nu părăsește enclava (TPM/secure element); aplicațiile primesc handle.

### Politici
- Toate secretele sistemului trec prin axkms; aplicațiile primesc capability la handle, nu la material.
- Rotation: scheduled + on-demand; policy-driven.
- Backup: sealed export cu PIN/recovery key + offline storage.

### Edge cases
- TPM lockout din PIN attempts: warn user, recovery via second factor.
- Firmware update care invalidează PCR-uri: pre-compute new PCR + reseal automat înainte de update.

### Teste
- Roundtrip per backend.
- Policy enforcement.

### Producție
- Sign op TPM-bound < 50 ms.
- Crypto handle ops < 5 µs (cache hot).

### Închidere 7.5
- Suite multi-backend verde.

---

## 7.6 Confidential computing

### Scop exact
A rula AXON ca host și ca guest în medii confidential (CVMs), cu attestation și fără ramuri de cod separate la nivel kernel.

### Mode-uri suportate (guest)
- **Intel TDX** (TD).
- **AMD SEV-SNP** (encrypted VM with attestation).
- **ARM CCA Realm**.
- **RISC-V CoVE** (TVM under TSM).

### Componente
- `cc::detect` — early init detectează modul (instrucțiuni / CPUID / DT property).
- `cc::memory` — gestionează shared/private pages, bounce buffers DMA, swiotlb-class.
- `cc::attest` — generare attestation reports (tdx_quote, snp_report, cca_token, cove_evidence).
- `cc::services` — discoverable interfaces (host call, RTMR/MR extend, key derivation).
- `cc::late_launch` (host side) — capacitatea de a porni un CVM subordonat.

### Reguli memorie
- Default „private" (encrypted); explicit `share()` pentru regiuni accesibile host (DMA bounce).
- Toate device IO trece prin shared regions cu validare.

### Attestation
- Format: COSE-Sign1 cu PQC hibrid (vezi 2.5).
- Verifier referință: `axattest-verifier`.
- Service consumer pattern: `request_attestation_token(audience, nonce) -> Token`.

### Politici
- Servicii care procesează date sensibile cer attestation token + verify chain înainte de a livra cheie/secret.
- Cross-CVM channels: doar prin socket TLS+attestation.

### Edge cases
- Live migration de CVM (TDX-Migration / SEV-MIG): re-attest după migrate, invalidate vechi token.
- Memory hot-add la CVM: re-validate region.

### Teste
- E2E attestation pe simulator + HW real (HW emulation pentru CCA / CoVE până devin GA).
- DMA bounce paths.

### Producție
- Boot guest CVM < 4s pe TDX.
- DMA cost overhead < 15% throughput vs non-CVM.

### Închidere 7.6
- AXON validat ca guest pe toate 4 plus host pentru ≥ 2.

---

## 7.7 Audit, integrity, measured boot continuum

### Scop exact
A oferi log auditabil tamper-evident al evenimentelor security-relevant + integrity verification a fișierelor sistem la runtime.

### Sub-sisteme
- `audit::log` — append-only, hash-chain (Merkle), semnătură ML-DSA periodică.
- `audit::events` — schema tipată (auth, privilege use, file access selectiv, policy change, crypto op).
- `axima` — IMA-class: măsurare fișiere la primul exec/mmap, comparație cu policy hash db.
- `axevm` — extended verification module (signature on binaries before exec).

### Algoritmi
- Hash-chain: BLAKE3 root extins în periodically anchored signature.
- IMA cache: dentry-keyed, invalidate on write.

### Politici
- `enforce` mode: refuz exec dacă hash nu match.
- Append-only log nu poate fi truncat decât prin policy + cap special.

### Edge cases
- Log spațiu plin: rotație cu sealed segments.
- Clock skew: log includes monotonic + wall.

### Teste
- Tamper detect.
- Long-run continuity.

### Producție
- Audit overhead < 3% syscall.

### Închidere 7.7
- Audit log validat pentru standarde (PCI/HIPAA/CC EAL gate).

---

## 7.8 Vulnerability response & disclosure pipeline

### Scop exact
Procesul prin care AXON tratează vulnerabilități: triage, patch, release, comunicare.

### Sub-sisteme (proces)
- `security@axon.os` adresă inbox.
- Coord triage într-o săptămână.
- CVE assigned via CNA (eligible).
- Embargo standard 90 zile sau coordinat cu reporters.
- Advisory + patch released sincronizat.
- Backport policy: suport security pe N-1 MAJOR pentru 2 ani.

### Componente tehnice
- Hot-patch infrastructure: kpatch-class livepatch pentru kernel + driver UMD restart cu state.
- Update channels: stable, critical-security (out-of-band).

### Politici
- Reproducible builds enable verification independentă a binariilor patched.
- SBOM publicat per release (SPDX/CycloneDX).
- Sigstore-class transparency log.

### Edge cases
- Vulnerabilitate hardware (Meltdown-class) — coordinate cu vendor; AXON release mitigations rapid.

### Teste
- Process drill anual.

### Producție
- MTTP (Mean Time to Patch) pentru critical < 14 days from disclosure.

### Închidere 7.8
- Process documentat public; SLA-uri publicate.

---

---

# Partea VIII — Userspace

## 8.1 libax (libc-class)

### Scop exact
Biblioteca standard a userspace-ului AXON: ABI nativ + POSIX-2024 superset. Două forme: librărie Rust idiomatică (`libax-rs`) + ABI C stabil (`libax-c`) pentru aplicații existente. Înlocuiește glibc/musl pe AXON.

### Responsabilități
- Wrapper syscalls native AXON (`ax_*`).
- Layer POSIX-compat (mapare `open` → `ax_open`, etc).
- stdio, string, locale, malloc.
- Threading (pthread compat) peste `ax_thread_*`.
- Memory allocator: `axmalloc` (mimalloc-class).
- DNS resolver, socket wrappers.
- Time conversions, calendar.
- Math (libm).
- Iterator/utility utils Rust.

### Sub-sisteme
- `libax::syscall` — wrappere directe.
- `libax::io` — fd/handle abstraction.
- `libax::stdio` — FILE* compat + Rust streams.
- `libax::pthread` — POSIX threads bridge.
- `libax::malloc` — `axmalloc` allocator (multi-arena, thread-cached, secure-by-default zero-on-free for small classes).
- `libax::resolv` — DNS stub resolver, integrare DoT/DoH/DoQ.
- `libax::nss` — name service switch (passwd/group/hosts).
- `libax::locale` — ICU-based, UTF-8 only.
- `libax::math` — libm (cu vector intrinsics când disponibile).
- `libax::time` — TAI/UTC conversions, tz.

### Sub-sub-sisteme
- `libax::malloc::secure` — opt-in pentru tagged allocations (heap canaries + freelist hardening).
- `libax::stdio::buffered` — line/full/no buffering.
- `libax::io::oneshot_uring` — wrapper async pe `axring` cu Future-based API.

### Interfețe publice
- `libax-c.h`: POSIX-2024 superset + extensii AXON (prefix `ax_`).
- `libax-rs` crate: Rust idiomatic (`fs::File`, `net::TcpStream`, `time::Instant`, `process::Command`).

### Algoritmi
- Allocator: thread-local cache + size classes (8B..256KB), large via `mmap`.
- DNS: parallel A+AAAA + Happy Eyeballs v2.
- printf: state machine reentrant.

### Politici securitate
- `printf("%n")` interzis default (compile-time + runtime check).
- `gets()` absent (ABI break).
- `system()` cu warning + sanitization helpers explicit.
- FORTIFY-equivalent default for builds with `-O1+`.

### Erori/recovery
- Allocator OOM: returnează NULL + handler hook customizable; nu `abort()` default (configurable per-build).

### Limite
- Max 16M open handles per process.
- printf format width max 1M chars.

### Edge cases
- `fork`: emulat prin `ax_proc_create` cu copy-of-AS în compat layer; advised against in native code.
- Locale changes mid-process: thread-local locale support.

### Teste
- POSIX 2024 conformance (Open Group certification path).
- ABI surface diff CI.
- Allocator stress (mimalloc-mstress port).

### Producție
- malloc/free 16-byte: < 25 ns hot path.
- DNS lookup cached < 100 µs.
- 0 ABI break în patch releases.

### NU se implementează
- BSD/SystemV ABI quirks deprecated (no `cuserid`, no `gets`).
- Setuid programs ABI (capability transition explicit prin manifest).

### Închidere 8.1
- POSIX 2024 cert obținut sau gate documentat.
- ABI snapshot freeze între MAJORs.

---

## 8.2 PAL — Platform Abstraction Layer (ELF & PE/COFF)

### Scop exact
Layer comun de loader/linker pentru executabile native, cu suport ELF (primary) și PE/COFF (secondary), fără confuzie ABI.

### Sub-sisteme
- `pal::elf` — ELF64 loader: programe statice, dinamice, relocations (RELA only, no REL), TLS (initial-exec, local-dynamic, GD), GNU-properties, BTI/CET notes, IFUNC.
- `pal::pe` — PE32+ loader: imports, exports, relocations, TLS callbacks, SEH (în compat layer), Authenticode signature verify.
- `pal::ld` — dynamic linker `axld` (RTLD).
- `pal::interp` — `.interp` parser, search path.
- `pal::loader_policy` — manifest enforcement at load.

### Sub-sub-sisteme
- `pal::elf::lazy_bind` — PLT lazy resolution + protected relocations.
- `pal::elf::nx_relro` — RELRO + W^X enforced.
- `pal::pe::aslr` — DYNAMICBASE + HIGHENTROPYVA forced.
- `pal::pe::cfg` — Control Flow Guard parse and enforce.
- `pal::ld::cache` — `axldcache` analog ldcache.

### Interfețe
- `axld` rulează ca interpreter pentru aplicații native.
- `dlopen/dlsym/dlclose` API + namespaces (analog ELF dynamic linking namespaces).

### Algoritmi
- Symbol resolution: hash table (gnu_hash) + bloom filter.
- Versioned symbols (Sun-style).
- Relocation: vectorized via SIMD pentru loaders mari.

### Politici securitate
- ELF/PE binare cer signature (Verified Mode); PE Authenticode validate prin certs din axkms store.
- Forbid: text relocations, executable stack, RWX segments.
- BTI/CET enforcement default; refuse load if missing pe HW capabil.

### Edge cases
- ELF cu unsupported program headers: refuz load.
- PE cu hot-patching prologue: ignored, treated as standard prologue.
- Mixed ELF+PE proces: not allowed within same proc; separate proc + IPC.

### Teste
- Corpus de binare reale (Linux ELF, Windows PE) loadable în compat mode.
- Negative: malformed binaries reject.

### Producție
- Load + start /bin/true equivalent < 5 ms.
- dlopen large lib < 50 ms.

### NU se implementează
- COFF non-PE.
- Mach-O.
- a.out (deprecated).

### Închidere 8.2
- ELF + PE loaders signed off.
- Compat suite verde.

---

## 8.3 Init system — axinit

### Scop exact
Service supervisor T4 care pornește, supervizează, oprește servicii sistem și user, cu lifecycle declarativ și fără magic.

### Responsabilități
- PID 1 (echivalent).
- Service unit declarations (TOML).
- Dependency graph DAG cu cycle detection.
- Activated services (socket, timer, path-watch, dbus-equiv).
- Logging stream + structured forward la `axlog`.
- Cgroups (axgroup) per service.
- Resource limits, namespaces, sandbox.
- Graceful shutdown coordination.

### Sub-sisteme
- `axinit::core` — main loop, signal/event dispatch.
- `axinit::unit` — unit parser & validator.
- `axinit::dag` — dependency planner.
- `axinit::supervisor` — restart policy per unit.
- `axinit::activation` — socket/timer/path/event activation.
- `axinit::axgroup` — cgroup creation + accounting.

### Unit format (axservice)
```toml
[unit]
name = "axsshd"
description = "AXON SSH server"
after = ["network-online.target"]
requires = ["axkms.service"]

[service]
exec_start = "/usr/bin/axsshd"
restart = "on-failure"
restart_sec = 5
type = "notify"
sandbox_profile = "network-server-strict"
capabilities = ["CapNetBindPriv:port=22"]
memory_max = "256M"
cpu_quota = "200%"
```

### Algoritmi
- Topological sort cu parallelism level per stratum.
- Restart backoff: exponential jitter + circuit-breaker.

### Politici
- All units MUST declare capabilities; no implicit root.
- Sandbox profile required pentru servicii network-facing.

### Erori/recovery
- Unit pornire eșuează: dependents în `Failed`; emit event.
- Init însuși crashes: kernel panic (cum normal, init este last-resort).

### Edge cases
- Cycle în deps: detect at load, refuse.
- Service which requires user login: defer la `user@uid` instances.

### Teste
- Boot from cold to multi-user target < 5s baseline.
- Random unit kill, supervisor recovers.

### Producție
- 0 zombie services după shutdown.
- Boot deterministic timing within ±10%.

### NU se implementează
- SysV init scripts (out of scope).
- Runlevels (folosim targets).

### Închidere 8.3
- Reference service set (login, ssh, network, dns, time, log) verde.

---

## 8.4 Session, login, multi-user, multi-seat

### Scop exact
Autentificare, autorizare la nivel sesiune utilizator; suport multi-utilizator concurent și multi-seat (mai multe stații input/display pe același host).

### Sub-sisteme
- `axlogind` — login manager (TTY + graphical).
- `axseatd` — seat assignment, device permissions per seat.
- `axuserdb` — user/group local database (extensible cu IdP plugins).
- `axpamlike` — pluggable auth modules (`pwd`, `webauthn`, `fido2`, `kerberos`, `pkcs11`, `oidc`).
- `axenvironment` — per-session env, locale, runtime dir `/run/user/UID`.

### Auth methods
- Password (Argon2id storage).
- WebAuthn / FIDO2 / Passkeys.
- Smartcard (PKCS#11).
- Biometric (via secure element).
- SSO (OIDC, Kerberos).
- Multi-factor combinable per policy.

### Politici
- All authentication via axkms-backed verifiers; nu există plain comparisons.
- Failed attempts rate-limited; lockout after N (policy).

### Edge cases
- Network IdP unreachable: cache last-known cu time-to-live; offline grace period configurable.
- Multi-seat: device hotplug remap.

### Teste
- Auth matrix per method.
- Concurrent sessions stress (1000 users).

### Producție
- Login latency P99 < 1s (local password).
- 0 password disclosure incidente.

### Închidere 8.4
- Reference auth pentru toate metodele active.

---

## 8.5 Display stack

### Scop exact
Display server modern, fără X11 ca primary; native compositor Wayland-class (`axwl`), cu suport pentru server headless (rendering server-side, streaming).

### Sub-sisteme
- `axwl::compositor` — server, scene graph, input routing, output management.
- `axwl::protocols` — wayland core + extensions (xdg-shell, presentation-time, viewporter, color management, hdr metadata, security-context).
- `axdrm` — kernel direct rendering manager: KMS-class (modeset), GBM (buffer manager), atomic commit.
- `axgbm` / `axgpuctx` — GPU buffer abstraction.
- `axinput-routing` — input → focused window/surface.
- `axheadless` — server fără display fizic; render to virtual output, expose via streaming protocol.
- `axxwayland` — X11 compat layer (separate process, opt-in).

### GPU drivers
- UMD drivers per GPU vendor (Mesa-class for AMD/Intel/NV-open, plus virtio-gpu cross-stack).
- Vulkan as primary API (Mesa upstream + native AXON shims).
- OpenGL via Vulkan translation (Zink) for legacy.

### Algoritmi
- Frame scheduling: VRR-aware, predictive based on render history.
- HDR pipeline: per-buffer color volume + tone mapping shader.

### Politici securitate
- Per-app input isolation (no global keylog).
- Screen capture requires explicit user consent + audit event.

### Edge cases
- GPU reset: compositor recreate context, repaint.
- Multi-GPU: prime offload.

### Teste
- Conformance: Wayland protocol tests.
- Vulkan CTS through GPU drivers.

### Producție
- Compositor adds < 1 frame latency at 120 Hz.
- HDR end-to-end pipeline validat pe HW HDR display.

### NU se implementează
- X11 ca primary (numai compat).
- Mir/SurfaceFlinger.

### Închidere 8.5
- Reference apps validated (terminal, browser, media player).

---

## 8.6 Audio stack

### Scop exact
Audio server low-latency, multi-client, cu Bluetooth + USB Audio + pro-audio support.

### Sub-sisteme
- `axaud::server` — central audio mixer/router (PipeWire-class architecture: graph-based + low-latency).
- `axaud::session` — per-user session manager.
- `axaud::sinks_sources` — devices abstraction.
- `axaud::filters` — DSP graph nodes.
- `axaud::bluetooth` — A2DP/LE Audio (LC3, Auracast).
- `axaud::pro` — JACK-compat protocol.

### Algoritmi
- Graph-based scheduling cu deadline per node.
- Resampling: configurable quality (SoX-class).

### Politici
- Per-app output capture requires consent.

### Edge cases
- Sample rate mismatch: auto-resample.
- Headset mode toggle: BT GATT control.

### Teste
- Latency target < 5 ms round-trip USB.
- Conformance LE Audio.

### Producție
- 1024-channel pro-audio session no xrun on dedicated HW.

### Închidere 8.6
- Reference flow validated (Spotify-class app, video conf, DAW).

---

## 8.7 Input stack

### Scop exact
Procesare input devices: keyboard, mouse, touchpad, touchscreen, tablet, gaming controllers, accessibility.

### Sub-sisteme
- `axinput::core` — device enumeration via axdrvmgr, event normalization.
- `axinput::evdev` — Linux evdev compat (for porting).
- `axinput::libinput-class` — gestures, palm rejection, acceleration.
- `axinput::a11y` — accessibility (sticky keys, switch control, magnifier coordination).
- `axinput::ime` — input method engines (CJK, complex scripts).

### Politici
- HID raw access cere `CapInputRaw`.

### Edge cases
- Device hotplug mid-gesture: cancel gesture.

### Teste
- HID conformance.
- Multi-touch gesture suite.

### Producție
- Input-to-display latency < 10 ms.

### Închidere 8.7
- Reference input devices validated cross-arch.

---

## 8.8 Internationalization, locale, time zones, IDN

### Scop exact
Suport complet i18n: locale ICU, tz database, IDN, BiDi, complex shaping, calendar systems.

### Sub-sisteme
- `i18n::icu` — ICU library bundled.
- `i18n::tz` — IANA tz database, auto-update channel.
- `i18n::idn` — UTS #46 / Punycode.
- `i18n::shaping` — HarfBuzz integration for text shaping.
- `i18n::collation` — Unicode collation algorithm + CLDR.

### Politici
- All system filenames stored UTF-8 NFC.
- IDN strict mode default (Unicode TR #36).

### Edge cases
- Year 2038 (32-bit time_t): nu există, time_t este 64-bit nativ.
- Leap second handling: smear default.

### Teste
- ICU test corpus.
- IDN homograph attack tests.

### Producție
- TZ updates within 7 days of IANA release.

### Închidere 8.8
- ICU + tz + IDN + shaping verde.

---

---

# Partea IX — Compatibility & ABI

## 9.1 Native ABI (AXON-ABI)

### Scop exact
ABI stabil documentat per arh, contract între kernel și userspace nativ AXON, suficient să garanteze că un binar built împotriva ABI-N rulează pe orice imagine kernel cu suport ABI-N.

### Componente ABI
- Calling conventions (per arh): SysV AMD64 (x86_64), AAPCS64 (ARM64), RISC-V LP64D.
- Syscall mechanism: `syscall` (x86_64), `svc` (ARM64), `ecall` (RISC-V64).
- Syscall numbering table (`axsys.tbl`) versionat.
- Argument passing: in-register pentru ≤ 6 args; struct-by-pointer pentru orice mai mare.
- Error convention: returnează `Result<i64>` encoded ca semnat — `< 0` = `-errno`, `≥ 0` = success.
- ELF headers conventions: `EI_OSABI = AXON (0x42)`, version 1.
- TLS layout: variant II (x86_64), variant I (ARM64, RISC-V).
- Stack alignment: 16B (x86_64, ARM64), 16B (RISC-V).

### Surface map
- Tabel canonical de syscalls cu (number, name, signature, since-ABI, deprecated-ABI?, owner).
- Tabel canonical structuri publice (kABI structures referenced).
- Tabel canonical errno values.

### Versionare
- ABI-1 = inițial. Adăugări → bump minor metadata, but ABI number stable.
- Schimbări semantic la syscall existent → SYSCALL NEW number, vechi marked deprecated.

### Politici
- Niciun syscall nu poate fi eliminat în viața unui ABI; doar marked deprecated.
- ABI bump cere ADR + suport overlap minim 2 MAJORs.

### Teste
- `axabi-check` rulează diff CI vs baseline.
- Binar smoke pentru fiecare arh: rulează pe N și N-1.

### Producție
- 0 surprize ABI între 2 patch releases.

### Închidere 9.1
- Documentul „AXON ABI Reference" complet, versionat.

---

## 9.2 Linux ABI compatibility layer

### Scop exact
A rula binare Linux x86_64/ARM64/RISC-V64 unmodified pe AXON, prin translation layer syscall + emulare procfs/sysfs minim.

### Arhitectură
- `axlinux` — service T4 + kernel shim restrâns pentru fast paths.
- Strategy: trap Linux syscalls (different syscall number space, intercepted by `axlinux::trap_dispatcher`), translate to native AXON calls.
- Emulate /proc, /sys subset needed by major distros.
- Provide /lib/ld-linux-*.so.* compatible loader (intercepts and rewrites to use axld with personality flag).
- Provide musl/glibc compatible runtime via `axlinux-libc-shim` (re-export libax).

### Sub-sisteme
- `axlinux::syscall_table` — Linux syscall numbers → translation handlers.
- `axlinux::personality` — set per-process flag at exec.
- `axlinux::procfs_emu` — virtual /proc with subset (/proc/self/maps, /proc/cpuinfo, /proc/meminfo, /proc/[pid]/status etc).
- `axlinux::sysfs_emu` — minimal /sys.
- `axlinux::ioctl_translate` — common ioctls (TTY, sockets, drm, evdev) mapped.
- `axlinux::cgroup_emu` — cgroup v2 emulation peste axgroup.
- `axlinux::namespace_emu` — Linux namespaces emulation.

### Algoritmi
- Syscall translation: lookup table → handler closure.
- /proc emulation: lazy generation, cached per inode-equivalent.
- ioctl: pattern match by encoded direction + size + nr.

### Politici securitate
- Linux binaries rulează în same capability model; cap-uri implicite tied to manifest of executor.
- Setuid Linux binaries lose setuid bit; require explicit role transition (vezi 3.3).
- /proc nu expune mai mult info decât policy permite.

### Edge cases
- `clone()` cu CLONE_VM combinations: map onto ax_thread/ax_proc cu best-effort.
- `prctl` features: enumerate supported subset; refuse unknown.
- `seccomp(SECCOMP_SET_MODE_FILTER)`: implement via axfilter.
- io_uring Linux: redirect to axring (sufficient compatibility for major workloads).

### Teste
- LTP (Linux Test Project) subset run.
- Major workloads: nginx, redis, postgres, kubernetes, kafka.
- Container distros (Alpine, Debian, Ubuntu, RHEL UBI) running.

### Producție
- Linux binaries hot-path syscall overhead < 5%.
- 95%+ of Top-1000 Linux server binaries run unmodified.

### NU se implementează
- Linux kernel modules (`.ko`).
- Linux NUMA flags subset rarely used.
- Linux-specific /dev nodes for legacy SysV IPC (offered minimally only).

### Închidere 9.2
- Compatibility matrix documented.
- LTP gate verde.

---

## 9.3 Windows PE/COFF compatibility layer

### Scop exact
A rula binare Windows nativ x86_64/ARM64 (PE32+) la nivel utilizator, fără Windows kernel. Nu este full Win32 reimplementation; este un subset suficient pentru a rula multe aplicații (analogue Wine, dar nativ în AXON, audited).

### Arhitectură
- `axwin` — service T4 + libraries.
- Strategy: load PE binar prin PAL (8.2), provide subset of Windows DLLs reimplemented natively (kernel32, user32 subset, ws2_32 subset, advapi32 subset, ntdll subset).
- Map syscalls Win32 → AXON calls.
- Provide registry emulation per-app under sandbox.
- File system path translation (`C:\Users\...` → AXON paths).

### Sub-sisteme
- `axwin::ntdll` — minimal subset.
- `axwin::kernel32` — process, thread, file, sync.
- `axwin::user32` — message loop, basic window stubs (forward to graphical layer when active).
- `axwin::ws2_32` — Winsock to socket translation.
- `axwin::advapi32` — registry, security descriptors.
- `axwin::registry_emu` — per-app SQLite-backed registry.
- `axwin::loader` — Authenticode verify.

### Politici securitate
- Sandboxed by default; `axwin` apps run in restricted profile.
- Authenticode signature optional; unsigned PE warned + opt-in.

### Scope realist
- Goal: console apps, server-side tools, and many GUI apps.
- Out: DirectX 12 advanced features, kernel drivers (`.sys`), Windows Hello hardware path, COM full surface.

### Edge cases
- Apps that probe registry deeply: emulate enough to pass; some break — listed in known-issues.
- DRM-protected apps (Denuvo etc): refuse run; out of scope.

### Teste
- Corpus: 200 popular Windows ports / native apps.
- Server tools: PowerShell-class compat.

### Producție
- Performance ~95% native Windows for CPU-bound; GUI varies.

### NU se implementează
- WSL-style Linux-on-Windows in reverse.
- Win32k.sys (kernel-mode UI).
- DCOM, MSDTC.

### Închidere 9.3
- Compat matrix documented; known-issues list maintained.

---

## 9.4 POSIX certification path

### Scop exact
A urmări certificarea POSIX-2024 (sau cel mai recent disponibil) pentru a oferi garanții formale clienților guvernamentali / enterprise.

### Componente acoperite
- Shell (`axsh`, POSIX-compliant + extensions disabled in `posixly_correct`).
- Utilities (Single UNIX Specification utilities).
- libax POSIX surface.
- Realtime (POSIX.1-2024 realtime extensions optional pentru workloads RT).

### Path
- Identify gap vs spec.
- Implement missing/edge cases.
- Run Open Group VSX-PCTS suite.
- Submit for cert.

### NU se implementează (chiar dacă POSIX permite)
- POSIX message queues priority list (used minimally; emulate at compat layer).
- STREAMS.
- aio_* (use axring as preferred).

### Teste
- VSX-PCTS gate.

### Producție
- Cert obtained for one or more profiles (Base + Realtime + Threads).

### Închidere 9.4
- Cert documentat sau gate de pre-cert ready.

---

## 9.5 Container runtime (OCI-compatible)

### Scop exact
A rula imagini OCI standard nativ, fără Linux kernel, prin combinație Linux compat + AXON sandbox.

### Sub-sisteme
- `axcr` — container runtime: `axcr run`, `axcr build`, `axcr exec`.
- `axcr::oci-spec` — implement OCI runtime spec.
- `axcr::oci-image` — pull from OCI registries.
- `axcr::isolation` — namespaces (axlinux::namespace) + axsandbox + axgroup.
- `axcr::network` — netns + bridges + CNI compat.

### Algoritmi
- Image: layer extraction + overlay-fs equivalent (axovl).
- Network: standard CNI plugins ported (bridge, host, macvlan).

### Politici securitate
- Default sandbox profile strict (read-only rootfs option, drop all caps not declared).
- User namespaces obligatoriu.

### Edge cases
- Containere care încearcă să mount /proc cu privileges — necesar normal: tratat in linux-namespace-emu.
- Privileged containers: support cu user prompt și audit (un-recommend default).

### Teste
- OCI conformance suite.
- Run major container images: nginx, redis, postgres, etc.

### Producție
- Cold start container < 200 ms.
- 0 namespace escape în 1 an testing.

### NU se implementează
- Docker-specific extensions outside OCI.
- LXC config format.

### Închidere 9.5
- OCI conformance verde.

---

## 9.6 WASI / WebAssembly runtime

### Scop exact
A rula module WebAssembly cu interfețe WASI (preview2 + Component Model) ca prim-class workload; suport pentru AOT compile + JIT + interpreter.

### Sub-sisteme
- `axwasm` — runtime: parser, validator, compiler.
- `axwasm::aot` — ahead-of-time native via Cranelift fork sau LLVM backend (configurable).
- `axwasm::jit` — tier 1 JIT (Liftoff-class).
- `axwasm::interp` — interpreter fallback for safe.
- `axwasm::wasi` — WASI host implementations: filesystem, sockets, clocks, random.
- `axwasm::component_model` — typed component composition.

### Algoritmi
- Validation per Wasm spec, including memory64 + threads + GC + tail-calls.
- Sandboxing: each instance own memory + caps subset.

### Politici securitate
- WASI access only through capability-bound preopens.
- Component imports validated.

### Edge cases
- Module abuse memory.grow: enforced per limits.
- SIMD / GC / threads features: opt-in per host policy.

### Teste
- Wasm spec test suite.
- WASI conformance.
- WPT (Web Platform Tests) subset for browser-relevant.

### Producție
- AOT compilation overhead < 100 ms for typical 1MB module.
- Runtime perf within 10% of native.

### NU se implementează
- Wasm 32-bit-only mode (already 32 by default; we support memory64).
- Browser-specific JS bindings.

### Închidere 9.6
- Spec + WASI suites verde.

---

---

# Partea X — Toolchain

## 10.1 Compiler stack

### Scop exact
A oferi un toolchain auto-suficient bazat pe LLVM, cu suport prim-class pentru Rust (kernel + userspace), C, C++, plus suport secundar Go, Zig (tooling), assembly per arh, capabil să producă binare AXON native pentru toate cele 3 ținte.

### Componente
- **LLVM** (forked, pinned commit) — backend principal pentru toate limbajele.
- **Rust** (rustc + cargo, pinned tag) — bootstrapped local.
- **Clang** (C/C++) — ABI compatibility cu GCC pentru porting.
- **lld** (linker, see 10.2).
- **lldb** (debugger, see 10.3 + 13.6).
- **libc++** + libc++abi pentru C++.
- **libunwind**.
- **libcxxrt** opțional pentru compat.
- **gccrs** explicit out (we standardize on rustc).
- **Go**: gofrontend cu LLVM backend (gollvm-class) pentru a compila Go nativ AXON.
- **Assembly**: `as` (LLVM) per arh; intrinsics expuse prin headere `axintrinsics.h` and Rust `axon::arch`.

### Targeturi suportate
- `x86_64-axon-elf`
- `aarch64-axon-elf`
- `riscv64-axon-elf`
- Plus variante `*-axon-pe` pentru cross-build de PE binare (compat layer 9.3 development).

### Sub-sisteme
- `tc::core` — repo monorepo cu submodule LLVM, Rust, drivers de build.
- `tc::stdlib` — port libc++ peste libax.
- `tc::sysroot` — sysroot per-target cu headere + libs.
- `tc::cross` — toate combinațiile cross-host × target.
- `tc::pgo_lto` — PGO + ThinLTO + AutoFDO support.
- `tc::sanitizers` — toate (10.4).
- `tc::reproducible` — build flags care elimină timestamps, paths absolute.

### Reguli
- Doar ABI documentate (9.1) sunt produse default.
- `-fno-strict-aliasing` default (defensiv).
- `-fstack-protector-strong` default; `-fstack-protector-all` pentru cod kernel.
- CFI hw + sw implicite în release.

### Versiuni & politici
- LLVM rebased anual (sau la nevoie pentru target-uri noi).
- Rust upgrade pe canale `nightly-pinned → stable-internal`; cargo lock-ed.

### Edge cases
- Cross-arch build cu multiple sysroot: `--target` switch.
- Target features per CPU (ex. AVX-512, SVE, RVV): tabelă `axcpu.toml`, pass `-mcpu` cu validare.

### Teste
- LLVM lit tests.
- Rust testsuite for AXON target (a subset of x.py test).
- Compile + run real-world projects (LLVM, Linux subset, Rust crates top-100).

### Producție
- Bootstrap toolchain de la 0 pe AXON < 4 ore pe 32-core x86_64.
- 0 differences în binar reproducible build pe 3 mașini.

### NU se implementează
- GCC ca compiler primar (incompatibilitate de arh modulară).
- ICC, MSVC.

### Închidere 10.1
- Toolchain self-hosting (poate compila propria sursă pe AXON).

---

## 10.2 Linker

### Scop exact
Linker LLVM `lld` ca singur linker, cu suport ELF (primary) + PE/COFF (secondary, pentru compat 9.3) + LTO + ThinLTO.

### Capabilități
- Static + dynamic linking ELF.
- Standard sections + GNU-style hash + bloom filter.
- Linker scripts (subset documentat).
- LTO link-time, ThinLTO paralelizat.
- ICF (Identical Code Folding).
- BTI/CET notes propagate.
- `--build-id` deterministic (sha256 of inputs ordered).
- Map file output.

### Politici
- Refuz să link binar fără note de safety (BTI/CET) on hw care le cere.
- Refuse text relocations.
- Default `-z now -z relro -z noexecstack`.

### Edge cases
- Mixing PIC + non-PIC: error.
- Symbol versioning: enforced.

### Teste
- LLD upstream + AXON-specific tests.
- Link binarele care folosesc toate features (LTO + sanitizers + CFI).

### Producție
- Link kernel image ~30 MB ELF în < 10s on 16-core.

### Închidere 10.2
- Linker complet documentat + suite verde.

---

## 10.3 Debug formats

### Scop exact
Suport DWARF5 (primar), CTF opțional, CodeView pentru import compat (Windows binar PE), GIMLI/`gdb` JSON over RPC pentru remote debugging.

### Componente
- DWARF5 emit din toate frontend-urile.
- DWARF5 split (skeleton + .dwo) suport.
- gdb-class debugger `axgdb` (port).
- lldb compat backend.
- CodeView reader (PE binaries debug info).
- CTF emit opțional pentru low-overhead tracing types.

### Politici
- Stripped binaries + separate `.debug` files semnate.
- Public release strips by default; debug symbol server provides via signed bundle.

### Teste
- DWARF lit suites.
- Round-trip: emit DWARF, read with `axgdb`, verify lines/types.

### Producție
- Symbol resolution time < 100 ms for 1GB binary.

### Închidere 10.3
- DWARF5 conformance + `axgdb` reference.

---

## 10.4 Sanitizers

### Scop exact
Suite completă de runtime checks pentru a prinde bugs de memorie/concurrency/UB.

### Sanitizers
- ASan — AddressSanitizer.
- TSan — ThreadSanitizer.
- MSan — MemorySanitizer (uninit reads).
- UBSan — Undefined Behavior.
- LSan — Leak detector.
- KASAN — kernel ASAN (build kernel cu sanitizers — un mod separat).
- KCSAN — Kernel Concurrency SAN.
- KMSAN — kernel MSan.
- HWASan — hardware-assist ARM64/RISC-V (Memory Tagging Extension MTE / Pointer Masking).

### Politici
- CI gates: `clean (no sanitizer findings)` pentru commits to main.
- Release builds: HWASan production-mode opt-in (pe HW MTE-capable).
- Per-test budget: max 4× slowdown vs non-sanitized.

### Producție
- 100% kernel core path coverage cu KASAN+KCSAN.
- All userspace core libraries cu ASan+UBSan în CI.

### Închidere 10.4
- Toate sanitizers active and gated.

---

## 10.5 SDK & headers

### Scop exact
Pachet developer-facing pentru a construi software AXON: headere C, crate-uri Rust, exemple, doc, build templates.

### Componente
- `axon-sdk-rust` — cargo workspace cu crate-uri standard.
- `axon-sdk-c` — headers + libax.
- Exemple: 50+ apps demonstrating syscalls, IPC, drivers, network, GUI.
- API reference doc (rustdoc + Doxygen-class).
- Build templates: cargo, CMake, meson.
- IDE support: rust-analyzer config, clangd config.

### Reguli
- Headere C autogenerate din surse Rust (cbindgen) — sursa unică de adevăr este Rust.
- Stable surface freeze per MAJOR.

### Producție
- New developer poate construi „hello world" în < 10 minute.
- 90%+ of public surface documented with examples.

### Închidere 10.5
- SDK shipped cu prima MAJOR release.

---

## 10.6 Cross-build matrix

### Scop exact
A susține build cross-host × cross-target pentru CI și pentru developeri pe Windows/macOS/Linux care produc binare AXON.

### Matrix
- Hosts: AXON, Linux x86_64/ARM64, macOS aarch64/x86_64, Windows x86_64.
- Targets: x86_64-axon-elf, aarch64-axon-elf, riscv64-axon-elf, plus pe-variants.

### Mecanism
- Sysroot prebuilt per target.
- Toolchain shipped ca tarball pinned (LLVM + lld + Rust + libax sysroot).
- `axsdk` CLI: `axsdk install --target=...`.

### Producție
- Build minimal app under 30s on any host.

### Închidere 10.6
- Matrix CI fully green continuous.

---

---

# Partea XI — Build / Packaging / Update / Recovery

## 11.1 Reproducible build system

### Scop exact
Sistem de build deterministic, hermetic, distribuit, capabil să producă image-uri sistem și pachete bit-identice pe build-machines diferite, cu provenance verifiable.

### Sub-sisteme
- `axbuild` — orchestrator (Bazel-class, cu Starlark-like config).
- `axbuild::sandbox` — fiecare action în namespace izolat (no network, deterministic env).
- `axbuild::cache` — content-addressed remote cache.
- `axbuild::provenance` — SLSA Level 3+ provenance per artefact.
- `axbuild::sbom` — generate SBOM (SPDX 2.3 + CycloneDX 1.5).
- `axbuild::vendor` — toate dependențele vendored cu hash pinned.

### Reguli build
- No network access during build (deps fetched separately, hash-verified).
- Deterministic timestamps (SOURCE_DATE_EPOCH = commit time).
- Path normalization (no absolute paths in artifacts).
- Locale C.UTF-8 fixed.
- Toolchain pinned (sha256 of compiler tarball verified before use).

### Algoritmi
- Action graph DAG → topological + parallel exec.
- Cache key: hash(action_inputs + action_command + toolchain).

### Politici securitate
- Two-person rule pentru `release` build promotion (sigstore-style co-sign).
- Build infra în confidential VM cu attestation.
- Transparency log (rekor-class) pentru toate release artifacts.

### Edge cases
- Test which depends on time/locale: forbidden.
- External dep update: requires manifest review.

### Teste
- 3 mașini diferite produc bit-identical artifacts.
- SBOM regenerated per release matches original (proves no drift).

### Producție
- Full system build + image < 30 min on 64-core.
- 100% reproducibility on tracked artifacts.

### Închidere 11.1
- SLSA L3+ achieved.
- Public reproducible-builds verifier.

---

## 11.2 Package format (axpkg) și signing

### Scop exact
Format pachet declarativ, semnat, cu metadata complete pentru install, dependency, scripts, security, atomicity.

### Format
- Container: zstd-compressed tarball cu structură:
  ```
  axpkg/
    manifest.toml
    files/
    scripts/preinstall.sh
    scripts/postinstall.sh
    scripts/preremove.sh
    scripts/postremove.sh
    signatures/
    sbom.spdx.json
  ```
- `manifest.toml`: name, version (semver), arch, deps (`requires = [...]`, `conflicts = [...]`, `provides = [...]`), capabilities required, sandbox profile, post-install hooks, signature.

### Sub-sisteme
- `axpkg::format` — parser + validator.
- `axpkg::sign` — hibrid Ed25519 + ML-DSA-65, attached signatures.
- `axpkg::sbom` — embedded SBOM.
- `axpkg::install` — atomic install via overlay + rename.
- `axpkg::deps` — SAT-class solver.
- `axpkg::audit` — verify integrity + signatures pre-install.

### Politici securitate
- Refuz install pachet fără semnătură + chain to trusted root in axkms.
- Scripts run sandboxed cu cap subset declared.
- No `setuid` files in axpkg ever.

### Edge cases
- Conflict resolution: refuse install; admin must explicitly resolve.
- Downgrade attack: install timestamp checked vs prior install.

### Teste
- Round-trip: pack/unpack/verify.
- Solver cu 1M packages.

### Producție
- Install single pkg < 1s for typical app.
- Solve dep graph 10k pkgs < 500ms.

### NU se implementează
- RPM/DEB ca formate native (compat layer support read-only listing only).

### Închidere 11.2
- Format documented as standard; toolchain stable.

---

## 11.3 Repository & mirror protocol

### Scop exact
Distribuție pachete prin repo-uri cu mirroring, signing, deltas.

### Sub-sisteme
- `axrepo::index` — semnat, SHA-256 + ML-DSA.
- `axrepo::transport` — HTTPS (TLS 1.3 + PQC), torrent-class P2P opțional, IPFS-class CID adressing alt.
- `axrepo::mirror` — multi-tier (origin → regional → edge).
- `axrepo::delta` — bsdiff/zstd-delta între versiuni.
- `axrepo::merkle_proof` — verify partial download integrity.

### Politici
- Origin keys never online; release signing offline ceremony with HSM.
- Mirror list signed; clients fall back automat.

### Edge cases
- Mirror compromised: signatures saves; index detect tampered.
- Stale index attack: max-age enforced.

### Teste
- Disconnected mirror sync.
- Delta correctness.

### Producție
- 100k clients/server scaling proven.
- Delta size 5–10% of full.

### Închidere 11.3
- Repo protocol public-spec + reference impl.

---

## 11.4 A/B image updates + delta + rollback

### Scop exact
Sistem de update sigur, atomic, rollback-able pentru imagini OS (combinând axpkg granular + image-level transactions).

### Mecanism
- Două sloturi A și B pentru imagini sistem (kernel + initramfs + rootfs partition sau subvolume AXFS).
- Update se aplică în slotul inactiv.
- Bootloader (AXON-Boot) selectează slot cu success-flag.
- Pe boot, kernel rulează self-check (axhealth) și marchează slot success după 5 min uptime + critical services healthy.
- Eșec health check → bootloader rollback automat la slotul precedent.

### Sub-sisteme
- `axupd` — service update (poll, download, verify, apply).
- `axupd::strategy` — channels (stable, beta, canary, security-only).
- `axupd::staging` — gradual rollout (0.1% → 1% → 10% → 100%).
- `axupd::rollback` — automatic + manual.
- `axupd::delta` — between current rev and target.
- `axupd::ab_partitions` — slot management.

### Politici securitate
- Update bundle signed by release key (offline ceremony).
- Rollback requires same signing chain.
- Anti-rollback monotonic counter în TPM (prevenire downgrade attack la versiune vulnerabilă).

### Edge cases
- Power loss mid-apply: slot inactive marked invalid; retry next boot.
- Rollback requested manual cu state from new not migratable: warn user, offer factory-reset path.

### Teste
- 10k update cycles in CI VM.
- Power-loss injection during apply.
- Anti-rollback enforcement.

### Producție
- Background update download nu degradează experience.
- Apply window (reboot included) < 90s.
- 0 bricks în 100k updates production.

### Închidere 11.4
- A/B + rollback validated in chaos scenarios.

---

## 11.5 Recovery partition & rescue shell

### Scop exact
Imagine minimă bootabilă independent, accesibilă din bootloader, cu utilități pentru repair, factory-reset, network recovery.

### Componente
- Recovery image cu axinit minimal + console + axsh + axkms client + network drivers + AXFS tools + curl-class.
- `axrescue` — meniu interactiv.
- Disk repair tools (axfs scrub, fsck for compat).
- Network re-image (download fresh image from origin).
- Key recovery (offline PIN flow with TPM).

### Politici securitate
- Recovery image semnat, măsurat în PCR.
- Network recovery cere TLS pin la origin server.
- Factory reset cere PIN/admin password.

### Edge cases
- Disk hardware failure: recovery boots de pe USB/network independent.
- Recovery image corrupt: fallback la firmware-loaded image (UEFI built-in).

### Teste
- Recovery flow per scenario.

### Producție
- Recovery boot < 15s.
- Network re-image succes rate > 99%.

### Închidere 11.5
- Suite recovery scenarii verde.

---

## 11.6 Factory reset & secure wipe

### Scop exact
Mecanisme pentru a șterge complet datele user, păstrând (sau resetând) integral OS-ul, cu garanții cryptographic.

### Mecanisme
- **Factory reset (soft)**: șterge `/home`, `/var`, app data; reinstalează default config.
- **Cryptographic erase**: cheia de encryption rootfs distrusă; date irrecuperabile.
- **Secure wipe (deep)**: NVMe sanitize + crypto erase.

### Politici
- Reset require admin auth (or pre-boot password / recovery key).
- Audit event last; transparency.

### Edge cases
- Drive nu suportă sanitize: fallback overwrite (slow); warn user.

### Teste
- Crypto-erase correctness verified post-reset.

### Producție
- Reset < 30s for crypto-erase.

### Închidere 11.6
- Documented + audited.

---

---

# Partea XII — Virtualizare

## 12.1 Type-1 hypervisor mode (axhv)

### Scop exact
A oferi o modalitate de a rula AXON ca hypervisor bare-metal (Type 1) pentru workloads cloud / lab, multi-tenant, cu izolare strictă și suport pentru confidential VMs.

### Arhitectură
- AXON kernel rulează cu extensiile virtualizare hardware activate (Intel VMX, AMD SVM, ARM EL2, RISC-V H-extension).
- `axhv` este un set de servicii care orchestrează: VM lifecycle, vCPU scheduling, memorie, dispozitive paravirt.
- Un singur OS — nu este nevoie de un Linux Dom0 sau echivalent.

### Sub-sisteme
- `axhv::core` — VM/vCPU primitives, transition în root mode.
- `axhv::nested_pt` — second-level page tables (EPT/NPT/Stage-2/G-stage).
- `axhv::vcpu_sched` — extensie scheduler (3.4) cu vCPU class.
- `axhv::mmio_emu` — emulator MMIO instructions (instruction decoder per arh).
- `axhv::iommu_passthrough` — VFIO-class device passthrough.
- `axhv::sriov` — SR-IOV management (PF/VF coordination).
- `axhv::live_migration` — vezi 12.5.
- `axhv::cc_host` — host pentru confidential VMs (TDX-host, SEV-SNP-host, ARM CCA host, RISC-V CoVE TSM).

### Sub-sub-sisteme
- `axhv::core::exit_dispatch` — VM exit reasons → handlers.
- `axhv::nested_pt::shadow` — shadow page tables fallback (rarely needed; modern HW EPT/NPT/Stage-2).
- `axhv::vcpu_sched::placement` — NUMA-aware, vCPU-cost model.
- `axhv::mmio_emu::decoder` — minimal instruction decoder per arh, sandboxed.

### Interfețe publice
```
axvm_create(config) -> VmHandle
axvm_vcpu_create(vm, vcpu_id, config) -> VcpuHandle
axvm_memory_map(vm, gpa, size, source: shmem|file|anon, prot) -> ()
axvm_device_attach(vm, device_descriptor) -> ()
axvm_run(vcpu) -> ExitReason
axvm_send_event(vm, event) -> ()
```

### Algoritmi
- Exit dispatch: hash-table per arh-defined exit reason → handler.
- Shadow PT (rare): per-vCPU shadow.
- vCPU scheduling: lottery-aware vs. host CPU; preserve gang scheduling for SMP guests when possible.

### Politici securitate
- Default refuz device passthrough fără IOMMU group exclusiv.
- Confidential mode (host pentru TDX/SEV-SNP/CCA/CoVE): policy enforced at create — if requested, all flows take confidential path.
- Tenants izolate prin separate axgroup, separate netns, separate fs subvolumes.

### Edge cases
- Guest accesează MSR / CSR neimplementat: GP/IL fault injectat în guest.
- Host load saturat: dynamic vCPU migration cu cost analysis.
- Nested virtualization (L2): suport opțional, limit depth 2.

### Teste
- KVM-style unit tests porting.
- Run unmodified Linux/Windows guests.
- Full TCG (TCG = test compliance group) per arh extension.
- Stress: 1000 vCPUs across guests on 256-core host.

### Producție
- Bare-metal overhead < 5% vs no-virt.
- Boot guest VM (linux-cloud-init) < 1s.

### NU se implementează
- Para-virt fără hardware ext (KVM-PV mode forced for very old CPUs).
- 32-bit guests.

### Închidere 12.1
- Toate 3 arch hypervisor extensions implementate, validated.

---

## 12.2 Type-2 user-mode VMM

### Scop exact
A oferi un VMM userspace care rulează peste kernel AXON normal (non-hypervisor mode), pentru workloads desktop, dev, CI.

### Mecanism
- `axvmm` userspace process, capability `CapHwVirt`.
- Folosește facilități kernel `axkvm`-class (analog KVM API).
- Ușor de orchestrat pentru containere VM-style (microVM-class).

### Sub-sisteme
- `axvmm::cli` — `axvm run`, `axvm create`, etc.
- `axvmm::devices` — virtio-net, virtio-blk, virtio-fs, virtio-vsock, virtio-input, virtio-gpu.
- `axvmm::ui` — text/serial console, optional graphical via virtio-gpu + axwl.
- `axvmm::microvm` — minimal device set, fast boot < 100 ms.

### Politici securitate
- VMM rulează sandboxed (axsandbox) cu drop-cap post-init.
- Devices fiecare in own coroutine cu fail-isolation.

### Producție
- microVM cold-boot kernel + minimal Linux < 150 ms.
- Throughput virtio-net ≥ 90% native.

### Închidere 12.2
- Reference VMM verde pe matrix de guests.

---

## 12.3 Paravirt drivers (virtio-class)

### Scop exact
Set complet de drivere virtio (host și guest sides), conform spec virtio 1.3+, plus extensii.

### Drivere
- virtio-net (cu RSS, multiqueue, kTLS, vhost-user).
- virtio-blk (multi-queue, discard, write-zeroes).
- virtio-scsi.
- virtio-fs (FUSE-class shared FS host↔guest).
- virtio-gpu (Virgl + native context).
- virtio-input.
- virtio-vsock (host↔guest IPC).
- virtio-rng.
- virtio-balloon.
- virtio-mem (memory hot-plug).
- virtio-iommu (vIOMMU).
- virtio-snd (audio).
- virtio-crypto.
- virtio-i2c, virtio-spi (embedded).

### Politici
- Spec compliance: full transport options (PCI, MMIO, channel-io).
- Modern-only (transitional support refuzat).

### Teste
- virtio compliance suite.

### Producție
- All drivers rated production cu stress tests.

### Închidere 12.3
- Catalog complet, suite verde.

---

## 12.4 Confidential VM host & guest

### Scop exact
Combină hypervisor capabilities cu confidential extensions astfel încât VM-urile să fie izolate criptografic chiar și de host malițios.

### Roluri
- **Host**: AXON rulează ca host pentru TDX-VMs, SEV-SNP-VMs, CCA-Realms, CoVE-TVMs.
- **Guest**: AXON rulează ca guest în orice CVM (vezi 7.6).

### Sub-sisteme
- `axhv::cc::tdx` — TDX module interface (TDX-Host).
- `axhv::cc::snp` — SNP firmware interface.
- `axhv::cc::cca` — RMM interaction.
- `axhv::cc::cove` — TSM interaction.
- `axhv::cc::attest_relay` — relay attestation requests guest↔verifier.

### Algoritmi
- Memory: page state transitions (private↔shared) atomic via TDX/SNP/CCA primitives.
- I/O: shared bounce buffers obligatoriu pentru DMA.

### Politici securitate
- Host nu citește memorie privată guest (HW-enforced).
- Attestation chain to public verifier optional (offline ok).

### Edge cases
- Live migration (TDX-Mig, SEV-MIG): re-attest, invalidate vechi tokens.
- Memory hot-add: re-validate page state.

### Teste
- E2E pe HW real per arh.
- Negative: host tampering attempts.

### Producție
- Boot CVM < 4s.
- DMA bounce overhead < 15% throughput.

### Închidere 12.4
- 4 modes validated.

---

## 12.5 Live migration

### Scop exact
Mutare VM între hosts AXON fără downtime perceptibil de aplicații (sau cu pause minim).

### Strategii
- **Pre-copy**: copy memory iteratively, freeze, copy delta, switch.
- **Post-copy**: pause, switch, page on demand.
- **Hybrid**: pre-copy then post-copy.

### Sub-sisteme
- `axmigrate::source` — emit state.
- `axmigrate::target` — accept state.
- `axmigrate::transport` — TLS + PQC; RDMA support pentru speed.
- `axmigrate::cc_aware` — pentru CVMs, use platform migration protocols.

### Algoritmi
- Page tracking via dirty bits + write-protection during pre-copy.
- Convergence detection: rate of dirtying vs. transfer rate.

### Politici securitate
- Migration only between attested hosts in same trust domain.
- Memory encrypted in transit (PQC hibrid).

### Edge cases
- Network partition mid-migration: rollback to source.
- Convergence failure: degrade to post-copy or abort.

### Teste
- 10k migrations under load.
- Adversarial network conditions.

### Producție
- Downtime P99 < 100 ms for typical workload.
- Migration of 64GB VM < 60s on 10GbE.

### Închidere 12.5
- Production-grade migration validated.

---

---

# Partea XIII — Observability

## 13.1 Logging

### Scop exact
Sistem de logging structurat, persistent, semnat, scalabil de la single-host la fleet, cu zero-config defaults sane.

### Sub-sisteme
- `axlog::core` — service T4, recipient `axlogfd`-class entries.
- `axlog::schema` — entry schema tipată (Cap'n Proto-class wire format).
- `axlog::store` — append-only segments, hash-chained, signed periodic.
- `axlog::index` — by time, severity, service, fields.
- `axlog::query` — `axlogq` CLI + RPC.
- `axlog::forward` — push la sinks externe (OpenTelemetry, syslog RFC5424 compat).
- `axlog::compaction` — old segments compressed, archived.

### Schema entry
```rust
struct LogEntry {
    timestamp: TaiNs,
    monotonic_ns: u64,
    severity: Severity,             // trace..fatal
    service: ServiceId,
    process: ProcessId,
    thread: ThreadId,
    span_id: Option<SpanId>,
    trace_id: Option<TraceId>,
    code_location: SourceRef,        // file:line + symbol
    message: BoundedStr<2048>,
    fields: SmallMap<Key, Value>,    // structured
}
```

### Algoritmi
- Segment rotate by size (256 MB) or time (1h).
- Hash-chain: each segment header includes hash of previous.
- Index: B-tree per field, lazy maintenance.

### Politici securitate
- Structured fields can be marked `sensitive` and redacted by default in queries.
- Query access cere capability `CapLogRead[scope]`.
- Logs signed; tamper-evident.

### Edge cases
- Disk full: pressure policy — drop oldest archived (warn) sau drop low-severity.
- High burst: ring buffer per producer, lossy fallback marked.

### Teste
- 1M events/sec ingest stress.
- Query corectitudine.
- Tamper detection.

### Producție
- Ingest 1M events/sec single host steady-state.
- Query 1B events for last 24h < 5s with field filter.

### NU se implementează
- Plain-text syslog as primary on-disk format (only as forwarder).

### Închidere 13.1
- Production deployments, fleet aggregation validated.

---

## 13.2 Tracing

### Scop exact
Distributed tracing + kernel/userspace tracepoints + USDT-class probe-uri + dynamic eBPF-class.

### Sub-sisteme
- `axtrace::span` — OpenTelemetry-compatible spans (W3C TraceContext propagation).
- `axtrace::ktp` — kernel tracepoints (static).
- `axtrace::usdt` — userspace static (compiled-in markers).
- `axtrace::axbpf::tracing` — dynamic via axbpf programs (kprobe-class, uprobe-class).
- `axtrace::ringbuf` — per-CPU lock-free ringbufs.
- `axtrace::collector` — userspace agent ce pull din ringbufs și forward.

### Algoritmi
- Sampling: head-based + tail-based (decision after span complete).
- Adaptive rate: TPS budget per service.

### Politici securitate
- Dynamic tracing cere `CapTrace`; bpf tracing programs sandboxed.
- PII scrubbing layer at collector boundary.

### Edge cases
- High-rate event drops: surface count.
- Trace context propagation cross-language.

### Teste
- Span correctness across services.
- BPF safety.

### Producție
- 5% overhead at full sampling on hot paths.
- Trace context survives axport, axring, network calls.

### Închidere 13.2
- OTel-compat verified; reference dashboards ready.

---

## 13.3 Profiling

### Scop exact
Profiling pe sample (perf-class) și instrumentat (flamegraph, off-CPU, lock contention).

### Sub-sisteme
- `axperf::core` — PMU access via HAL (3.1).
- `axperf::sampling` — periodic sampler stack walk.
- `axperf::events` — counter events (cycles, instructions, cache-misses, branch-misses).
- `axperf::offcpu` — sampling cu attribuire la wakeup chain.
- `axperf::lock` — futex/PI-mutex contention profiling.
- `axperf::mem` — heap profiler (axmalloc hooks).
- `axperf::flame` — flamegraph generation.

### Algoritmi
- Stack unwind: DWARF CFI + frame pointer fallback.
- Sample aggregation: count + sketch (HDR).

### Politici
- `CapPerf` cere pentru system-wide; per-process self-profile permis.

### Edge cases
- Stack walk fail (corrupted): continue with what we have.

### Teste
- Profiling correctness on synthetic workloads.

### Producție
- Sampling at 1 kHz cu < 2% overhead.

### Închidere 13.3
- Reference flamegraphs generated, parsed, validated.

---

## 13.4 Metrics

### Scop exact
Metrics OpenTelemetry-native, push + pull, low-overhead, high-cardinality safe.

### Sub-sisteme
- `axmetrics::core` — registru metrici per process.
- `axmetrics::types` — counter, gauge, histogram, summary, exemplar.
- `axmetrics::otel` — OTLP exporter.
- `axmetrics::prom` — Prometheus exposition format compat.
- `axmetrics::cardinality_guard` — runtime detector pentru explozii cardinalitate, drop with warn.

### Algoritmi
- Histogram: HDR + exponential buckets default; configurable.
- Cardinality: HyperLogLog estimate per metric; alert > threshold.

### Politici
- Default sampling rate adaptive based on volume.
- Sensitive labels redact.

### Edge cases
- Per-request labels exploding: cardinality_guard caps + emits warning.

### Teste
- OTel conformance.

### Producție
- Per-process overhead < 50 µs/sec for typical metric set.

### Închidere 13.4
- OTel + Prom export verified.

---

## 13.5 Crash dump & coredump pipeline

### Scop exact
Capturare automată de informații post-mortem la kernel panic, driver crash, userspace crash.

### Sub-sisteme
- `axkdump` — kernel crash dump: kexec-class chain to mini-kernel that writes dump.
- `axcoredump` — userspace coredump generator.
- `axcrashpad` — crash reports collected, signed, anonymized, sent to vendor (opt-in).
- `axdumpd` — service that processes incoming dumps server-side.

### Algoritmi
- Kdump: reserved memory zone, secondary kernel boot loads, dumps then reboot.
- Userspace coredump: via signal handler in kernel, write ELF core file.

### Politici
- Dumps may contain sensitive memory; encrypted at write with axkms key.
- Submission opt-in cu PII scrub.

### Edge cases
- Kernel oops on disk write path: fallback to network dump.
- Out-of-memory crash: minimal dump + rely on logs.

### Teste
- Inject panic per arh; verify dump completeness.

### Producție
- Dump capture < 10s for 64GB host.

### Închidere 13.5
- Pipeline verified across arches.

---

## 13.6 Live debugging

### Scop exact
Suport debug live: kernel via kgdb-class, userspace via gdbserver-class, remote via TCP/USB.

### Sub-sisteme
- `axkgdb` — kernel debugger over UART/console/USB.
- `axgdbsrv` — userspace gdb server.
- `axdbg-rsp` — Remote Serial Protocol implementation.
- `axdebug-policy` — when allowed (Verified Boot enforcing forbids by default; needs `CapDebugBypass`).

### Politici securitate
- Production builds debug disabled by default; enable cere fizic acces + signed debug token.
- Confidential mode: HW often blocks; respect.

### Edge cases
- Hot debug attach to running production: rate-limited via policy.

### Teste
- Step through kernel and user code; breakpoints; watchpoints.

### Producție
- Stable cross-arch debug experience.

### Închidere 13.6
- Reference debug session per arh validated.

---

---

# Partea XIV — Testing & Quality Gates

## 14.1 Tipuri de teste

### Scop exact
A defini taxonomia testelor obligatorii, frecvența și gating-ul, astfel încât „production-grade" să nu fie aspirațional ci verificabil.

### Niveluri
- **Unit**: per-funcție/per-modul. Rulat la fiecare commit. Coverage > 85% line, > 75% branch pe core.
- **Integration**: cross-modul în același proces sau cross-process minimal. Per-PR.
- **System**: full image boot in QEMU + scenarii (boot, login, network, fs, container). Per-PR.
- **End-to-end (E2E)**: scenarios cu apps reale (browser, server stack), HW emulat sau real. Nightly.
- **Fuzz**: continuous (`cargo-fuzz`-class + custom harnesses) per parser, syscall, IPC. 24h gate per release; corpus persistent.
- **Property-based**: `proptest`/`hypothesis`-class pe invariants (filesystem, scheduler fairness, MM rmap consistency).
- **Stress**: long-running (24–168h) cu chaos (kill drivers, network drop, disk full).
- **Soak**: 30-day continuous run for memory leaks, fragmentation, drift.
- **Regression**: corpus de bug-uri istorice, replay obligatoriu.
- **Negative**: malformed input, security adversarial.
- **Compatibility**: matrix arches × HW × ABI versions × compat layers (Linux, Windows, OCI, WASI).
- **Performance**: microbenchmarks + macrobenchmarks cu gate (vezi 14.4).
- **Security**: red-team scenarios, fuzz security-relevant, penetration tests.

### Acoperire
- Lint custom „test required when":
  - new public API → tests required.
  - bug fix → regression test required.
  - `unsafe` block added → property test or formal proof required.

### Producție
- 0 PRs merged fără teste corespunzătoare.
- Coverage gate enforced on changed code (Δ ≥ 0).

### Închidere 14.1
- Toate categoriile au harness-uri funcționale și gate-uri în CI.

---

## 14.2 Hardware-in-the-loop (HIL) labs

### Scop exact
A valida AXON pe hardware real, pe matrix de configurații representative, automat.

### Lab matrix
- x86_64: Intel Sapphire Rapids, Emerald Rapids, AMD Zen 4 (Genoa), Zen 5 (Turin), plus prev gen pentru regression.
- ARM64: Ampere Altra, AmpereOne, NVIDIA Grace, Apple Silicon (server-equiv), Arm Neoverse N2/V2 reference.
- RISC-V: SiFive P670, P870 reference boards, Tenstorrent, Rivos, SOPHGO SG2042.
- NICs: Intel ice/idpf, Mellanox CX-7, Broadcom Thor.
- Storage: NVMe Gen4/5, SAS legacy minimal.
- Display: HDR-capable monitor, VRR, multi-output.
- USB: USB 4 / Thunderbolt 5 hubs.

### Sub-sisteme
- `axlab::orchestrator` — Provision, run, collect, report.
- `axlab::pdu` — power control via PDU API (reset, power-cycle).
- `axlab::serial` — UART capture central.
- `axlab::media` — keyboard/mouse/HID injection if needed.
- `axlab::reports` — pass/fail per platform per test, dashboard.

### Politici
- Each release MUST pass full HIL matrix.
- New HW vendor support requires HIL slot for 6 months before claiming „supported".

### Edge cases
- Flaky tests: quarantined cu auto-bug filed.

### Producție
- Full HIL pass < 8 hours.

### Închidere 14.2
- HIL CI verde 95%+ release-blocking.

---

## 14.3 Compliance

### Scop exact
A obține și menține certificări formale relevante.

### Țintele
- **POSIX 2024** (Open Group): Base + Realtime + Threads (vezi 9.4).
- **FIPS 140-3** pentru `axcrypto`: Level 1 minim, Level 2 țintă.
- **Common Criteria EAL4+** pentru un profil server hardened.
- **HIPAA / PCI-DSS / SOC 2** alignment guides per regulated workload.
- **Reproducible Builds** spec compliance (vezi 11.1).
- **ATT&CK detect+respond** drills regulate.
- **CIS Benchmarks**-equivalent pentru AXON.

### Sub-sisteme
- `axcompliance::tests` — automated test suites per cert.
- `axcompliance::evidence` — collect artifacts for audit.
- `axcompliance::policy_packs` — preset configs ce duc la compliant baseline.

### Politici
- Each cert have an owner team + roadmap; audit trail in repo.
- Compliance findings tracked în issue tracker dedicated.

### Producție
- POSIX cert obtained for at least one MAJOR.
- FIPS 140-3 cert obtained for `axcrypto` module.

### Închidere 14.3
- Certs achieved or in advanced certification stage with fixed roadmap.

---

## 14.4 Performance regression gates

### Scop exact
A preveni degradări insidious de performance prin gate-uri automate.

### Sub-sisteme
- `axperf-bench` — suite de microbenchmarks (syscall latency, IPC RTT, sched wakeup, fs ops, net throughput, crypto ops).
- `axperf-macro` — workload macrobenchmarks (nginx, redis, postgres, kafka, fio, iperf3, kernbench-equivalent).
- `axperf-baseline` — baseline per arh per release.
- `axperf-ci` — runs per-PR (subset rapid) și nightly (full).
- `axperf-trends` — dashboards.

### Gates
- PR rejected if microbench Δ > 5% regression on hot path.
- PR rejected if macrobench Δ > 3% regression sustained.
- Annual review of baselines (avoid creep).

### Politici
- Performance fixes celebrate, not penalize; gates simetrice (improvement încurajat, regression blocat).

### Edge cases
- Noisy benchmarks: median of 21 runs, IQR-based outlier filter.
- HW supply variation: dedicated stable runners.

### Teste meta
- Validate harness reproducibility (run on same machine 3x → variance < 1%).

### Producție
- Trend dashboards public.
- 0 silent regressions for 12-month windows.

### Închidere 14.4
- Gates active in CI cu owner per benchmark.

---

---

# Partea XV — Hartă globală + Roadmap

## 15.1 Hartă globală a subsistemelor

Diagrama de mai jos enumeră toate subsistemele AXON, organizate pe straturi de la hardware la utilizator. Săgețile implicite merg de jos în sus (consumator → furnizor).

### Strat 0 — Hardware Root of Trust + Firmware
- T0: TPM 2.0 / Pluton / AMD ASP / ARM RoT / RISC-V Zkr+RoT
- T1: UEFI 2.10+ / coreboot+payload / OpenSBI v1.5+

### Strat 1 — Boot
- AXON-Boot (bootloader propriu, signed hibrid Ed25519+ML-DSA)
- Measured Boot (PCR / RTMR / vTPM / REM)
- AxHandoff structure
- Early init pre-MMU per-arh
- Recovery image bootabil independent

### Strat 2 — OSTD (kernel privileged core)
- HAL: cpu, mmu, irq, timer, trap, syscall, cache, hwrng, perf
- PMM (buddy + NUMA), VMM (rmap + folio), Slab (axslab)
- Page cache + Writeback
- Tier manager (DRAM ↔ CXL)
- Capability table + Object/Handle model
- IPC primitives (axport / axring / axshm / axevent / axdoor)
- Scheduler core dispatch
- IRQ chip drivers (LAPIC/x2APIC, GIC v3/v4 + ITS, PLIC + AIA APLIC/IMSIC)
- Time/timer core, clocksources
- SMP bring-up + NUMA topology
- KASLR, KPTI-ext, CFI (CET/BTI+PAC/Zicfilp+Zicfiss), W^X
- Confidential mode plumbing (cc::detect / cc::memory / cc::attest)
- Hypervisor primitives (axhv core, axhv::cc::{tdx,snp,cca,cove})

### Strat 3 — Service kernel layer (safe Rust, in-kernel)
- Scheduler classes: axrt-deadline, axrt-fifo/rr, axfair (CFS-class), axext (BPF-class), axidle
- Energy model + DVFS (schedutil-class)
- VFS (namespace, mount, dcache, icache, perm, xattr, watch, quota)
- Block layer mq (kyber, none) + dm (linear, stripe, mirror, snapshot, crypt, integrity, multipath)
- NIC ring abstraction + axxdp verifier
- L2/L3/L4 protocol cores (Ethernet/VLAN/bridge/LAG; IPv6/IPv4/SRv6/tunnels/NAT/conntrack; TCP-BBRv3/UDP/QUIC/SCTP)
- Sockets + axring opcodes
- axfilter (seccomp-class), axmac engine
- axkdump, axkgdb
- axbpf verifier + runtime
- Linux ABI compat shim (fast paths)

### Strat 4 — System services (T4 userspace privileged)
- axinit (PID 1, supervisor, units, axgroup)
- axdrvmgr (driver manager + supervisor + iommu programming)
- axbroker (capability broker + policy)
- axkms (key management, multi-backend RoT)
- axattest (local & remote attestation)
- axcompliance/policy daemons
- axlogind (login), axseatd (multi-seat), axuserdb, axpamlike
- axkdump-collector
- axfwd (firewall daemon, compiles to axbpf)
- axfrr (BGP/OSPF/IS-IS/RIP daemons), axbird-class
- axntpd, axdhcpd-client, axdnsd-stub
- axwl compositor (display), axheadless variant
- axaud (audio server, PipeWire-class)
- axinput-router
- axbatd, axthermald, axpmd (power management)
- axupd (A/B updates), axrescue agent
- axcr (container runtime, OCI)
- axwasm (Wasm/WASI runtime)
- axhv user-side (VM lifecycle), axvmm (Type-2 VMM)
- axmigrate (live migration)
- axfw (firewall policy compiler)

### Strat 5 — Driver framework (UMD by default)
- Bus drivers: PCIe/USB/NVMe/Virtio/I2C/SPI/GPIO/UART/MMIO/CXL
- Storage drivers: NVMe local, NVMe-oF, SED, multipath
- NIC drivers: ice, idpf, mlx5, bnxt, r8169, virtio-net, smartnic
- GPU drivers: AMD/Intel/NV-open/virtio-gpu (Mesa-class)
- Audio: USB Audio, BT LE Audio (LC3, Auracast), HDA
- Input: HID, Bluetooth HID, libinput-class
- Sensors, accelerometer, fingerprint, biometric SE
- Bluetooth, Wi-Fi (UMD)
- Accelerators: NPU/TPU-class, FPGA
- SDK: axdrv-rs, axdrv-c, axdrv-mock, axdrv-cert, axdrv-gen

### Strat 6 — Userspace platform
- libax (libc-class) Rust + C ABI POSIX-2024 superset
- axld dynamic linker (PAL ELF + PE/COFF)
- axcrypto (FIPS-aligned + PQC: ML-KEM, ML-DSA, SLH-DSA)
- axtls (TLS 1.3 + PQC hibrid)
- axwin (Windows PE compat)
- axlinux (Linux ABI compat)
- axsandbox profiles
- ICU + tz + IDN + shaping (i18n)
- axsh (POSIX shell)

### Strat 7 — Applications & ecosystems
- Standard utilities (Single UNIX Specification + AXON extensions)
- Reference apps: terminal, file manager, browser hooks, media player, IDE adapters
- Server stacks: nginx-class, redis-class, postgres ports
- Container images via axcr
- Wasm components via axwasm

### Strat 8 — Toolchain & SDK
- LLVM (pinned), Clang, lld, lldb, libc++
- Rustc + cargo (bootstrapped)
- Go (gollvm-class) optional
- DWARF5 + axgdb + Sanitizers (ASan/TSan/MSan/UBSan/KASAN/KCSAN/HWASan/MTE)
- axsdk (Rust + C), exemple, doc, IDE configs
- Cross-build matrix (host × target)

### Strat 9 — Build & Release pipeline
- axbuild (reproducible, hermetic, SLSA L3+)
- axpkg (semnat hibrid, SBOM SPDX/CycloneDX)
- axrepo (mirroring + delta + rekor-class transparency log)
- axupd A/B + delta + anti-rollback
- Recovery image + factory reset crypto-erase

### Strat 10 — Observability & Operations
- axlog (structured + signed + hash-chain)
- axtrace (OTel + axbpf tracing)
- axperf (sampling + offcpu + lock + heap + flame)
- axmetrics (OTel + Prom export)
- axcrashpad / axdumpd
- axcompliance evidence collection
- HIL labs orchestration

### Strat 11 — Process / governance
- ADR repository (architectural decisions)
- Vulnerability response (security@axon.os, CNA, embargo, hot-patch)
- Compliance certifications track (POSIX, FIPS 140-3, CC EAL4+)
- Performance baseline tracking
- Public reproducible-build verifier
- Two-person release ceremony cu offline keys

### Diagrama dependențelor (textual)
```
Apps + Compat layers (axwin / axlinux / axcr / axwasm)
        │
        ▼
libax + axld + axcrypto + axtls + axsh + ICU
        │
        ▼
T4 services (axinit, axdrvmgr, axbroker, axkms, axattest,
             axwl, axaud, axinput, axfrr, axfwd, axupd, axhv, axvmm, ...)
        │
        ▼
Service kernel layer (VFS, block mq, net stack, scheduler classes,
                      axfilter, axmac, axbpf, axkdump, ...)
        │
        ▼
OSTD (HAL, MM, IPC, capabilities, scheduler core, IRQ, time, cc, hv core)
        │
        ▼
Boot chain (AXON-Boot, AxHandoff, measured + secure boot)
        │
        ▼
Firmware (UEFI / coreboot / OpenSBI) + RoT (TPM/Pluton/ASP/RoT)
        │
        ▼
Hardware (x86_64 / ARM64 / RISC-V64; PCIe/USB/NVMe/CXL/...)
```

---

## 15.2 Roadmap secvențial de implementare (boot → production-ready)

Roadmap-ul este organizat în **etape secvențiale** (M0..M12). Fiecare etapă are obiective clare, criterii de exit (Definition of Done), și artefacte produse. Etapa N nu începe înainte ca etapa N-1 să fie închisă.

### M0 — Fundament: ADR-uri, toolchain bootstrap, repo schelet (lună 0–2)

**Obiective:**
- Repo monorepo creat cu structura de directoare, CI minimal, branch policies.
- Toolchain pinned: LLVM commit, Rust tag, lld. Bootstrap reproducibil pe Linux host.
- ADR-001..ADR-020 scrise: framekernel, capabilities, Rust-first, no fork, ABI version, etc.
- `axbuild` minimal funcțional: poate compila un „hello world" pentru x86_64-axon-elf.
- Convenții cod, lint-uri custom, hooks pre-commit.
- Sandbox-uri build verificat hermetice.

**Exit:**
- `cargo build --target x86_64-axon-elf` produce un ELF rulabil în QEMU stub.
- 100% reproducibil pe 2 mașini diferite.
- ADR-uri publicate.

### M1 — Boot chain & early init (lună 2–4)

**Obiective:**
- AXON-Boot pe x86_64 (UEFI app), encrypt-disk skipped initial.
- AxHandoff structure stabilă.
- Early init pre-MMU + activare MMU pe x86_64.
- Console UART output.
- Panic cu print clar.
- TPM measurement basic (signature verify Ed25519 only initial; ML-DSA add at M5).

**Exit:**
- AXON kernel boot pe QEMU + pe HW real Intel/AMD modern.
- Mesaj „kernel_main reached" pe consola.
- Boot reproducibil bit-identic.

### M2 — Kernel core: MM + threads + scheduler core + IPC primitive (lună 4–8)

**Obiective:**
- PMM buddy + NUMA stub.
- VMM: AddressSpace, mmap/munmap/mprotect, fault handler (anon + zero-fill).
- Slab axslab basic.
- Threads + processes (no fork; ax_proc_create + ax_thread_create).
- Scheduler axfair single-class.
- Capability table.
- IPC: axport sync + axring async (subset opcodes).
- HAL solid pentru x86_64.

**Exit:**
- Userspace „init" rulează ca PID 1 stub, scrie pe consolă.
- Două threads pot comunica prin axport.
- KASAN gate verde pe core.

### M3 — Multi-arch parity (lună 8–11)

**Obiective:**
- HAL ARM64 complete (GIC, generic timer, MMU 4K granule, PAN/UAO, BTI/PAC).
- HAL RISC-V64 complete (PLIC + AIA, time + Sstc, Sv48/Sv57, Zicfilp+Zicfiss).
- AXON-Boot pe ARM64 (UEFI) și RISC-V (OpenSBI payload).
- Boot reușit identic logic pe toate 3 arches.
- SMP bring-up multi-core.

**Exit:**
- Same userspace stub rulează pe x86_64 + ARM64 + RISC-V.
- HIL pe HW real per arh începe (chiar dacă lab-ul e mic).

### M4 — Storage stack baseline (lună 11–14)

**Obiective:**
- Block layer mq.
- NVMe driver UMD funcțional.
- VFS layer cu dcache/icache/page cache.
- AXFS read-only varianta on-disk format frozen, write path stub.
- ext4 read-only port pentru porting/test images.
- initramfs cu utility minimal.
- Pseudo FS: procfs, sysfs, devfs subset.

**Exit:**
- Boot din rootfs AXFS read-only.
- Read 1 GB file via NVMe, checksum verify.

### M5 — Crypto + signing + measured boot complet (lună 13–15, paralel cu M4)

**Obiective:**
- axcrypto: AES-GCM, SHA-256/3, ChaCha20-Poly1305, BLAKE3, Ed25519, X25519, ML-KEM-768, ML-DSA-65, SLH-DSA.
- AXON-Boot: signature hibrid Ed25519+ML-DSA enforcement.
- Measured boot extins în PCR / RTMR.
- axkms basic cu TPM 2.0 backend.
- Disk encryption (axcrypt) integrat în AXFS.

**Exit:**
- Verified Boot Enforcing mode functional pe x86_64 cu TPM2.
- Encrypted rootfs unlock cu PIN + TPM unseal.

### M6 — Filesystem write path + transactions + snapshots (lună 15–18)

**Obiective:**
- AXFS write path complet: B-tree CoW, journal, ML-DSA-signed transaction log.
- Snapshots, send/recv.
- Scrub.
- RAID 0/1/10/Z basic.
- ext4/XFS read-write compat (port).
- Power-loss zero-corruption tested.

**Exit:**
- xfstests gate verde pe AXFS.
- 100k power-fail injection cycles, no corruption.

### M7 — Network stack (lună 17–20)

**Obiective:**
- L2/L3/L4 cores funcționale: Ethernet, VLAN, bridge, IPv6+IPv4, TCP-BBRv3, UDP, QUIC.
- Sockets + axring opcodes net.
- NIC drivers: virtio-net, ixgbe/ice (server), r8169 (desktop).
- TLS 1.3 + PQC hibrid via axtls.
- kTLS data path.
- DNS resolver + DoT/DoH.

**Exit:**
- nginx port rulează, serves HTTPS cu PQC hibrid.
- iperf3 throughput ≥ 80% line-rate 25 Gbps.

### M8 — Driver framework matur + buses + ACPI/DT (lună 19–22, overlap M7)

**Obiective:**
- axdrvmgr T4 service.
- IOMMU programming pentru DMA scoped.
- ACPI 6.5+ parser + AML interpreter (subset boot+hotplug+suspend).
- DT parser cu overlay support.
- USB stack + xHCI driver.
- Hot-plug detect-bind-recover cycle stable.
- Live driver swap reference (NVMe).
- SDK driver complet (axdrv-rs + axdrv-c).

**Exit:**
- 30 device classes covered cu drivere reference.
- HIL pe matrix expanded.

### M9 — Userspace platform: libax, ELF/PE loader, init, login, display, audio, input (lună 22–26)

**Obiective:**
- libax POSIX-2024 surface complete.
- axld dynamic linker complet (ELF).
- axinit unit format + supervisor + activations.
- axlogind, axseatd, axuserdb, axpamlike (password + WebAuthn/FIDO2).
- axwl compositor + axdrm + GPU driver (Mesa-class) virtio-gpu prim.
- axaud server + USB Audio.
- axinput + libinput-class.
- ICU + tz + IDN + shaping.

**Exit:**
- Login + GUI session functional cu un terminal + un browser port.
- Audio output prin USB DAC.

### M10 — Compat layers, container runtime, Wasm (lună 26–30)

**Obiective:**
- axlinux: LTP subset gate verde, container distros (Alpine/Debian/UBI) rulează.
- axcr container runtime OCI conform.
- axwasm WASI preview2 + Component Model.
- axwin minimal subset, console + simple GUI Windows apps.
- POSIX 2024 cert path open.

**Exit:**
- Top-100 Linux server tools rulează unmodified.
- Top OCI images pull+run.
- Wasm spec suite verde.

### M11 — Security hardening, observability, virtualizare host (lună 28–34)

**Obiective:**
- axmac + reference policy.
- axbroker + policy framework runtime.
- axfilter + sandbox profiles per app class.
- axlog + axtrace + axperf + axmetrics complet.
- axcrashpad pipeline.
- axhv Type-1 (KVM-class) + axvmm Type-2 + virtio drivers complet.
- Confidential VMs guest pe TDX/SEV-SNP/CCA/CoVE (host pe ≥ 2).
- Live migration.
- HIL extins.
- Update A/B + delta + rollback + anti-downgrade.
- Recovery + factory-reset crypto-erase.
- Vulnerability response process activ.

**Exit:**
- E2E security review external pass.
- Reference deployments stable.
- Compliance: POSIX cert obtinut, FIPS 140-3 cert pe `axcrypto` în lab evaluation.

### M12 — Production launch (lună 34–36)

**Obiective:**
- Performance regression gates active 3+ luni continuu.
- Reproducible-build verifier public.
- SBOM + transparency log per release.
- Documentația publică completă (specs, ADR-uri, dev guides, ops guides).
- Roadmap public N+1.
- 30-day soak verde pe servere reference.
- LTS branch policy publicată.

**Exit (Definition of Production-Ready):**
- Toate cele 13 părți ale acestei specificații au toate ramurile la „închidere atinsă".
- Imagine release semnată cu ceremonie offline + ML-DSA.
- Compliance certs achieved or in advanced cert.
- Public deployments în 3+ organizații independente cu uptime > 99.9% pe 90 zile.

---

## 15.3 Critică internă & limitele acestui document

Această specificație este completă structural pentru a ghida un program de implementare multianual. Nu înlocuiește:
- Specificațiile detaliate per format binar (axhandoff, axpkg, on-disk AXFS) — care vor fi documente separate referite din această specificație.
- Codul Rust real — care este sursa de adevăr finală.
- ADR-urile per decizie individuală — care detaliază alternativele cu tabele de comparație extensive.

Părțile de tip „NU se implementează" sunt explicit normative: orice tentativă de a re-introduce un item pe lista neagră cere ADR cu contrazicere argumentată, semnată de doi reviewers + arhitect.

---

## 15.4 Concluzii

AXON definește un sistem de operare 64-bit, framekernel, capability-first, memory-safe prin construcție, crypto-agile cu PQC hibrid default, confidential-computing-native, observabil din proiectare, reproducibil din proiectare, multi-arch (x86_64 + ARM64 + RISC-V64), cu toolchain self-hosting și ABI stabil.

Documentul, prin cele 15 părți și șablonul fix de 18 puncte per ramură, definește criteriile sub care fiecare componentă este considerată „închisă" și combinat — sistemul este considerat „production-ready".

---

> **Stare document:** Toate cele 15 părți — închise structural. Versiune document 1.0 final.
