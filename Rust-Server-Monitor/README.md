# Rust Server Monitor v1.0

Portable Windows x64 process monitor derived from Rust PC Monitor. Launch Rust Server Monitor.exe on the VM. No installation, Rust runtime, network connection, service installation or automatic elevation required. The executable is unsigned. Follow your software approval process before production use.

![Rust Server Monitor](images/preview.png)

![Rust App Usage](images/resourceusage.png)

## Find a spike

1. Start before the incident. The first second establishes CPU baselines. Charts show the latest 60 samples. A 1-second timer is approximate.
2. Select CPU peak or RAM peak to see the full process list from the highest observed machine-wide reading of each kind since launch. Ties keep the earliest observation. The cards above always show the latest reading. Pause to freeze the current views. Resume starts with a fresh CPU baseline.
3. Click CPU %, Private RAM, Total WS or Commit to rank descending. Scroll or use Prev and Next. Export report writes all three snapshots into a new folder under %USERPROFILE%\Rust Server Reports. Click the saved message or press O to open it. Export before closing. Restarting clears peaks.
4. Open summary.html locally for the top ten positive readings per resource per snapshot. processes.csv contains every observed non-idle PID in each of those three snapshots including parent PID, Windows session, service names, and both ranks. A PID can appear in all three. Do not sum across snapshots. Times are UTC. Treat hostnames, service names and process data as internal.

Keys: 1/2/3 latest, CPU peak and RAM peak. C/M/W/B sort CPU, private RAM, total working set and private commit. Space pauses. E exports. Home, arrows and Page Up/Down navigate. Esc exits.

## Timed capture from PowerShell

From the extracted folder run the following for 60 samples. The output directory is relative to the working directory.

```powershell
$p = Start-Process -FilePath '.\Rust Server Monitor.exe' -ArgumentList '--capture 60 .\Reports' -Wait -PassThru
$p.ExitCode
```

Exit codes are 0 success, 2 invalid arguments (1 to 86400 samples), 3 incomplete capture and 4 export failure. The dashboard requires a graphical desktop. Test timed mode on the target OS before relying on unattended use.

## Interpret the numbers

- CPU uses the process user and kernel time delta divided by total logical CPU time across the machine. One busy thread on 20 logical CPUs is roughly 5%. New PIDs have blank CPU until a second observation. Creation time prevents PID reuse from merging counters. Frequency-adjusted Task Manager readings may differ.
- Private RAM is the nonshared resident working set. Total WS includes shared pages and can double count across processes. Commit is private committed virtual memory and need not be resident. System RAM is total physical memory minus available. Cache, kernel pools, drivers, shared pages and other allocations mean the columns will not reconcile to overall RAM. This tool does not attribute every kernel allocation.
- Windows system process enumeration includes visible background and session 0 processes without requiring windows. It cannot reveal concealed processes, bypass restrictions, identify dormant hidden Task Scheduler jobs, or guarantee capture of short tasks between observations. A restricted environment can expose machine totals but only a subset of processes. The missing PID 4 warning is a heuristic. Service enumeration can be denied or filtered. A blank service cell does not prove a process hosts no services. Shared svchost.exe usage cannot be divided among hosted services.
- This is a local sampler, not a historical trace. Peaks are separate system maxima, not each process's lifetime peak. Values reflect guest counters, not hypervisor contention. Very large CPU configurations with incomplete processor group coverage are rejected. Native system information layouts assume modern Windows x64. Verify against your target Windows build.

## Rust project

The ZIP root is the project root. Use stable x86_64-pc-windows-msvc with MSVC build tools and Windows SDK. No external crates. Run cargo test, cargo clippy --all-targets -- -D warnings and cargo build --release. The output is target\release\rust-server-monitor.exe. The portable copy at the root is provided for convenience and excluded from Git.

Read src/main.rs for the state machine, src/session.rs for rolling history, src/sensors.rs for Windows counters, src/view.rs for layout, src/window.rs for Win32 drawing and input, and src/report.rs for export. The offscreen dashboard test uses synthetic data. The included preview shows that fixture.

Test scope: Windows x64 desktop sandbox, synthetic peaks, offscreen rendering, timed live CPU load and export. Full Windows Server service mapping and Server Core operation have not been verified.
