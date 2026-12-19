/*
Script   : view.rs
Version  : 1.0
Date     : 12/18/2026
Author   : Jody Ingram
Notes    : Defines and renders the graphical user interface, including dashboard layout, performance graphs, resource utilization, process rankings, colors and visual indicators.
*/

use crate::{App, MODES, ranked, window::Canvas};
const BG: u32 = 0x0d131e;
const CARD: u32 = 0x172232;
const GRID: u32 = 0x27374b;
const WHITE: u32 = 0xf3f7fc;
const MUTED: u32 = 0xa7b8ce;
const MINT: u32 = 0x56e5bf;
const BLUE: u32 = 0x89b4ff;
const AMBER: u32 = 0xffbc74;
pub fn draw(c: &Canvas, a: &App) {
    c.rect(0, 0, 994, 652, BG);
    for i in 0..3 {
        c.rect(21 + i * 9, 34 - i * 7, 6, 10 + i * 7, MINT)
    }
    c.text(266, 59, 16, 24, WHITE, "Rust Server Monitor");
    c.text(260, 331, 23, 15, MUTED, &a.host);
    let (status, col) = if a.paused {
        ("PAUSED", AMBER)
    } else if !a.error.is_empty() {
        ("WAITING", AMBER)
    } else {
        ("LIVE   /   1 s", MINT)
    };
    c.rect(600, 29, 7, 7, col);
    c.text(102, 615, 21, 15, col, status);
    c.rect(721, 14, 103, 38, GRID);
    c.text(
        90,
        744,
        22,
        16,
        WHITE,
        if a.paused { "Resume" } else { "Pause" },
    );
    c.rect(834, 14, 140, 38, MINT);
    c.text(130, 852, 22, 16, BG, "Export report");
    let Some(now) = &a.frames[0] else {
        c.text(900, 24, 100, 18, AMBER, &a.error);
        return;
    };
    // The charts always show the latest samples. The table can inspect a peak.
    for (x, label, s, v, color, detail) in [
        (
            20,
            "CPU",
            &a.cpu,
            now.cpu,
            MINT,
            format!("{} logical CPUs", now.cores),
        ),
        (
            504,
            "RAM",
            &a.ram,
            now.ram(),
            BLUE,
            format!("{:.1} / {:.1} GiB", now.used, now.total),
        ),
    ] {
        c.rect(x, 67, 470, 136, CARD);
        c.text(160, x + 17, 79, 15, MUTED, label);
        c.text(165, x + 14, 97, 37, color, &format!("{v:.1}%"));
        c.text(174, x + 17, 155, 15, WHITE, &detail);
        c.text(
            174,
            x + 17,
            176,
            14,
            MUTED,
            &format!("Peak   {:.1}%", s.peak),
        );
        for i in 0..=3 {
            c.rect(x + 211, 91 + 26 * i, 240, 1, GRID)
        }
        for (i, p) in s.recent.iter().rev().enumerate() {
            let h = ((p * 0.78) as i32).max(1);
            c.rect(
                x + 448 - i as i32 * 4,
                169 - h,
                3,
                h,
                if *p >= 90. { AMBER } else { color },
            )
        }
        c.text(180, x + 211, 176, 13, MUTED, "Last 60 samples");
        c.text(45, x + 419, 176, 13, MUTED, "Now");
    }
    for (i, label) in MODES.iter().enumerate() {
        let x = 20 + i as i32 * 104;
        if i == a.tab {
            c.rect(x, 215, 102, 36, GRID);
            c.rect(x, 249, 102, 2, MINT)
        }
        c.text(
            93,
            x + 13,
            222,
            16,
            if i == a.tab { WHITE } else { MUTED },
            label,
        )
    }
    let f = a.frames[a.tab].as_ref().unwrap();
    c.text(
        620,
        352,
        223,
        15,
        WHITE,
        &format!(
            "{}     /     {:.1}% CPU     /     {:.1}% RAM     /     {} processes",
            f.time,
            f.cpu,
            f.ram(),
            f.rows.len()
        ),
    );
    c.rect(20, 258, 954, 34, GRID);
    for (i, (x, w, label)) in [
        (375, 83, "CPU %"),
        (467, 100, "Private RAM"),
        (575, 88, "Total WS"),
        (675, 81, "Commit"),
        (33, 208, "PROCESS"),
        (245, 66, "PID"),
        (314, 48, "Sess."),
        (766, 202, "SERVICES"),
    ]
    .iter()
    .enumerate()
    {
        let active = i == a.sort;
        c.text(*w, *x, 266, 14, if active { MINT } else { MUTED }, label);
        if active {
            c.rect(*x, 289, *w - 8, 3, MINT)
        }
    }
    let list = ranked(f, a.sort);
    for (i, r) in list.iter().skip(a.offset).take(crate::PAGE).enumerate() {
        let y = 293 + 27 * i as i32;
        if i % 2 == 0 {
            c.rect(20, y, 954, 27, CARD)
        }
        let pct = r.cpu.map_or("—".into(), |v| format!("{v:.2}"));
        let mb = |v: u64| format!("{:.1}", v as f64 / 1048576.);
        for (x, w, col, t) in [
            (33, 204, WHITE, r.name.clone()),
            (245, 66, MUTED, r.pid.to_string()),
            (314, 48, MUTED, r.session.to_string()),
            (375, 83, MINT, pct),
            (467, 102, BLUE, mb(r.private_ws)),
            (575, 92, WHITE, mb(r.ws)),
            (675, 87, WHITE, mb(r.commit)),
            (766, 201, MUTED, r.services.clone()),
        ] {
            c.text(w, x, y + 3, 15, col, &t)
        }
    }
    let mut note = "Memory in MiB   /   Click a metric to sort   /   Scroll to browse".to_string();
    if !f.mapped {
        note.push_str("   •   Services unavailable")
    }
    if !f.rows.iter().any(|r| r.pid == 4) {
        note.push_str("   •   Limited process visibility")
    }
    c.text(
        946,
        24,
        591,
        14,
        if !a.error.is_empty() { AMBER } else { MUTED },
        if !a.error.is_empty() { &a.error } else { &note },
    );
    c.text(
        635,
        24,
        615,
        15,
        if a.folder.is_some() { MINT } else { AMBER },
        &a.message,
    );
    c.text(
        186,
        670,
        615,
        15,
        MUTED,
        &format!(
            "{} – {}  of  {}",
            a.offset + 1,
            (a.offset + crate::PAGE).min(list.len()),
            list.len()
        ),
    );
    for (x, t) in [(860, "Prev"), (916, "Next")] {
        c.rect(x, 610, 54, 31, GRID);
        c.text(46, x + 10, 615, 15, WHITE, t)
    }
}
