/*
Script   : sensors.rs
Version  : 1.0
Date     : 12/18/2026
Author   : Jody Ingram
Notes    : Collects system and process-level CPU and memory utilization using native Windows APIs. Retrieves process information, processor counts and associated Windows services.
*/

// Turns counters into a snapshot of the last interval.
use crate::session::busy;
use std::{collections::HashMap, io};

// repr(C) keeps fields in the order expected by the Windows API.
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Times {
    idle: i64,
    kernel: i64,
    user: i64,
    dpc: i64,
    interrupt: i64,
    interrupts: u32,
}
#[repr(C)]
#[derive(Default)]
struct Memory {
    length: u32,
    load: u32,
    total: u64,
    available: u64,
    other: [u64; 5],
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQuerySystemInformation(class: u32, data: *mut u8, bytes: u32, written: *mut u32) -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalMemoryStatusEx(data: *mut Memory) -> i32;
}

fn counters() -> io::Result<Vec<Times>> {
    let mut values = vec![Times::default(); 256];
    let mut bytes = 0;
    // SAFETY: class 8 returns an array of processor performance records.
    // Both buffers stay alive during the synchronous call. Length is in bytes.
    let status = unsafe {
        NtQuerySystemInformation(
            8,
            values.as_mut_ptr().cast(),
            size_of_val(values.as_slice()) as u32,
            &mut bytes,
        )
    };
    if status < 0 || bytes == 0 || !(bytes as usize).is_multiple_of(size_of::<Times>()) {
        return Err(io::Error::other(format!(
            "CPU counters unavailable ({status:X})"
        )));
    }
    values.truncate(bytes as usize / size_of::<Times>());
    Ok(values)
}

#[derive(Default)]
pub struct Sampler {
    previous: Vec<Times>,
    ticks: HashMap<(u32, u64), u64>,
    buffer: Vec<u64>,
}

pub struct Sample {
    pub cpu: f64,
    pub cores: usize,
    pub rows: Vec<Row>,
    pub mapped: bool,
    pub time: String,
    pub interval: f64,
    pub used: f64,
    pub total: f64,
}

