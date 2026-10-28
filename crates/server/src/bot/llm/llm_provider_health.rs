//! Port of `J/bot/llm/LlmProviderHealth.java`.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;

use ac_sim::game::domain::bot::bot_persona::BotBrainType;
use tracing::warn;

use super::MillisClock;
use super::llm_call_failure::LlmCallFailure;

pub const FAILURES_BEFORE_BACKOFF: i32 = 3;
pub const BACKOFF_MILLIS: i64 = 30_000;
pub const WARN_INTERVAL_MILLIS: i64 = 60_000;

/// Hears every failure with HTTP status 401, 402 or 403.
pub type KeyRejectedListener = Box<dyn Fn(&LlmCallFailure) + Send + Sync>;

/// Failure count, back-off window and WARN rate limit for one provider, shared by every bot that
/// uses it: a bad key or an empty balance is the provider account's problem, not one bot's.
///
/// After [`FAILURES_BEFORE_BACKOFF`] consecutive failures no bot calls the provider for
/// [`BACKOFF_MILLIS`]; one more failure after the window opens it again. A 429 with Retry-After
/// backs off for that long immediately. Any success resets the count.
pub struct LlmProviderHealth {
    provider: BotBrainType,
    clock: MillisClock,
    key_rejected_listener: KeyRejectedListener,
    state: Mutex<HealthState>,
}

struct HealthState {
    consecutive_failures: i32,
    backoff_until_millis: i64,
    next_warn_at_millis: i64,
}

impl LlmProviderHealth {
    pub fn new(provider: BotBrainType, clock: MillisClock) -> Self {
        Self::with_listener(provider, clock, Box::new(|_| {}))
    }

    /// `key_rejected_listener` hears every failure with HTTP status 401, 402 or 403, outside this
    /// object's lock, because it writes to the database. A listener that panics is logged and
    /// ignored.
    pub fn with_listener(
        provider: BotBrainType,
        clock: MillisClock,
        key_rejected_listener: KeyRejectedListener,
    ) -> Self {
        Self {
            provider,
            clock,
            key_rejected_listener,
            state: Mutex::new(HealthState {
                consecutive_failures: 0,
                backoff_until_millis: i64::MIN,
                next_warn_at_millis: i64::MIN,
            }),
        }
    }

    pub fn now(&self) -> i64 {
        (self.clock)()
    }

    pub fn is_backing_off(&self) -> bool {
        let state = self.lock();
        self.now() < state.backoff_until_millis
    }

    /// 남은 back-off 기간이다. 확정 입력에서는 외부 결과를 적용하는 tick 기준으로 재개 시점을 옮긴다.
    pub fn backoff_remaining_millis(&self) -> i64 {
        let state = self.lock();
        (state.backoff_until_millis.saturating_sub(self.now())).max(0)
    }

    pub fn record_success(&self) {
        self.lock().consecutive_failures = 0;
    }

    pub fn record_failure(&self, failure: &LlmCallFailure) {
        self.count_failure(failure);
        let status = failure.status();
        if status == 401 || status == 402 || status == 403 {
            let heard = catch_unwind(AssertUnwindSafe(|| (self.key_rejected_listener)(failure)));
            if heard.is_err() {
                warn!(
                    "[LlmBot {}] Handling the rejected key failed: panic",
                    self.provider
                );
            }
        }
    }

    pub fn consecutive_failures(&self) -> i32 {
        self.lock().consecutive_failures
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HealthState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn count_failure(&self, failure: &LlmCallFailure) {
        let mut state = self.lock();
        let now = self.now();
        state.consecutive_failures += 1;
        let mut until = state.backoff_until_millis;
        if state.consecutive_failures >= FAILURES_BEFORE_BACKOFF {
            until = until.max(now.saturating_add(BACKOFF_MILLIS));
        }
        if failure.status() == 429 && failure.retry_after_millis() > 0 {
            until = until.max(now.saturating_add(failure.retry_after_millis()));
        }
        state.backoff_until_millis = until;
        self.warn(&mut state, now, failure);
    }

    // At most one line a minute per provider. Only the failure's own message is logged; it never
    // holds the key, and the request with its Authorization header is never logged at all.
    fn warn(&self, state: &mut HealthState, now: i64, failure: &LlmCallFailure) {
        if now < state.next_warn_at_millis {
            return;
        }
        state.next_warn_at_millis = now.saturating_add(WARN_INTERVAL_MILLIS);
        let hint = match failure.status() {
            401 => " - the stored API key is invalid",
            402 => " - the provider account balance is empty",
            429 => " - rate limited",
            _ => "",
        };
        let backoff = if now < state.backoff_until_millis {
            format!(
                "; backing off for {} s",
                (state.backoff_until_millis - now) / 1000
            )
        } else {
            String::new()
        };
        warn!(
            "[LlmBot {}] Call failed ({} in a row, status {}): {}{}{}; playing with the rule brain",
            self.provider,
            state.consecutive_failures,
            failure.status(),
            failure.message(),
            hint,
            backoff
        );
    }
}

/// `"120"` seconds or an HTTP date; only the seconds form is honoured, a date falls back to the
/// default window.
pub fn parse_retry_after_millis(retry_after: Option<&str>) -> i64 {
    let Some(retry_after) = retry_after.filter(|value| !value.trim().is_empty()) else {
        return -1;
    };
    match retry_after.trim().parse::<i64>() {
        Ok(seconds) if seconds > 0 => seconds.min(3_600) * 1_000,
        _ => -1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_retry_after_seconds_and_ignores_dates() {
        assert_eq!(parse_retry_after_millis(Some("120")), 120_000);
        assert_eq!(parse_retry_after_millis(Some(" 7200 ")), 3_600_000);
        assert_eq!(parse_retry_after_millis(Some("0")), -1);
        assert_eq!(
            parse_retry_after_millis(Some("Wed, 21 Oct 2015 07:28:00 GMT")),
            -1
        );
        assert_eq!(parse_retry_after_millis(None), -1);
    }
}
