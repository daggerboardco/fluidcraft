//! What this computer has, for Preferences → Hardware: the processor, its
//! cores and threads, memory, and the graphics cards with their memory.
//!
//! Linux only, read from `/proc` and `/sys` without extra crates; NVIDIA card
//! names and memory come from `nvidia-smi` when it is installed. Anything that
//! cannot be read is left unknown rather than guessed.
use std::path::Path;
use std::time::Duration;

/// One graphics card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gpu {
    /// The card's name when known, else its maker and PCI device id.
    pub name: String,
    /// PCI vendor id (0x10de NVIDIA, 0x1002 AMD, 0x8086 Intel).
    pub vendor: u32,
    /// PCI device id.
    pub device: u32,
    /// Dedicated memory in bytes, when the driver reports it.
    pub memory: Option<u64>,
    /// PCI address (`0000:01:00.0`), when known.
    pub pci: Option<String>,
}

/// The detected hardware. `None` fields could not be read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hardware {
    pub cpu_model: Option<String>,
    /// Physical cores across all processors.
    pub cores: Option<usize>,
    /// Hardware threads (logical processors) this process may use.
    pub threads: usize,
    pub memory_total: Option<u64>,
    pub memory_available: Option<u64>,
    pub gpus: Vec<Gpu>,
}

impl Hardware {
    /// Cores to solve on when the user has not chosen: every physical core
    /// but one, so the computer stays responsive, and at least one.
    pub fn recommended_solver_cores(&self) -> usize {
        recommended_cores(self.cores, self.threads)
    }
    /// The most cores a solve may be given: the hardware threads.
    pub fn max_solver_cores(&self) -> usize {
        self.threads.max(self.cores.unwrap_or(1)).max(1)
    }
}

/// The most cores the "Cores to use for solving" field offers: the hardware
/// threads, or the number already chosen if larger, between 1 and `ceiling`.
pub fn solver_cores_limit(threads: usize, chosen: usize, ceiling: usize) -> usize {
    threads.max(chosen).clamp(1, ceiling.max(1))
}

/// See [`Hardware::recommended_solver_cores`]; threads stand in for cores
/// when the core count is unknown.
pub fn recommended_cores(cores: Option<usize>, threads: usize) -> usize {
    let cores = cores.unwrap_or(threads).max(1);
    if cores > 2 {
        cores - 1
    } else {
        cores
    }
}

/// The core counts every solve-rank rule works from (#289): the physical
/// cores, capped at the hardware threads a process may use — a process
/// limited to fewer threads than the machine has (a VM or container
/// orchestrator's quota) cannot use every core either — and the threads
/// themselves. Threads stand in for cores where the core count cannot be
/// read. One read for every rule that needs it, so the command line and
/// the app never drift apart.
pub fn system_core_counts() -> (Option<usize>, usize) {
    let (_, cores, processors) = std::fs::read_to_string("/proc/cpuinfo")
        .map(|text| parse_cpuinfo(&text))
        .unwrap_or((None, None, 0));
    let threads = std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(processors.max(1));
    (cores.map(|cores| cores.min(threads)), threads)
}

/// The rank count a solve runs on when none is chosen (#289): this
/// computer's recommended solver cores ([`system_core_counts`]), the same
/// rule as Preferences → Hardware → "Cores to use for solving" on
/// Automatic — every physical core but one, so the computer stays
/// responsive, and at least one.
pub fn auto_solver_cores() -> usize {
    let (cores, threads) = system_core_counts();
    recommended_cores(cores, threads)
}

/// The fewest cells one rank should own for splitting to pay off (#290).
///
/// Splitting a mesh costs halo exchange across every rank boundary, a
/// decomposition pass, and (after a parallel solve) a serial reconstruction;
/// below roughly this many cells per rank those fixed costs outweigh the solve
/// itself, so fewer ranks — or the serial path — run faster. A published
/// OpenFOAM scaling study (doi:10.5281/zenodo.807481) measured its efficiency
/// regressions at about 10^4 cells per task; a desktop's cheaper inter-rank
/// communication means this is a conservative starting value, kept here as the
/// one place to tune it.
pub const CELLS_PER_RANK_FLOOR: usize = 10_000;

