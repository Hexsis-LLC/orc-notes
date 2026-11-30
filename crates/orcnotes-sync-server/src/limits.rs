//! Rate limits: a token bucket per key, read against the service's clock.

use std::collections::HashMap;
use std::sync::Mutex;
use time::OffsetDateTime;

/// A rate: `per_second` tokens a second, up to `burst` saved.
#[derive(Debug, Clone, Copy)]
pub struct Rate {
    pub per_second: f64,
    pub burst: f64,
}

/// Connects: 10 a minute per address.
pub const CONNECTS: Rate = Rate {
    per_second: 10.0 / 60.0,
    burst: 10.0,
};
/// Machine requests: 20 a second per machine, in bursts of 100.
pub const MACHINE_REQUESTS: Rate = Rate {
    per_second: 20.0,
    burst: 100.0,
};

struct Bucket {
    tokens: f64,
    at: OffsetDateTime,
}

/// A limiter for one rate, keyed by address or machine.
pub struct Limiter {
    rate: Rate,
    buckets: Mutex<HashMap<String, Bucket>>,
}

impl Limiter {
    pub fn new(rate: Rate) -> Limiter {
        Limiter {
            rate,
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// Takes one token for `key`. `Err` holds how many whole seconds to wait
    /// before the next one, for `Retry-After`.
    pub fn check(&self, key: &str, now: OffsetDateTime) -> Result<(), u64> {
        let mut buckets = self.buckets.lock().expect("limiter lock");
        if buckets.len() > 10_000 {
            let rate = self.rate;
            buckets.retain(|_, bucket| refill(rate, bucket, now) < rate.burst);
        }
        let bucket = buckets.entry(key.to_string()).or_insert(Bucket {
            tokens: self.rate.burst,
            at: now,
        });
        let tokens = refill(self.rate, bucket, now);
        if tokens >= 1.0 {
            bucket.tokens = tokens - 1.0;
            bucket.at = now;
            Ok(())
        } else {
            let wait = (1.0 - tokens) / self.rate.per_second;
            Err(wait.ceil().max(1.0) as u64)
        }
    }
}

fn refill(rate: Rate, bucket: &Bucket, now: OffsetDateTime) -> f64 {
    let elapsed = (now - bucket.at).as_seconds_f64().max(0.0);
    (bucket.tokens + elapsed * rate.per_second).min(rate.burst)
}
