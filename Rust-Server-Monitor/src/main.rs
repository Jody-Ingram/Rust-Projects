/*
Script   : main.rs
Version  : 1.0
Date     : 12/18/2026
Author   : Jody Ingram
Notes    : Main entry point for Rust Server Monitor. Handles application initialization, process ranking, user input, monitoring intervals and CPU and memory peak detection.
*/

#![windows_subsystem = "windows"]
mod report;
mod sensors;
mod session;
mod view;
mod window;
use sensors::{Row, Sample, Sampler};
use session::Session;
use std::{path::PathBuf, sync::Arc};

// A snapshot is shared between views. Only three complete process lists
// survive, even if the monitor is left running for several days.
#[derive(Default)]
struct App {
    sampler: Sampler,
    cpu: Session,
    ram: Session,
    frames: [Option<Arc<Sample>>; 3],
    tab: usize,
    sort: usize,
    offset: usize,
    paused: bool,
    message: String,
    error: String,
    folder: Option<PathBuf>,
    host: String,
}
const MODES: [&str; 3] = ["Latest", "CPU peak", "RAM peak"];
const PAGE: usize = 11;
fn ranked(f: &Sample, sort: usize) -> Vec<&Row> {
    let mut v = f.rows.iter().collect::<Vec<_>>();
    v.sort_unstable_by(|a, b| {
        match sort {
            0 => b.cpu.unwrap_or(-1.).total_cmp(&a.cpu.unwrap_or(-1.)),
            1 => b.private_ws.cmp(&a.private_ws),
            2 => b.ws.cmp(&a.ws),
            _ => b.commit.cmp(&a.commit),
        }
        .then(a.pid.cmp(&b.pid))
    });
    v
}
impl App {
    fn new() -> Self {
        let mut a = Self {
            host: std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Local host".into()),
            ..Default::default()
        };
        a.tick();
        a
    }
    fn tick(&mut self) {
        if self.paused {
            return;
        }
        match self.sampler.read() {
            Ok(Some(s)) => {
                self.error.clear();
                self.record(s)
            }
            Ok(None) => self.error = "Measuring first interval...".into(),
            Err(e) => {
                self.error = e.to_string();
                self.sampler = Sampler::default()
            }
        }
    }
    fn record(&mut self, s: Sample) {
        let f = Arc::new(s);
        if self.cpu.count == 0 || f.cpu > self.cpu.peak {
            self.frames[1] = Some(f.clone())
        }
        if self.ram.count == 0 || f.ram() > self.ram.peak {
            self.frames[2] = Some(f.clone())
        }
        self.cpu.record(f.cpu);
        self.ram.record(f.ram());
        self.frames[0] = Some(f);
        self.scroll(0)
    }
    fn scroll(&mut self, delta: isize) {
        let len = self.frames[self.tab].as_ref().map_or(0, |f| f.rows.len());
        self.offset = self
            .offset
            .saturating_add_signed(delta)
            .min(len.saturating_sub(PAGE))
    }
    fn key(&mut self, k: usize) {
        match k {
            32 => {
                self.paused = !self.paused;
                if !self.paused {
                    self.sampler = Sampler::default();
                    self.tick()
                }
            }
            49..=51 => {
                self.tab = k - 49;
                self.sort = self.tab.saturating_sub(1);
                self.offset = 0
            }
            67 | 77 | 87 | 66 => {
                self.sort = match k {
                    67 => 0,
                    77 => 1,
                    87 => 2,
                    _ => 3,
                };
                self.offset = 0
            }
            38 => self.scroll(-1),
            40 => self.scroll(1),
            33 => self.scroll(-(PAGE as isize)),
            34 => self.scroll(PAGE as isize),
            36 => self.offset = 0,
            69 => match report::save(self, None) {
                Ok(p) => {
                    self.message = "Saved HTML + CSV   /   Open folder  [O]".into();
                    self.folder = Some(p)
                }
                Err(e) => self.message = format!("Export failed - {e}"),
            },
            79 => {
                if let Some(p) = &self.folder
                    && !window::open(p)
                {
                    self.message = format!("Saved in {}", p.display())
                }
            }
            _ => (),
        }
    }
    fn click(&mut self, x: i32, y: i32) {
        let key = match (x, y) {
            (721..=824, 14..=52) => 32,
            (834..=974, 14..=52) => 69,
            (20..=123, 215..=251) => 49,
            (124..=227, 215..=251) => 50,
            (228..=331, 215..=251) => 51,
            (364..=458, 258..=292) => 67,
            (459..=568, 258..=292) => 77,
            (569..=666, 258..=292) => 87,
            (667..=760, 258..=292) => 66,
            (860..=914, 605..=639) => 33,
            (915..=974, 605..=639) => 34,
            (20..=600, 605..=639) => 79,
            _ => return,
        };
        self.key(key)
    }
}
fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    if args.len() == 1 {
        window::run();
        return;
    }
    // Console-free timed mode works on servers without a desktop.
    if args.len() != 4 || args[1] != "--capture" {
        std::process::exit(2)
    }
    let seconds = args[2].to_string_lossy().parse::<u32>().unwrap_or(0);
    if !(1..=86400).contains(&seconds) {
        std::process::exit(2)
    }
    let mut a = App::new();
    for _ in 0..seconds {
        std::thread::sleep(std::time::Duration::from_secs(1));
        a.tick()
    }
    if a.cpu.count != seconds as u64 {
        std::process::exit(3)
    }
    if report::save(&a, Some(PathBuf::from(&args[3]))).is_err() {
        std::process::exit(4)
    }
}