impl Sampler {
    pub fn read(&mut self) -> io::Result<Option<Sample>> {
        // Propagates a Windows error / sample failure.
        let now = counters()?;
        let old = std::mem::replace(&mut self.previous, now);
        if self.previous.len() != unsafe { GetActiveProcessorCount(0xffff) } as usize {
            return Err(io::Error::other("Incomplete CPU group coverage"));
        }
        if old.len() != self.previous.len() {
            self.processes(1.)?;
            return Ok(None);
        }
        let (mut idle, mut kernel, mut user) = (0, 0, 0);
        for (a, b) in old.iter().zip(&self.previous) {
            idle += b.idle - a.idle;
            kernel += b.kernel - a.kernel;
            user += b.user - a.user;
        }
        let Some(cpu) = busy(idle, kernel, user) else {
            return Ok(None);
        };
        let capacity = (kernel + user) as f64;
        let (rows, mapped) = self.processes(capacity)?;
        let mut mem = Memory {
            length: size_of::<Memory>() as u32,
            ..Default::default()
        };
        // mem is a writable MEMORYSTATUSEX with the required length.
        if unsafe { GlobalMemoryStatusEx(&mut mem) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let gib = 1024_f64.powi(3);
        Ok(Some(Sample {
            cpu,
            cores: old.len(),
            rows,
            mapped,
            time: timestamp(),
            interval: capacity / 1e7 / old.len() as f64,
            used: (mem.total - mem.available) as f64 / gib,
            total: mem.total as f64 / gib,
        }))
    }
}
#[cfg(not(target_arch = "x86_64"))]
compile_error!("Build for Windows x64");
#[derive(Default, Debug)]
pub struct Row {
    pub pid: u32,
    pub parent: u32,
    pub session: u32,
    pub name: String,
    pub services: String,
    pub cpu: Option<f64>,
    pub ws: u64,
    pub private_ws: u64,
    pub commit: u64,
}
impl Sample {
    pub fn ram(&self) -> f64 {
        100. * self.used / self.total
    }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemTime(t: *mut [u16; 8]);
    fn GetActiveProcessorCount(group: u16) -> u32;
}
pub fn timestamp() -> String {
    let mut t = [0; 8];
    // SYSTEMTIME contains eight WORDs, in UTC.
    unsafe { GetSystemTime(&mut t) }
    let [y, m, _, d, h, min, s, ms] = t;
    format!("{y:04}-{m:02}-{d:02} {h:02}:{min:02}:{s:02}.{ms:03}Z")
}

// Both Windows APIs return strings inside the provided allocation. Validate
// their range before decoding, so no OS pointers outlive a snapshot.
fn string(buf: &[u8], ptr: usize, len: usize) -> Option<String> {
    let start = ptr.checked_sub(buf.as_ptr() as usize)?;
    let bytes = buf.get(start..)?;
    let units = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .take(len)
        .map(|p| u16::from_le_bytes([p[0], p[1]]))
        .take_while(|&u| u != 0)
        .collect::<Vec<_>>();
    Some(String::from_utf16_lossy(&units))
}
fn bytes(buf: &[u64]) -> &[u8] {
    // All bytes initialized, read-only borrow tied to the backing storage.
    unsafe { std::slice::from_raw_parts(buf.as_ptr().cast(), size_of_val(buf)) }
}
fn number(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(b[i..i + 8].try_into().unwrap())
}
fn usage(old: Option<&u64>, ticks: u64, capacity: f64) -> Option<f64> {
    let elapsed = ticks.checked_sub(*old?)?;
    Some((100. * elapsed as f64 / capacity).min(100.))
}
impl Sampler {
    fn processes(&mut self, capacity: f64) -> io::Result<(Vec<Row>, bool)> {
        let mut needed = 0;
        if self.buffer.is_empty() {
            self.buffer.resize(131072, 0)
        }
        loop {
            // SystemProcessInformation (5) reads all sessions without opening each PID.
            let status = unsafe {
                NtQuerySystemInformation(
                    5,
                    self.buffer.as_mut_ptr().cast(),
                    (self.buffer.len() * 8) as u32,
                    &mut needed,
                )
            };
            if status as u32 == 0xc0000004 && self.buffer.len() < 8 * 1024 * 1024 {
                self.buffer.resize(
                    (self.buffer.len() * 2)
                        .max(needed as usize / 8 + 8192)
                        .min(8 * 1024 * 1024),
                    0,
                );
                continue;
            }
            if status < 0 {
                return Err(io::Error::other(format!("Process query failed {status:X}")));
            }
            break;
        }
        let raw = bytes(&self.buffer);
        let bad = || io::Error::other("Unexpected Windows process record");
        let raw = raw.get(..needed as usize).ok_or_else(bad)?;
        let mut b = raw;
        let mut current = HashMap::new();
        let mut rows = vec![];
        loop {
            // x64 SYSTEM_PROCESS_INFORMATION header. Skip PID 0 (idle time).
            if b.len() < 208 {
                return Err(bad());
            }
            let next = number(b, 0) as u32 as usize;
            let pid = number(b, 80) as u32;
            if pid != 0 {
                let key = (pid, number(b, 32)); // Creation time guards against PID reuse.
                let ticks = number(b, 40).saturating_add(number(b, 48));
                let cpu = usage(self.ticks.get(&key), ticks, capacity);
                current.insert(key, ticks);
                let name = string(
                    raw,
                    number(b, 64) as usize,
                    number(b, 56) as u16 as usize / 2,
                )
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| format!("PID {pid}"));
                rows.push(Row {
                    pid,
                    parent: number(b, 88) as u32,
                    session: (number(b, 96) >> 32) as u32,
                    name,
                    services: String::new(),
                    cpu,
                    ws: number(b, 144),
                    private_ws: number(b, 8),
                    commit: number(b, 200),
                });
            }
            if next == 0 {
                break;
            }
            if next < 208 {
                return Err(bad());
            }
            b = b.get(next..).ok_or_else(bad)?;
        }
        self.ticks = current;
        let map = services();
        if let Some(mut names) = map {
            for r in &mut rows {
                r.services = names.remove(&r.pid).unwrap_or_default()
            }
            Ok((rows, true))
        } else {
            Ok((rows, false))
        }
    }
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn OpenSCManagerW(machine: usize, db: usize, access: u32) -> isize;
    fn EnumServicesStatusExW(
        handle: isize,
        level: u32,
        kind: u32,
        state: u32,
        buf: *mut u8,
        size: u32,
        needed: *mut u32,
        count: *mut u32,
        resume: *mut u32,
        group: usize,
    ) -> i32;
    fn CloseServiceHandle(handle: isize) -> i32;
}
fn services() -> Option<HashMap<u32, String>> {
    let mut data = vec![0u64; 32768];
    let (mut needed, mut count) = (0, 0);
    // Local manager, enumeration only. A shared service host has one resource bill.
    unsafe {
        let h = OpenSCManagerW(0, 0, 4);
        if h == 0 {
            return None;
        }
        let ok = EnumServicesStatusExW(
            h,
            0,
            0x30,
            1,
            data.as_mut_ptr().cast(),
            262144,
            &mut needed,
            &mut count,
            std::ptr::null_mut(),
            0,
        );
        CloseServiceHandle(h);
        if ok == 0 {
            return None;
        }
    }
    let b = bytes(&data);
    let mut map = HashMap::<u32, String>::new();
    for record in b.as_chunks::<56>().0.iter().take(count as usize) {
        let pid = (number(record, 40) >> 32) as u32;
        if pid == 0 {
            continue;
        }
        let name = string(b, number(record, 0) as usize, 256)?;
        let entry = map.entry(pid).or_default();
        if !entry.is_empty() {
            entry.push_str(", ")
        }
        entry.push_str(&name);
    }
    Some(map)
}

#[test]
fn cpu_uses_machine_capacity() {
    assert_eq!(usage(Some(&10), 20, 80.), Some(12.5));
    assert_eq!(usage(None, 30, 80.), None);
    assert_eq!(usage(Some(&100), 30, 80.), None);
}
