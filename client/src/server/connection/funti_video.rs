//! FUNTIDESK: bounded VP9 pipeline for the single-display browser client.
//! The existing VideoReceived boolean has no sequence number. Only the new
//! browser acknowledges each packet in order, even while skipping paints.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const MAX_PACKETS: usize = 3;

pub(super) fn supports_window(ack: bool, platform: &str, name: &str, version: &str) -> bool {
    ack && platform == "Web" && name == "FuntiDesk Web" && version == "1.5.5"
}

#[derive(Default)]
pub(super) struct FrameWindow {
    sent: VecDeque<Instant>,
    display: Option<usize>,
    waiting: bool,
    retired: usize,
    limit: usize,
    rtt_ms: u32,
    slow_until: Option<Instant>,
}

impl FrameWindow {
    // WebSocket preserves order. The browser also confirms packets discarded
    // by a decoder reset. Those replies belong to the previous display.
    pub(super) fn switch_screen(&mut self, now: Instant) -> Option<usize> {
        self.retired = self.retired.saturating_add(self.sent.len());
        self.sent.clear();
        let display = self.display.take();
        self.slow_until = Some(now + Duration::from_secs(2));
        if std::mem::take(&mut self.waiting) {
            return display;
        }
        None
    }

    // True releases the video service now. Otherwise the next ACK releases it.
    pub(super) fn sent(&mut self, display: usize, now: Instant, rtt_ms: u32, fps: u32) -> bool {
        if self.waiting || self.display != Some(display) {
            // A new send while blocked means the service timed out or restarted.
            // There are no retransmissions at this layer.
            if self.waiting {
                // A service timeout also bounds a missing reset acknowledgement.
                self.retired = 0;
            }
            self.sent.clear();
            if self.display.is_some() {
                self.slow_until = Some(now + Duration::from_secs(2));
            }
        }
        self.display = Some(display);
        self.rtt_ms = rtt_ms;
        self.sent.push_back(now);
        // Include a few ms for decoding. A missing RTT starts conservatively.
        self.limit = if rtt_ms == 0 || self.slow_until.is_some_and(|until| now < until) {
            1
        } else {
            let budget = (u64::from(rtt_ms) + 4) * u64::from(fps.min(30));
            budget.div_ceil(1000).clamp(1, MAX_PACKETS as u64) as usize
        };
        self.waiting = self.sent.len() >= self.limit;
        !self.waiting
    }

    pub(super) fn acknowledged(&mut self, now: Instant) -> Option<usize> {
        if self.retired > 0 {
            self.retired -= 1;
            return None;
        }
        let start = self.sent.pop_front()?;
        // A slow decoder or a backed-up socket must not accumulate stale video.
        if now.duration_since(start) > Duration::from_millis(u64::from(self.rtt_ms) + 50) {
            self.limit = 1;
            self.slow_until = Some(now + Duration::from_secs(2));
        }
        if self.waiting && self.sent.len() < self.limit {
            self.waiting = false;
            return self.display;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_current_browser_with_acks() {
        assert!(supports_window(true, "Web", "FuntiDesk Web", "1.5.5"));
        assert!(!supports_window(true, "Web", "FuntiDesk Web", "1.5.0"));
        assert!(!supports_window(false, "Web", "FuntiDesk Web", "1.5.5"));
        assert!(!supports_window(true, "Windows", "FuntiDesk Web", "1.5.5"));
        assert!(!supports_window(true, "Web", "other", "1.5.5"));
    }

    #[test]
    fn adapts_to_rtt_and_frame_rate_without_duplicate_releases() {
        for (rtt, fps, limit) in [
            (0, 30, 1),
            (10, 30, 1),
            (40, 30, 2),
            (80, 30, 3),
            (120, 30, 3),
            (80, 10, 1),
        ] {
            let mut window = FrameWindow::default();
            let start = Instant::now();
            let end = start + Duration::from_millis(rtt as u64);
            for packet in 1..=limit {
                assert_eq!(window.sent(7, start, rtt, fps), packet < limit);
            }
            assert_eq!(window.acknowledged(end), Some(7));
            for _ in 0..limit {
                assert_eq!(window.acknowledged(end), None);
            }
        }
    }

    #[test]
    fn slow_queue_drains_then_recovers() {
        let mut window = FrameWindow::default();
        let start = Instant::now();
        for _ in 0..3 {
            window.sent(0, start, 80, 30);
        }
        let late = start + Duration::from_millis(180);
        assert_eq!(window.acknowledged(late), None);
        assert_eq!(window.acknowledged(late), None);
        assert_eq!(window.acknowledged(late), Some(0));
        assert!(!window.sent(0, late, 80, 30));
        assert_eq!(
            window.acknowledged(late + Duration::from_millis(80)),
            Some(0)
        );
        assert!(window.sent(0, late + Duration::from_secs(3), 80, 30));
    }

    #[test]
    fn old_replies_do_not_release_the_new_display() {
        let start = Instant::now();
        let mut window = FrameWindow::default();
        assert!(window.sent(1, start, 40, 30));
        assert!(!window.sent(1, start, 40, 30));
        assert_eq!(window.switch_screen(start), Some(1));
        assert!(!window.sent(2, start, 40, 30));
        assert_eq!(window.acknowledged(start), None);
        assert_eq!(window.acknowledged(start), None);
        assert_eq!(window.acknowledged(start), Some(2));
    }

    #[test]
    fn restart_and_missing_ack_cannot_grow_the_queue() {
        let mut window = FrameWindow::default();
        let start = Instant::now();
        for i in 0..100 {
            window.sent(2, start + Duration::from_secs(i), 200, 30);
            assert!(window.sent.len() <= MAX_PACKETS);
        }
        let switched = start + Duration::from_secs(100);
        assert!(!window.sent(3, switched, 80, 30));
        assert_eq!(window.acknowledged(switched), Some(3));
        assert_eq!(window.acknowledged(switched), None);
    }
}