#[cfg(test)]
fn example() -> App {
    let mut a = App {
        host: "WIN-APP-07".to_string(),
        ..Default::default()
    };
    for i in 0..60 {
        let load = if i == 43 {
            95.
        } else {
            (28 + (i * 13) % 19 + i / 2) as f64
        };
        let rows = [
            "sqlservr.exe",
            "w3wp.exe",
            "MsMpEng.exe",
            "svchost.exe",
            "System",
            "MonitoringHost.exe",
            "powershell.exe",
            "lsass.exe",
            "SearchIndexer.exe",
            "winlogon.exe",
            "svchost.exe",
            "rust-server-monitor.exe",
        ]
        .iter()
        .enumerate()
        .map(|(j, n)| Row {
            pid: if j == 4 { 4 } else { 1200 + j as u32 * 300 + i },
            name: n.to_string(),
            cpu: Some(load / [2., 5., 10., 15., 30., 40., 60., 80., 120., 200., 300., 500.][j]),
            private_ws: 1048576 * [3200, 6120, 380, 252, 0, 85, 73, 65, 50, 31, 23, 5][j],
            ws: 1048576 * (6800 - j as u64 * 600),
            commit: 1048576 * (7200 - j as u64 * 600),
            services: match j {
                0 => "MSSQLSERVER",
                2 => "WinDefend",
                3 => "wuauserv",
                10 => "EventLog",
                _ => "",
            }
            .into(),
            ..Default::default()
        })
        .collect();
        a.record(Sample {
            cpu: load,
            cores: 8,
            rows,
            mapped: true,
            time: format!("2026-12-18 15:32:{i:02}.000Z"),
            interval: 1.,
            used: if i == 12 { 15.8 } else { 11. + i as f64 / 20. },
            total: 16.,
        })
    }
    a
}
#[test]
fn separate_peak_tables() {
    let mut a = example();
    assert_eq!(a.frames[1].as_ref().unwrap().rows[0].pid, 1243);
    assert_eq!(a.frames[2].as_ref().unwrap().rows[0].pid, 1212);
    a.click(260, 225);
    assert_eq!(
        ranked(a.frames[a.tab].as_ref().unwrap(), a.sort)[0].name,
        "w3wp.exe"
    );
    a.click(400, 272);
    assert_eq!(
        ranked(a.frames[a.tab].as_ref().unwrap(), a.sort)[0].name,
        "sqlservr.exe"
    );
}