/// The auto rank count (#290): the hardware default ([`auto_solver_cores`]),
/// but never more ranks than the case's mesh can use efficiently. A mesh of
/// `n_cells` supports at most `n_cells / CELLS_PER_RANK_FLOOR` ranks (at least
/// one), and the result is the smaller of that and the hardware default, never
/// below one. When the cell count is unknown — the case is not meshed, or its
/// mesh carries no readable count — the hardware default stands; the rule
/// never guesses a size it cannot see.
pub fn auto_ranks_for(hardware: usize, n_cells: Option<usize>) -> usize {
    match n_cells {
        Some(cells) if cells > 0 => {
            let by_size = (cells / CELLS_PER_RANK_FLOOR).max(1);
            hardware.min(by_size).max(1)
        }
        _ => hardware.max(1),
    }
}

/// The cell count OpenFOAM recorded in a mesh file's header, if present.
///
/// `polyMesh` writes `nCells:N` — the mesh's own cell count — into the `note`
/// field of the owner/neighbour file headers, so reading just the header is
/// cheap and authoritative; no full-mesh scan. Pure, so it is unit-testable
/// without a mesh on disk.
fn parse_n_cells_note(text: &str) -> Option<usize> {
    let start = text.find("nCells:")? + "nCells:".len();
    let digits: String = text[start..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse().ok()
}

/// Read the head of a mesh file — the FoamFile header, where OpenFOAM writes
/// the `nCells:` note — without reading the whole mesh. Bounded to 8 KiB.
fn read_mesh_header(path: &std::path::Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut buf = Vec::new();
    file.by_ref().take(8192).read_to_end(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// The number of cells in a meshed case (#290), read from the mesh header
/// OpenFOAM wrote. `None` when the case is not meshed or carries no readable
/// count, so callers fall back to the hardware default rather than guess.
pub fn case_cell_count(case: &std::path::Path) -> Option<usize> {
    for name in ["owner", "neighbour"] {
        let path = case.join("constant").join("polyMesh").join(name);
        if let Ok(head) = read_mesh_header(&path) {
            if let Some(n) = parse_n_cells_note(&head) {
                return Some(n);
            }
        }
    }
    None
}

/// The maker's name for a PCI vendor id.
pub fn vendor_name(vendor: u32) -> &'static str {
    match vendor {
        0x10de => "NVIDIA",
        0x1002 | 0x1022 => "AMD",
        0x8086 => "Intel",
        0x1af4 | 0x1234 | 0x15ad => "Virtual",
        _ => "Other",
    }
}

/// Model name, physical cores and logical processors from `/proc/cpuinfo`.
/// Physical cores count distinct (`physical id`, `core id`) pairs.
pub fn parse_cpuinfo(text: &str) -> (Option<String>, Option<usize>, usize) {
    let mut model = None;
    let mut processors = 0;
    let mut pairs = std::collections::BTreeSet::new();
    let (mut package, mut core) = (None, None);
    let mut flush = |package: &mut Option<String>, core: &mut Option<String>| {
        if let Some(core) = core.take() {
            pairs.insert((package.take().unwrap_or_default(), core));
        }
        package.take();
    };
    for line in text.lines() {
        if line.trim().is_empty() {
            flush(&mut package, &mut core);
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        match key {
            "processor" => processors += 1,
            "model name" | "Model" | "cpu model" if model.is_none() && !value.is_empty() => {
                model = Some(value.to_owned())
            }
            "physical id" => package = Some(value.to_owned()),
            "core id" => core = Some(value.to_owned()),
            _ => {}
        }
    }
    flush(&mut package, &mut core);
    let cores = (!pairs.is_empty()).then_some(pairs.len());
    (model, cores, processors)
}

/// Total and available memory in bytes from `/proc/meminfo`.
pub fn parse_meminfo(text: &str) -> (Option<u64>, Option<u64>) {
    let field = |name: &str| {
        text.lines().find_map(|line| {
            let rest = line.strip_prefix(name)?.strip_prefix(':')?;
            let kib: u64 = rest.trim().trim_end_matches("kB").trim().parse().ok()?;
            kib.checked_mul(1024)
        })
    };
    (field("MemTotal"), field("MemAvailable"))
}

/// `nvidia-smi --query-gpu=name,memory.total,pci.bus_id --format=csv,noheader,nounits`
/// lines: name, memory in MiB and the PCI address.
pub fn parse_nvidia_smi(text: &str) -> Vec<(String, Option<u64>, String)> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.rsplitn(3, ',').map(str::trim);
            let bus = parts.next()?;
            let memory = parts.next()?;
            let name = parts.next()?;
            if name.is_empty() {
                return None;
            }
            let memory = memory
                .parse::<u64>()
                .ok()
                .and_then(|mib| mib.checked_mul(1024 * 1024));
            Some((name.to_owned(), memory, normalise_pci(bus)))
        })
        .collect()
}

