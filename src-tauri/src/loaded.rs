// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Which models are in memory right now and what each one uses: this app's Model Standby
//! (Tela), the local AI brain (llama-swap) and other programs holding GPU memory. VRAM is read
//! per process from Windows' GPU performance counters, RAM from the process working set.

use crate::desktop::Desktop;
use ingod_contracts::{LoadedModel, RuntimeStatus};
use std::{collections::HashMap, time::Duration};

/// A process holding GPU memory.
#[derive(Clone, Debug, PartialEq)]
pub struct GpuProcess {
    pub pid: u32,
    pub parent: u32,
    pub name: String,
    pub vram_mib: u64,
    pub ram_mib: u64,
}

/// Desktop programs that always hold some VRAM; they are not models.
const DESKTOP: [&str; 16] = [
    "dwm.exe", "explorer.exe", "csrss.exe", "nvidia overlay.exe", "nvcontainer.exe",
    "msedgewebview2.exe", "msedge.exe", "chrome.exe", "firefox.exe", "shellhost.exe",
    "searchhost.exe", "startmenuexperiencehost.exe", "windowsterminal.exe", "code.exe",
    "ingodvdo.exe", "textinputhost.exe",
];
/// Below this a process is not holding a model.
const MIN_VRAM_MIB: u64 = 768;

fn mib(bytes: u64) -> u64 {
    bytes / 1_048_576
}

/// Model names from the local brain service (llama-swap), with their state.
fn brain_models() -> Vec<(String, String)> {
    let Ok(client) = reqwest::blocking::Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_millis(200))
        .timeout(Duration::from_millis(400))
        .build()
    else {
        return Vec::new();
    };
    let Ok(reply) = client.get("http://127.0.0.1:1234/running").send() else {
        return Vec::new();
    };
    let Ok(body) = reply.json::<serde_json::Value>() else {
        return Vec::new();
    };
    body["running"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let name = m["model"].as_str()?;
            // llama-swap's own GPU guard is not a model.
            (!name.eq_ignore_ascii_case("gpu-hold")).then(|| {
                (name.to_owned(), m["state"].as_str().unwrap_or("").to_owned())
            })
        })
        .collect()
}

/// Every pid below `root` in the process tree.
fn descendants(processes: &[GpuProcess], tree: &HashMap<u32, u32>, root: u32) -> Vec<u32> {
    let mut found = Vec::new();
    for &pid in tree.keys() {
        let mut at = pid;
        for _ in 0..16 {
            let Some(&parent) = tree.get(&at) else { break };
            if parent == root {
                found.push(pid);
                break;
            }
            if parent == 0 || parent == at {
                break;
            }
            at = parent;
        }
    }
    found.retain(|pid| processes.iter().any(|p| p.pid == *pid) || tree.contains_key(pid));
    found
}

