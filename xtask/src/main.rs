//! AXON build/run orchestrator.
//!
//! Invoked via `cargo xtask <command>` (alias in `.cargo/config.toml`).
//!
//! Subcommands:
//!   build  [--release]          Build the kernel ELF.
//!   iso    [--release]          Build kernel + GRUB2 rescue ISO.
//!   qemu   [--release] [--gdb]  Build ISO + boot in QEMU with serial→stdout.
//!   clean                       Remove `target/`.
//!   check                       `cargo check` the kernel.
//!   clippy                      `cargo clippy` with `-D warnings`.
//!
//! `iso`  requires `grub-mkrescue` + `xorriso`. On Windows the tools are
//! invoked via WSL automatically if they are not on the native PATH.
//! `qemu` requires `qemu-system-x86_64` (native or from the QEMU installer).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let cmd  = args.first().map(String::as_str).unwrap_or("help");
    let rest: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();

    let result = match cmd {
        "build"  => task_build(&rest),
        "iso"    => task_iso(&rest),
        "qemu"   => task_qemu(&rest),
        "clean"  => task_clean(),
        "check"  => task_check(),
        "clippy" => task_clippy(),
        "help" | "-h" | "--help" => { print_help(); Ok(()) }
        other => Err(format!("unknown subcommand: {other}").into()),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => { eprintln!("xtask error: {e}"); ExitCode::FAILURE }
    }
}

fn print_help() {
    eprintln!("AXON xtask\n");
    eprintln!("USAGE:");
    eprintln!("  cargo xtask build  [--release]");
    eprintln!("  cargo xtask iso    [--release]");
    eprintln!("  cargo xtask qemu   [--release] [--gdb]");
    eprintln!("  cargo xtask clean");
    eprintln!("  cargo xtask check");
    eprintln!("  cargo xtask clippy");
}

type DynErr = Box<dyn std::error::Error>;

fn workspace_root() -> PathBuf {
    let manifest = env!("CARGO_MANIFEST_DIR");
    PathBuf::from(manifest).parent().unwrap().to_path_buf()
}

fn cargo() -> Command {
    let mut c = Command::new(env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    c.current_dir(workspace_root());
    c
}

fn run(mut cmd: Command) -> Result<(), DynErr> {
    let prog = format!("{:?}", cmd);
    eprintln!("xtask: $ {prog}");
    let status = cmd.status().map_err(|e| format!("spawn failed ({e}): {prog}"))?;
    if !status.success() {
        return Err(format!("command failed ({}): {prog}", status).into());
    }
    Ok(())
}

// --------------------------------------------------------------------------
// Paths
// --------------------------------------------------------------------------

fn profile_dir(release: bool) -> &'static str {
    if release { "release" } else { "debug" }
}

fn target_triple() -> &'static str { "x86_64-axon" }

fn kernel_path(release: bool) -> PathBuf {
    workspace_root()
        .join("target")
        .join(target_triple())
        .join(profile_dir(release))
        .join("axon-kernel")
}

fn iso_path(release: bool) -> PathBuf {
    workspace_root()
        .join("target")
        .join(target_triple())
        .join(profile_dir(release))
        .join("axon.iso")
}

fn iso_root_path() -> PathBuf {
    workspace_root().join("target").join("iso_root")
}

// --------------------------------------------------------------------------
// Tasks
// --------------------------------------------------------------------------

fn task_build(args: &[&str]) -> Result<(), DynErr> {
    let release = args.contains(&"--release");
    let mut c = cargo();
    c.args(["build", "-p", "axon-kernel", "--bin", "axon-kernel"]);
    if release { c.arg("--release"); }
    run(c)?;
    eprintln!("xtask: kernel → {}", kernel_path(release).display());
    Ok(())
}

fn task_iso(args: &[&str]) -> Result<(), DynErr> {
    let release = args.contains(&"--release");
    task_build(args)?;

    let iso_root = iso_root_path();
    let grub_dir = iso_root.join("boot").join("grub");
    fs::create_dir_all(&grub_dir)?;

    // Copy kernel ELF.
    fs::copy(kernel_path(release), iso_root.join("boot").join("axon-kernel"))?;

    // GRUB config: Multiboot2, zero timeout.
    fs::write(grub_dir.join("grub.cfg"),
        "set timeout=0\n\
         set default=0\n\
         menuentry \"AXON\" {\n\
             multiboot2 /boot/axon-kernel\n\
             boot\n\
         }\n"
    )?;

    let iso = iso_path(release);

    // Prefer native grub-mkrescue, fall back to WSL on Windows.
    let status = run_grub_mkrescue(&iso_root, &iso)?;
    drop(status);

    eprintln!("xtask: ISO → {}", iso.display());
    Ok(())
}