/// `00000000:01:00.0` (nvidia-smi) and `0000:01:00.0` (sysfs) name the same slot.
fn normalise_pci(address: &str) -> String {
    let address = address.trim().to_ascii_lowercase();
    match address.split_once(':') {
        Some((domain, rest)) if domain.len() > 4 => {
            format!("{}:{rest}", &domain[domain.len() - 4..])
        }
        _ => address,
    }
}

fn hex(text: &str) -> Option<u32> {
    u32::from_str_radix(text.trim().trim_start_matches("0x"), 16).ok()
}

/// The display cards under a `/sys/class/drm`-like folder: `cardN` entries
/// (not their connectors), each PCI device once.
pub fn drm_gpus(drm: &Path) -> Vec<Gpu> {
    let Ok(entries) = std::fs::read_dir(drm) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| {
            name.strip_prefix("card")
                .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        })
        .collect();
    names.sort_by_key(|name| name[4..].parse::<u32>().unwrap_or(u32::MAX));
    let mut gpus: Vec<Gpu> = Vec::new();
    for name in names {
        let device = drm.join(&name).join("device");
        let read = |file: &str| std::fs::read_to_string(device.join(file)).ok();
        let (Some(vendor), Some(id)) = (
            read("vendor").as_deref().and_then(hex),
            read("device").as_deref().and_then(hex),
        ) else {
            continue;
        };
        let pci = read("uevent").and_then(|uevent| {
            uevent
                .lines()
                .find_map(|line| line.strip_prefix("PCI_SLOT_NAME="))
                .map(normalise_pci)
        });
        if pci.is_some() && gpus.iter().any(|gpu| gpu.pci == pci) {
            continue;
        }
        let memory = read("mem_info_vram_total")
            .and_then(|text| text.trim().parse::<u64>().ok())
            .filter(|bytes| *bytes > 0);
        gpus.push(Gpu {
            name: format!("{} graphics (device {id:04x})", vendor_name(vendor)),
            vendor,
            device: id,
            memory,
            pci,
        });
    }
    gpus
}

/// Give cards the names and memory `nvidia-smi` reported, matched by PCI
/// address; a card it names that sysfs did not list is added.
pub fn merge_nvidia(gpus: &mut Vec<Gpu>, nvidia: Vec<(String, Option<u64>, String)>) {
    for (name, memory, pci) in nvidia {
        match gpus.iter_mut().find(|gpu| gpu.pci.as_deref() == Some(&pci)) {
            Some(gpu) => {
                gpu.name = name;
                gpu.memory = memory.or(gpu.memory);
            }
            None => gpus.push(Gpu {
                name,
                vendor: 0x10de,
                device: 0,
                memory,
                pci: Some(pci),
            }),
        }
    }
}

/// Give cards their graphics-driver names (`(vendor, device, name)`, as wgpu
/// lists adapters), where no better name is known yet.
pub fn merge_adapter_names(gpus: &mut [Gpu], adapters: &[(u32, u32, String)]) {
    for gpu in gpus.iter_mut() {
        let generic = gpu.name.ends_with(&format!("(device {:04x})", gpu.device));
        if !generic {
            continue;
        }
        if let Some((_, _, name)) = adapters
            .iter()
            .find(|(vendor, device, _)| *vendor == gpu.vendor && *device == gpu.device)
        {
            gpu.name = name.clone();
        }
    }
}

