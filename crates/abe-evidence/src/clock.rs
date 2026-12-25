//! Unified trust clock (ABE-REV-019 / Issue #112).
//!
//! Every validity / expiry decision in this crate must read the time from an
//! injected clock, never from the wall clock directly. The wall clock may only
//! be read inside [§SystemTrustClock§]; every other entry point takes the
//! current time as a parameter (or a clock object), so that a decision is
//! reproducible and auditable.

/// A source of time for trust decisions.
///
/// Implementations must be deterministic for a given instant: the same clock
/// reading must always yield the same trust decision.
pub trait TrustClock: Send + Sync {
    /// The current time, in unix seconds.
    fn now_unix(&self) -> i64;

    /// Stable name of the clock source, recorded in the verification receipt so
    /// that the decision can be audited against the time base it used.
    fn source(&self) -> &'static str {
        "custom"
    }
}

/// The system wall clock.
///
/// This is the **only** place in §abe-evidence§ that reads the wall clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemTrustClock;

impl TrustClock for SystemTrustClock {
    fn now_unix(&self) -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_secs() as i64)
            .unwrap_or(0)
    }

    fn source(&self) -> &'static str {
        "system"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_clock_reports_a_plausible_unix_time() {
        let now = SystemTrustClock.now_unix();
        // Later than 2020-01-01 and before the year 2200 — a sanity bound, not
        // an exact value (the clock is not mocked here).
        assert!(now > 1_577_836_800, "unexpected clock reading: {now}");
        assert!(now < 7_258_118_400, "unexpected clock reading: {now}");
    }

    #[test]
    fn system_clock_source_is_stable() {
        assert_eq!(SystemTrustClock.source(), "system");
    }
}