/// Put names and numbers on what is in memory now.
pub fn loaded(desktop: &Desktop, status: &RuntimeStatus) -> Vec<LoadedModel> {
    let (processes, tree) = gpu_processes();
    let mine = descendants(&processes, &tree, std::process::id());
    let gpu = status
        .devices
        .iter()
        .find(|d| d.enabled)
        .or(status.devices.first())
        .map(|d| d.name.replace("NVIDIA GeForce ", ""));
    let tela: Vec<&GpuProcess> = processes
        .iter()
        .filter(|p| p.name.eq_ignore_ascii_case("tela.exe") && mine.contains(&p.pid))
        .collect();
    let mut models = Vec::new();
    for (index, standby) in status.standby_models.iter().enumerate() {
        // One standby server per GPU: match them in order; otherwise show the total on the first.
        let measured = if tela.len() == status.standby_models.len() {
            tela.get(index).map(|p| (p.vram_mib, p.ram_mib))
        } else if index == 0 && !tela.is_empty() {
            Some(tela.iter().fold((0, 0), |(v, r), p| (v + p.vram_mib, r + p.ram_mib)))
        } else {
            None
        };
        let leaf = |path: &str| {
            path.rsplit(['/', '\\'])
                .next()
                .unwrap_or(path)
                .trim_end_matches(".safetensors")
                .to_owned()
        };
        let device = status
            .devices
            .iter()
            .find(|d| d.uuid == standby.gpu)
            .map(|d| d.name.replace("NVIDIA GeForce ", ""));
        models.push(LoadedModel {
            name: leaf(&standby.checkpoint),
            source: "tela".into(),
            detail: standby
                .encoder
                .as_deref()
                .map(|e| format!("Text encoder · {}", leaf(e)))
                .unwrap_or_default(),
            gpu: device.or(gpu.clone()),
            vram_mib: measured.map(|m| m.0),
            ram_mib: measured.map(|m| m.1),
            busy: standby.busy,
        });
    }
    let mut others: Vec<&GpuProcess> = processes
        .iter()
        .filter(|p| p.vram_mib >= MIN_VRAM_MIB)
        .filter(|p| !DESKTOP.contains(&p.name.to_ascii_lowercase().as_str()))
        .filter(|p| !(p.name.eq_ignore_ascii_case("tela.exe") && mine.contains(&p.pid)))
        .collect();
    others.sort_by_key(|p| std::cmp::Reverse(p.vram_mib));
    let brains = brain_models();
    // A brain process: llama.cpp, basalt or the llama-swap launcher's children.
    let brain_process = |p: &GpuProcess| {
        let name = p.name.to_ascii_lowercase();
        name.contains("llama") || name.contains("basalt")
    };
    let brain_procs: Vec<&&GpuProcess> = others.iter().filter(|p| brain_process(p)).collect();
    for (index, (name, state)) in brains.iter().enumerate() {
        let measured = (brains.len() == brain_procs.len())
            .then(|| brain_procs.get(index).map(|p| (p.vram_mib, p.ram_mib)))
            .flatten();
        models.push(LoadedModel {
            name: name.clone(),
            source: "brain".into(),
            detail: format!("llama-swap · {state}"),
            gpu: gpu.clone(),
            vram_mib: measured.map(|m| m.0),
            ram_mib: measured.map(|m| m.1),
            busy: state != "ready",
        });
    }
    let attached = brains.len() == brain_procs.len();
    for process in others {
        if attached && brain_process(process) {
            continue;
        }
        models.push(LoadedModel {
            name: process.name.trim_end_matches(".exe").to_owned(),
            source: "process".into(),
            detail: format!("PID {}", process.pid),
            gpu: gpu.clone(),
            vram_mib: Some(process.vram_mib),
            ram_mib: Some(process.ram_mib),
            busy: false,
        });
    }
    let _ = desktop;
    models
}

/// Processes holding GPU memory, and the whole parent tree (pid → parent pid).
#[cfg(windows)]
pub fn gpu_processes() -> (Vec<GpuProcess>, HashMap<u32, u32>) {
    let vram = vram_by_pid();
    let mut tree = HashMap::new();
    let mut names = HashMap::new();
    for (pid, parent, name) in process_list() {
        tree.insert(pid, parent);
        names.insert(pid, name);
    }
    let processes = vram
        .into_iter()
        .filter(|&(_, bytes)| bytes > 0)
        .map(|(pid, bytes)| GpuProcess {
            pid,
            parent: tree.get(&pid).copied().unwrap_or(0),
            name: names.get(&pid).cloned().unwrap_or_else(|| format!("pid {pid}")),
            vram_mib: mib(bytes),
            ram_mib: working_set(pid).map_or(0, mib),
        })
        .collect();
    (processes, tree)
}

#[cfg(not(windows))]
pub fn gpu_processes() -> (Vec<GpuProcess>, HashMap<u32, u32>) {
    (Vec::new(), HashMap::new())
}

