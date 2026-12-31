//! One breaker per actual network destination. Local adapters never enter it.
//! There is no background health traffic. A half-open probe is a requested read.
use crate::{Error, Result};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};
#[derive(Default)]
pub(crate) struct Circuit {
    failures: VecDeque<Instant>,
    until: Option<Instant>,
    probing: bool,
    delay: u64,
    generation: u64,
}

impl Circuit {
    pub fn enter(&mut self, now: Instant) -> Result<u64> {
        if let Some(until) = self.until {
            if now < until || self.probing {
                return Err(Error("RATE_LIMITED"));
            }
            self.probing = true;
        }
        Ok(self.generation)
    }
    pub fn defer(&mut self, now: Instant, seconds: u64) {
        self.delay = seconds.max(30);
        self.generation = self.generation.wrapping_add(1);
        self.probing = false;
        self.until = Some(
            self.until
                .unwrap_or(now)
                .max(now + Duration::from_secs(self.delay.min(86400))),
        );
    }
    pub fn finish(&mut self, generation: u64, now: Instant, error: Option<Error>) {
        if generation != self.generation {
            return;
        }
        if matches!(
            error,
            Some(Error(
                "OFFLINE" | "PROVIDER_TIMEOUT" | "PROVIDER_ERROR" | "RATE_LIMITED"
            ))
        ) {
            self.failures
                .retain(|at| now.duration_since(*at) < Duration::from_secs(60));
            self.failures.push_back(now);
            if self.probing || self.failures.len() >= 5 || error == Some(Error("RATE_LIMITED")) {
                self.defer(now, self.delay.saturating_mul(2).clamp(30, 300));
                self.failures.clear();
            }
        } else if self.probing {
            self.probing = false;
            self.until = None;
            self.delay = 0;
            self.failures.clear()
        }
    }
}
#[cfg(test)]
#[test]
fn one_read_probe_and_ignore_late_success() {
    let mut c = Circuit::default();
    let t = Instant::now();
    for _ in 0..5 {
        let g = c.enter(t).unwrap();
        c.finish(g, t, Some(Error("OFFLINE")));
    }
    c.finish(0, t, None);
    assert!(c.enter(t).is_err());
    let probe = t + Duration::from_secs(30);
    let g = c.enter(probe).unwrap();
    assert!(c.enter(probe).is_err());
    c.finish(g, probe, Some(Error("PROVIDER_TIMEOUT")));
    assert!(c.enter(probe + Duration::from_secs(59)).is_err());
    let next = probe + Duration::from_secs(60);
    let g = c.enter(next).unwrap();
    c.finish(g, next, None);
    assert!(c.enter(next).is_ok());
}
