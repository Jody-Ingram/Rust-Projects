/*
Script   : session.rs
Version  : 1.0
Date     : 12/18/2026
Author   : Jody Ingram
Notes    : Maintains historical performance samples for the current monitoring session. Calculates average and peak utilization and retains the most recent 60 samples for graphing.
*/

// A session is a rolling history of CPU or RAM utilization. It tracks the peak and average over time.
use std::collections::VecDeque;

pub const HISTORY: usize = 60;

#[derive(Default)]
pub struct Session {
    pub recent: VecDeque<f64>,
    pub peak: f64,
    pub count: u64,
    sum: f64, // Private so callers can't accidentally change the average.
}

impl Session {
    pub fn record(&mut self, cpu: f64) {
        if self.recent.len() == HISTORY {
            self.recent.pop_front();
        }
        self.recent.push_back(cpu);
        self.peak = self.peak.max(cpu);
        self.sum += cpu;
        self.count += 1;
    }

    // A shared borrow is enough for reading. An empty session displays zero.
    pub fn average(&self) -> f64 {
        self.sum / self.count.max(1) as f64
    }
}

// Windows includes idle time in kernel time. Subtract it exactly once.
// None means we don't have a valid interval yet. Some(0.0) means genuinely idle.
pub fn busy(idle: i64, kernel: i64, user: i64) -> Option<f64> {
    let total = kernel + user;
    if total <= 0 || idle < 0 || idle > total || kernel < 0 || user < 0 {
        return None;
    }
    Some(100.0 * (total - idle) as f64 / total as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn idle_is_part_of_kernel_time() {
        assert_eq!(busy(60, 70, 30), Some(40.0));
        assert_eq!(busy(100, 100, 0), Some(0.0));
        assert_eq!(busy(0, 0, 0), None);
        assert_eq!(busy(-1, 1, 1), None);
    }
    #[test]
    fn peak_outlives_chart() {
        let mut s = Session::default();
        assert_eq!(s.average(), 0.0);
        s.record(100.0);
        for _ in 0..HISTORY {
            s.record(0.0);
        }
        assert_eq!(s.peak, 100.0);
        assert_eq!(s.recent.len(), HISTORY);
        assert_eq!(s.recent[0], 0.0);
        assert_eq!(s.average(), 100.0 / 61.0);
    }
}