/// Dedicated GPU memory per process from the "GPU Process Memory" counters.
#[cfg(windows)]
fn vram_by_pid() -> HashMap<u32, u64> {
    use windows_sys::Win32::System::Performance::*;
    let mut sums = HashMap::new();
    let path: Vec<u16> = "\\GPU Process Memory(*)\\Dedicated Usage\0".encode_utf16().collect();
    let mut query: PDH_HQUERY = std::ptr::null_mut();
    // Every PDH call writes only into the handles and buffer given here.
    unsafe {
        if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 {
            return sums;
        }
        let mut counter: PDH_HCOUNTER = std::ptr::null_mut();
        if PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) == 0
            && PdhCollectQueryData(query) == 0
        {
            let mut size = 0u32;
            let mut count = 0u32;
            let first = PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_LARGE,
                &mut size,
                &mut count,
                std::ptr::null_mut(),
            );
            if first == PDH_MORE_DATA && size > 0 {
                let item = std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
                let mut buffer: Vec<PDH_FMT_COUNTERVALUE_ITEM_W> =
                    vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); (size as usize).div_ceil(item) + 1];
                if PdhGetFormattedCounterArrayW(
                    counter,
                    PDH_FMT_LARGE,
                    &mut size,
                    &mut count,
                    buffer.as_mut_ptr(),
                ) == 0
                {
                    for entry in buffer.iter().take(count as usize) {
                        let name = wide_text(entry.szName);
                        let Some(pid) = name
                            .strip_prefix("pid_")
                            .and_then(|rest| rest.split('_').next())
                            .and_then(|pid| pid.parse::<u32>().ok())
                        else {
                            continue;
                        };
                        let value = entry.FmtValue.Anonymous.largeValue.max(0) as u64;
                        *sums.entry(pid).or_insert(0) += value;
                    }
                }
            }
        }
        PdhCloseQuery(query);
    }
    sums
}

#[cfg(windows)]
fn wide_text(text: *const u16) -> String {
    if text.is_null() {
        return String::new();
    }
    // PDH hands back NUL-terminated names inside the buffer it filled.
    unsafe {
        let mut length = 0;
        while *text.add(length) != 0 && length < 1024 {
            length += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(text, length))
    }
}

/// (pid, parent pid, exe name) for every process.
#[cfg(windows)]
fn process_list() -> Vec<(u32, u32, String)> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        System::Diagnostics::ToolHelp::*,
    };
    let mut list = Vec::new();
    // The snapshot handle is closed below; the entry is sized as the API requires.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return list;
        }
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..std::mem::zeroed()
        };
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more {
            let end = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            list.push((
                entry.th32ProcessID,
                entry.th32ParentProcessID,
                String::from_utf16_lossy(&entry.szExeFile[..end]),
            ));
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    list
}

/// A process's working set in bytes.
#[cfg(windows)]
fn working_set(pid: u32) -> Option<u64> {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::{
            ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
            Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
    };
    // The handle is closed before returning; the counters struct is sized for the call.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut counters = PROCESS_MEMORY_COUNTERS {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        let ok = K32GetProcessMemoryInfo(handle, &mut counters, counters.cb) != 0;
        CloseHandle(handle);
        ok.then_some(counters.WorkingSetSize as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grandchild_is_a_descendant() {
        let tree = HashMap::from([(10, 1), (20, 10), (30, 20), (40, 2)]);
        let mut found = descendants(&[], &tree, 10);
        found.sort();
        assert_eq!(found, vec![20, 30]);
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "reads this PC's GPU counters"]
    fn this_pc_lists_gpu_processes() {
        let (processes, tree) = gpu_processes();
        assert!(!tree.is_empty());
        for p in processes.iter().filter(|p| p.vram_mib > 100) {
            println!("{} {} vram {} MiB ram {} MiB", p.pid, p.name, p.vram_mib, p.ram_mib);
        }
    }
}
