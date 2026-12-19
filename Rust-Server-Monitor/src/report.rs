/*
Script   : report.rs
Version  : 1.0
Date     : 12/18/2026
Author   : Jody Ingram
Notes    : Generates and exports CPU and memory utilization reports in HTML and CSV formats. Includes process-level statistics and resource consumption rankings for troubleshooting.
*/

use crate::{App, MODES, ranked, sensors::timestamp};
use std::{fmt::Write, fs, io, path::PathBuf};
fn html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
fn csv(s: &str) -> String {
    // Quote text and neutralize spreadsheet formulas in untrusted process names.
    let prefix = if s.trim_start().starts_with(['=', '+', '-', '@']) {
        "'"
    } else {
        ""
    };
    format!(
        "\"{prefix}{}\"",
        s.replace(['\r', '\n', '\t'], " ").replace('"', "\"\"")
    )
}
pub fn save(a: &App, target: Option<PathBuf>) -> io::Result<PathBuf> {
    if a.frames[0].is_none() {
        return Err(io::Error::other("Waiting for data"));
    }
    let dir = match target {
        Some(p) => p,
        None => PathBuf::from(
            std::env::var_os("USERPROFILE")
                .ok_or_else(|| io::Error::other("Profile unavailable"))?,
        )
        .join("Rust Server Reports"),
    };
    let stamp = timestamp();
    let path = dir.join(format!(
        "Capture-{}-{}",
        stamp.replace([' ', ':'], "-"),
        std::process::id()
    ));
    let mut h = String::from(
        r#"<!doctype html><meta charset=utf-8><title>Rust Server Monitor | Incident report</title>
<style>body{margin:36px auto;padding:0 24px;max-width:1120px;color:#122339;font:15px/1.5 'Segoe UI',sans-serif}h1{margin:0}h2{border-top:3px solid #183957;padding-top:14px;margin-bottom:3px}p,small{color:#485e74}article{display:grid;grid-template-columns:1fr 1fr;gap:28px}h3{color:#007469}section+section h3{color:#325cb8}table{border-collapse:collapse;width:100%;font-size:14px}td,th{text-align:left;padding:7px;border-bottom:1px solid #dae4ed;overflow-wrap:anywhere}th{background:#edf3f8}td:last-child,th:last-child{text-align:right;white-space:nowrap;font-weight:bold}small{display:block}tr:nth-child(2){background:#effbf8}article{break-inside:avoid}@media(max-width:760px){article{display:block}}</style>"#,
    );
    write!(h,"<h1>Rust Server Monitor</h1><p>{} &nbsp; / &nbsp; Exported {} &nbsp; / &nbsp; {} samples &nbsp; / &nbsp; Mean CPU {:.1}% &nbsp; / &nbsp; Mean RAM {:.1}%</p>",html(&a.host),stamp,a.cpu.count,a.cpu.average(),a.ram.average()).unwrap();
    h.push_str("<p>CPU is a share of total VM capacity. RAM ranks private resident pages in MiB. Shared pages, kernel memory and cache can explain differences from system totals. Service names identify hosts only. New processes need two observations for CPU. See processes.csv for all visible processes.</p>");
    if !a.error.is_empty() {
        write!(h, "<p>Last valid samples shown. {}</p>", html(&a.error)).unwrap()
    }
    let mut c = String::from(
        "\u{feff}Host,Snapshot,UTC,IntervalSeconds,LogicalCPUs,SystemCPUPercent,SystemRAMPercent,UsedGiB,TotalGiB,CPURank,PrivateRAMRank,Process,PID,ParentPID,SessionID,CPUPercent,PrivateResidentMiB,WorkingSetMiB,PrivateCommitMiB,ServiceQueryOK,Services\r\n",
    );
    for (i, f) in a.frames.iter().enumerate() {
        let Some(f) = f else { continue };
        let system = if f.rows.iter().any(|r| r.pid == 4) {
            ""
        } else {
            " · Limited visibility (System PID missing)"
        };
        let svc = if f.mapped {
            ""
        } else {
            " · Service mapping unavailable"
        };
        write!(h,"<h2>{} &nbsp; / &nbsp; {:.1}% CPU &nbsp; / &nbsp; {:.1}% RAM</h2>{} · {:.2} s interval · {} logical CPUs · {:.2} of {:.2} GiB used{system}{svc}<article>",MODES[i],f.cpu,f.ram(),f.time,f.interval,f.cores,f.used,f.total).unwrap();
        let cpu = ranked(f, 0);
        let ram = ranked(f, 1);
        for (title, list, is_cpu) in [("Top CPU", &cpu, true), ("Top private RAM", &ram, false)] {
            write!(h,"<section><h3>{title}</h3><table><tr><th>Process / Services</th><th>PID</th><th>Usage</th></tr>").unwrap();
            let mut n = 0;
            for r in list
                .iter()
                .filter(|r| {
                    if is_cpu {
                        r.cpu.unwrap_or_default() > 0.
                    } else {
                        r.private_ws > 0
                    }
                })
                .take(10)
            {
                n += 1;
                let val = if is_cpu {
                    format!("{:.2}%", r.cpu.unwrap())
                } else {
                    format!("{:.1} MiB", r.private_ws as f64 / 1048576.)
                };
                write!(
                    h,
                    "<tr><td>{}<small>{}</small></td><td>{}</td><td>{val}</td></tr>",
                    html(&r.name),
                    html(&r.services),
                    r.pid
                )
                .unwrap()
            }
            if n == 0 {
                h.push_str("<tr><td colspan=3>No positive readings</td></tr>")
            }
            h.push_str("</table></section>")
        }
        h.push_str("</article>");
        let ranks = ram
            .iter()
            .enumerate()
            .map(|(i, r)| (r.pid, i + 1))
            .collect::<std::collections::HashMap<_, _>>();
        for (j, r) in cpu.iter().enumerate() {
            let cr = r.cpu.map(|_| (j + 1).to_string()).unwrap_or_default();
            let pct = r.cpu.map(|p| format!("{p:.4}")).unwrap_or_default();
            write!(c,"{},{},{},{:.3},{},{:.3},{:.3},{:.3},{:.3},{cr},{},{},{},{},{},{pct},{:.3},{:.3},{:.3},{},{}\r\n",csv(&a.host),MODES[i],f.time,f.interval,f.cores,f.cpu,f.ram(),f.used,f.total,ranks[&r.pid],csv(&r.name),r.pid,r.parent,r.session,r.private_ws as f64/1048576.,r.ws as f64/1048576.,r.commit as f64/1048576.,f.mapped,csv(&r.services)).unwrap()
        }
    }
    fs::create_dir_all(dir)?;
    fs::create_dir(&path)?;
    fs::write(path.join("processes.csv"), c)?;
    fs::write(path.join("summary.html"), h)?;
    Ok(path)
}
#[test]
fn escaping() {
    assert_eq!(html("<x&>"), "&lt;x&amp;&gt;");
    assert_eq!(csv("=1"), "\"'=1\"");
}
