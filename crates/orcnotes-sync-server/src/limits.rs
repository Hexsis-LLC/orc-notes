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
/// Wrong sign-in tries: 30 a minute per address, in bursts of 10. Not a
/// lockout: only wrong tries spend it, and the right secret signs in whatever
/// it says, so no one sharing the owner's address can keep the owner out. It
/// bounds the writes wrong tries make, not guessing, which the secret's 256
/// bits defeat.
pub const SIGN_INS: Rate = Rate {
    per_second: 0.5,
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

/// The most keys a limiter remembers. Rotating addresses can't grow its
/// memory past this: full buckets are forgotten first, then the fuller half,
/// so spent buckets are kept.
pub const MAX_KEYS: usize = 10_000;

/// A limiter for one rate, keyed by address or machine.
pub struct Limiter {
    rate: Rate,
    max_keys: usize,
    buckets: Mutex<HashMap<String, Bucket>>,
}

impl Limiter {
    pub fn new(rate: Rate) -> Limiter {
        Limiter::with_max_keys(rate, MAX_KEYS)
    }

    /// A limiter that remembers at most `max_keys` keys.
    pub fn with_max_keys(rate: Rate, max_keys: usize) -> Limiter {
        Limiter {
            rate,
            max_keys,
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// How many keys it remembers now.
    pub fn keys(&self) -> usize {
        self.buckets.lock().expect("limiter lock").len()
    }

    /// Takes one token for `key`. `Err` holds how many whole seconds to wait
    /// before the next one, for `Retry-After`.
    pub fn check(&self, key: &str, now: OffsetDateTime) -> Result<(), u64> {
        let mut buckets = self.buckets.lock().expect("limiter lock");
        if !buckets.contains_key(key) && buckets.len() >= self.max_keys {
            self.evict(&mut buckets, now);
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

impl Limiter {
    /// Makes room for new keys by forgetting the fullest buckets: every full
    /// one, which remembers nothing a fresh bucket wouldn't, then, while it's
    /// still at its cap, the fuller half. Spent buckets are forgotten last, so
    /// rotating through new addresses can't refill one that's spent.
    fn evict(&self, buckets: &mut HashMap<String, Bucket>, now: OffsetDateTime) {
        let rate = self.rate;
        buckets.retain(|_, bucket| refill(rate, bucket, now) < rate.burst);
        if buckets.len() < self.max_keys {
            return;
        }
        let mut by_tokens: Vec<(String, f64)> = buckets
            .iter()
            .map(|(key, bucket)| (key.clone(), refill(rate, bucket, now)))
            .collect();
        by_tokens.sort_by(|a, b| b.1.total_cmp(&a.1));
        let forget = buckets.len() - self.max_keys / 2;
        for (key, _) in by_tokens.into_iter().take(forget) {
            buckets.remove(&key);
        }
    }
}

fn refill(rate: Rate, bucket: &Bucket, now: OffsetDateTime) -> f64 {
    let elapsed = (now - bucket.at).as_seconds_f64().max(0.0);
    (bucket.tokens + elapsed * rate.per_second).min(rate.burst)
}