/// Run `grub-mkrescue -o <iso> <iso_root>`.
/// On Windows: if grub-mkrescue is not on native PATH, delegate via WSL.
fn run_grub_mkrescue(iso_root: &Path, iso: &Path) -> Result<(), DynErr> {
    // Convert Windows paths to WSL paths if needed.
    if cfg!(target_os = "windows") && !native_has("grub-mkrescue") {
        return run_via_wsl("grub-mkrescue", &[
            "-o", &win_to_wsl(iso)?,
            &win_to_wsl(iso_root)?,
        ]);
    }

    let mut c = Command::new("grub-mkrescue");
    c.arg("-o").arg(iso).arg(iso_root);
    run(c)
}

fn task_qemu(args: &[&str]) -> Result<(), DynErr> {
    let release = args.contains(&"--release");
    let gdb     = args.contains(&"--gdb");

    task_iso(args)?;

    let qemu = locate_qemu()?;
    let iso  = iso_path(release);

    let mut c = Command::new(&qemu);
    c.args([
        "-machine", "q35",
        "-cpu", "max",
        "-m", "256M",
        "-no-reboot",
        "-no-shutdown",
        "-serial", "stdio",
        "-display", "none",
        "-cdrom", iso.to_str().unwrap(),
    ]);
    if gdb {
        c.args(["-S", "-gdb", "tcp::1234"]);
        eprintln!("xtask: QEMU paused — attach GDB on localhost:1234");
    }
    run(c)
}

fn task_clean() -> Result<(), DynErr> {
    run({ let mut c = cargo(); c.arg("clean"); c })
}

fn task_check() -> Result<(), DynErr> {
    run({ let mut c = cargo(); c.args(["check", "-p", "axon-kernel"]); c })
}

fn task_clippy() -> Result<(), DynErr> {
    run({ let mut c = cargo(); c.args(["clippy", "-p", "axon-kernel", "--", "-D", "warnings"]); c })
}

// --------------------------------------------------------------------------
// Helpers
// --------------------------------------------------------------------------

fn locate_qemu() -> Result<PathBuf, DynErr> {
    if let Ok(p) = env::var("QEMU_SYSTEM_X86_64") {
        return Ok(PathBuf::from(p));
    }
    let candidates = [
        "qemu-system-x86_64",
        "qemu-system-x86_64.exe",
        r"C:\Program Files\qemu\qemu-system-x86_64.exe",
        r"C:\Program Files (x86)\qemu\qemu-system-x86_64.exe",
        "/usr/bin/qemu-system-x86_64",
        "/usr/local/bin/qemu-system-x86_64",
        "/opt/homebrew/bin/qemu-system-x86_64",
    ];
    for c in candidates {
        let p = Path::new(c);
        if p.is_absolute() && p.exists() { return Ok(p.to_path_buf()); }
        if !p.is_absolute() && which(c).is_some() { return Ok(PathBuf::from(c)); }
    }
    Err("qemu-system-x86_64 not found. Install QEMU or set QEMU_SYSTEM_X86_64.".into())
}

fn which(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    for dir in env::split_paths(&path) {
        let p = dir.join(name);
        if p.is_file() { return Some(p); }
    }
    None
}

fn native_has(prog: &str) -> bool { which(prog).is_some() }

/// Convert a Windows absolute path to its WSL mount equivalent.
/// `C:\foo\bar` → `/mnt/c/foo/bar`
fn win_to_wsl(p: &Path) -> Result<String, DynErr> {
    let s = p.to_str().ok_or("non-UTF8 path")?;
    // Drive letter: first char + colon
    let mut chars = s.chars();
    let drive = chars.next().ok_or("empty path")?.to_ascii_lowercase();
    let rest  = chars.as_str(); // everything after the drive letter
    // Strip leading colon, replace backslashes.
    let rest = rest.trim_start_matches(':').replace('\\', "/");
    Ok(format!("/mnt/{drive}{rest}"))
}

/// Run a command inside WSL, forwarding all arguments as WSL shell arguments.
fn run_via_wsl(prog: &str, args: &[&str]) -> Result<(), DynErr> {
    let mut c = Command::new("wsl");
    c.arg(prog);
    for a in args { c.arg(a); }
    run(c)
}