/// Run `nvidia-smi` for at most `limit`; nothing when it is missing, fails or
/// hangs.
fn nvidia_smi(program: &Path, limit: Duration) -> Vec<(String, Option<u64>, String)> {
    use std::process::{Command, Stdio};
    let mut command = Command::new(program);
    command
        .args([
            "--query-gpu=name,memory.total,pci.bus_id",
            "--format=csv,noheader,nounits",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let Ok((mut child, mut log)) = crate::run_log::spawn(&mut command) else {
        return Vec::new();
    };
    let deadline = std::time::Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Err(_) => return Vec::new(),
            Ok(None) if std::time::Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Vec::new();
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    let (mut out, mut errors) = (String::new(), Vec::new());
    if let Some(mut stdout) = child.stdout.take() {
        let _ = std::io::Read::read_to_string(&mut stdout, &mut out);
    }
    if let Some(mut stderr) = child.stderr.take() {
        let _ = std::io::Read::read_to_end(&mut stderr, &mut errors);
    }
    log.out(out.as_bytes());
    log.err(&errors);
    log.end(&status);
    if !status.success() {
        return Vec::new();
    }
    parse_nvidia_smi(&out)
}

/// Look at this computer. Takes up to a few seconds (`nvidia-smi`); call it
/// off the interface thread.
pub fn detect() -> Hardware {
    let (cpu_model, cores, processors) = std::fs::read_to_string("/proc/cpuinfo")
        .map(|text| parse_cpuinfo(&text))
        .unwrap_or((None, None, 0));
    let threads = std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(processors.max(1));
    let (memory_total, memory_available) = std::fs::read_to_string("/proc/meminfo")
        .map(|text| parse_meminfo(&text))
        .unwrap_or((None, None));
    let mut gpus = drm_gpus(Path::new("/sys/class/drm"));
    merge_nvidia(
        &mut gpus,
        nvidia_smi(Path::new("nvidia-smi"), Duration::from_secs(5)),
    );
    Hardware {
        cpu_model,
        // A process limited to fewer threads than the machine has cannot use
        // every core either.
        cores: cores.map(|cores| cores.min(threads.max(1))),
        threads,
        memory_total,
        memory_available,
        gpus,
    }
}

/// Bytes as "62.8 GB" (decimal, as operating systems show memory).
pub fn format_bytes(bytes: u64) -> String {
    let gb = bytes as f64 / 1e9;
    if gb >= 1.0 {
        format!("{gb:.1} GB")
    } else {
        format!("{:.0} MB", bytes as f64 / 1e6)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cores_field_is_clamped_between_one_and_the_ceiling() {
        assert_eq!(solver_cores_limit(32, 15, 256), 32);
        assert_eq!(
            solver_cores_limit(8, 12, 256),
            12,
            "a larger choice stays reachable"
        );
        assert_eq!(solver_cores_limit(0, 0, 256), 1, "never below one");
        assert_eq!(
            solver_cores_limit(512, 4, 256),
            256,
            "never above the ceiling"
        );
        assert_eq!(solver_cores_limit(4, 4, 0), 1);
        let hw = |cores, threads| Hardware {
            cores,
            threads,
            ..Default::default()
        };
        assert_eq!(hw(Some(16), 32).max_solver_cores(), 32);
        assert_eq!(hw(Some(8), 4).max_solver_cores(), 8);
        assert_eq!(hw(None, 0).max_solver_cores(), 1);
    }

    #[test]
    fn huge_memory_sizes_do_not_overflow() {
        let text = format!("MemTotal: {} kB\nMemAvailable: 1 kB\n", u64::MAX / 2);
        assert_eq!(parse_meminfo(&text), (None, Some(1024)));
        let smi = format!("Big GPU, {}, 00000000:01:00.0\n", u64::MAX / 2);
        assert_eq!(parse_nvidia_smi(&smi)[0].1, None);
    }

    const CPUINFO: &str = "processor\t: 0\nmodel name\t: Example 8-Core Processor\nphysical id\t: 0\ncore id\t\t: 0\n\nprocessor\t: 1\nmodel name\t: Example 8-Core Processor\nphysical id\t: 0\ncore id\t\t: 0\n\nprocessor\t: 2\nmodel name\t: Example 8-Core Processor\nphysical id\t: 0\ncore id\t\t: 1\n\nprocessor\t: 3\nphysical id\t: 1\ncore id\t\t: 1\n";

    #[test]
    fn cpuinfo_counts_physical_cores_and_threads() {
        let (model, cores, threads) = parse_cpuinfo(CPUINFO);
        assert_eq!(model.as_deref(), Some("Example 8-Core Processor"));
        // (0,0) twice is one core with two threads; (1,1) is another package.
        assert_eq!(cores, Some(3));
        assert_eq!(threads, 4);
        // Without core ids (some ARM kernels) the core count is unknown.
        let (model, cores, threads) =
            parse_cpuinfo("processor : 0\nModel : Board\n\nprocessor : 1\n");
        assert_eq!((model.as_deref(), cores, threads), (Some("Board"), None, 2));
    }

    #[test]
    fn meminfo_reads_total_and_available_in_bytes() {
        let text = "MemTotal:       16384 kB\nMemFree:  10 kB\nMemAvailable:    8192 kB\n";
        assert_eq!(parse_meminfo(text), (Some(16384 * 1024), Some(8192 * 1024)));
        assert_eq!(parse_meminfo("nothing"), (None, None));
    }

    #[test]
    fn solver_cores_leave_one_core_free() {
        assert_eq!(recommended_cores(Some(16), 32), 15);
        assert_eq!(recommended_cores(Some(2), 4), 2);
        assert_eq!(recommended_cores(Some(1), 1), 1);
        assert_eq!(recommended_cores(None, 8), 7);
        assert_eq!(recommended_cores(None, 0), 1);
        // The count a solve autosizes to is this computer's (#289); whatever
        // the computer has, it is never fewer than one rank.
        assert!(auto_solver_cores() >= 1);
        let hw = Hardware {
            cores: Some(4),
            threads: 8,
            ..Default::default()
        };
        assert_eq!(
            (hw.recommended_solver_cores(), hw.max_solver_cores()),
            (3, 8)
        );
    }

    /// #290: the auto rank count respects the domain size as well as the
    /// hardware — it is the smaller of the two, never below one, and falls
    /// back to the hardware default when the cell count is unknown.
    #[test]
    fn auto_ranks_cap_by_domain_size_and_hardware() {
        // A mesh too small to split efficiently: the size cap wins.
        assert_eq!(auto_ranks_for(7, Some(21_056)), 2);
        // Below one floor's worth of cells: serial, never zero.
        assert_eq!(auto_ranks_for(7, Some(5_000)), 1);
        // A mesh large enough for every hardware rank: hardware wins.
        assert_eq!(auto_ranks_for(7, Some(10_000_000)), 7);
        // The cap is exactly cells / floor, floored at one.
        assert_eq!(auto_ranks_for(100, Some(35_000)), 3);
        // An unknown — or degenerate zero — cell count means "no usable
        // mesh": the hardware default stands rather than a guess.
        assert_eq!(auto_ranks_for(7, None), 7);
        assert_eq!(auto_ranks_for(7, Some(0)), 7);
        // Hardware is never exceeded, and the result is never below one.
        assert_eq!(auto_ranks_for(0, Some(1_000_000)), 1);
    }

    /// #290: the cell count is read from the mesh header note OpenFOAM writes.
    #[test]
    fn n_cells_note_is_parsed_from_the_mesh_header() {
        let header = "FoamFile\n{\n    note \"nPoints:26471  nCells:21056  nFaces:68488\";\n}\n";
        assert_eq!(parse_n_cells_note(header), Some(21_056));
        // A header without the note yields no count (caller falls back).
        assert_eq!(parse_n_cells_note("FoamFile\n{\n}\n"), None);
        // A malformed note yields no count rather than a wrong one.
        assert_eq!(parse_n_cells_note("nCells:abc"), None);
    }

    /// #290: a meshed case reports its cell count from disk; an unmeshed one
    /// reports none, so the auto rule falls back to the hardware default.
    #[test]
    fn case_cell_count_reads_a_meshed_case_and_none_otherwise() {
        let dir = crate::test_dirs::tempdir().unwrap();
        // Unmeshed: no polyMesh at all.
        assert_eq!(case_cell_count(dir.path()), None);
        // Meshed: the owner header carries the note.
        let mesh = dir.path().join("constant").join("polyMesh");
        std::fs::create_dir_all(&mesh).unwrap();
        std::fs::write(
            mesh.join("owner"),
            "FoamFile\n{\n    note \"nCells:1234\";\n}\n",
        )
        .unwrap();
        assert_eq!(case_cell_count(dir.path()), Some(1234));
    }

    /// The query and what it answered, or why it failed, are in the log (#251).
    #[test]
    fn the_gpu_query_is_logged() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let tool = dir.path().join("nvidia-smi");
        for (script, cards, texts) in [
            (
                "echo 'Example, 1024, 0000:02:00.0'",
                1,
                ["Example, 1024, 0000:02:00.0", "Ended: exit status 0"],
            ),
            (
                "echo 'no driver' >&2; exit 9",
                0,
                ["no driver", "Ended: exit status 9"],
            ),
        ] {
            crate::test_scripts::write(&tool, format!("#!/bin/sh\n{script}\n"));
            let log = crate::run_log::Log::default();
            let found =
                crate::run_log::scope_sync(&log, || nvidia_smi(&tool, Duration::from_secs(10)));
            assert_eq!(found.len(), cards);
            log.read(|lines, _| {
                for text in texts {
                    let text = format!("[nvidia-smi] {text}");
                    assert!(lines.iter().any(|l| l.contains(&text)), "{text}: {lines:?}");
                }
            });
        }
    }
    #[test]
    fn drm_cards_are_listed_once_with_memory_and_named_by_nvidia_smi() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let card = |name: &str, vendor: &str, device: &str, slot: &str, vram: Option<&str>| {
            let dir = root.path().join(name).join("device");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("vendor"), vendor).unwrap();
            std::fs::write(dir.join("device"), device).unwrap();
            std::fs::write(
                dir.join("uevent"),
                format!("DRIVER=x\nPCI_SLOT_NAME={slot}\n"),
            )
            .unwrap();
            if let Some(vram) = vram {
                std::fs::write(dir.join("mem_info_vram_total"), vram).unwrap();
            }
        };
        card(
            "card1",
            "0x1002\n",
            "0x13c0\n",
            "0000:7c:00.0",
            Some("2147483648\n"),
        );
        card("card2", "0x10de\n", "0x2bb4\n", "0000:01:00.0", None);
        // A connector and a second node of the same device are not cards.
        std::fs::create_dir_all(root.path().join("card1-DP-1"))?;
        card("card10", "0x1002\n", "0x13c0\n", "0000:7c:00.0", None);
        let mut gpus = drm_gpus(root.path());
        assert_eq!(gpus.len(), 2);
        assert_eq!(gpus[0].name, "AMD graphics (device 13c0)");
        assert_eq!(gpus[0].memory, Some(2147483648));
        let nvidia = parse_nvidia_smi("Example RTX 9000, 73415, 00000000:01:00.0\n");
        assert_eq!(nvidia[0].2, "0000:01:00.0");
        merge_nvidia(&mut gpus, nvidia);
        assert_eq!(gpus[1].name, "Example RTX 9000");
        assert_eq!(gpus[1].memory, Some(73415 * 1024 * 1024));
        merge_adapter_names(
            &mut gpus,
            &[(0x1002, 0x13c0, "AMD Radeon Graphics (RADV)".into())],
        );
        assert_eq!(gpus[0].name, "AMD Radeon Graphics (RADV)");
        assert!(drm_gpus(&root.path().join("absent")).is_empty());
        Ok(())
    }

    #[test]
    fn nvidia_names_with_commas_keep_them() {
        let parsed = parse_nvidia_smi("Card, with comma, 1024, 0000:02:00.0\n\n");
        assert_eq!(
            parsed,
            [(
                "Card, with comma".into(),
                Some(1 << 30),
                "0000:02:00.0".into()
            )]
        );
    }

    #[test]
    fn detection_on_this_computer_finds_threads() {
        let hw = detect();
        assert!(hw.threads >= 1);
        assert!(hw.max_solver_cores() >= hw.recommended_solver_cores());
    }

    #[test]
    fn bytes_read_like_the_operating_system_shows_them() {
        assert_eq!(format_bytes(64_000_000_000), "64.0 GB");
        assert_eq!(format_bytes(512_000_000), "512 MB");
    }
}
