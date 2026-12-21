//! The recorded check of the hosting provider's platform-log retention (MEASURE-001).
//!
//! The switch is not shown until a check is recorded, and the consent text states the recorded number of days.
//! The host loads the record from a file it owns; a missing or malformed record is `None`, which hides the switch.

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RetentionCheck {
    /// Hosting plan the check was made on: free, pro, team or enterprise.
    pub plan: String,
    /// Days the provider keeps platform logs (request IP, coarse location, TLS fingerprint) on that plan.
    pub platform_log_days: u32,
    /// Date of the check, `YYYY-MM-DD`.
    pub checked_on: String,
    /// Whether the provider's dashboard itself was inspected, as opposed to the public pricing page and the API.
    pub dashboard_inspected: bool,
}

impl RetentionCheck {
    /// Parses a record. `None` for anything that is not a complete, plausible record: fail closed.
    pub fn parse(json: &str) -> Option<Self> {
        let r: Self = serde_json::from_str(json).ok()?;
        let plan_ok = matches!(r.plan.as_str(), "free" | "pro" | "team" | "enterprise");
        let b = r.checked_on.as_bytes();
        let date_ok = b.len() == 10
            && b[4] == b'-'
            && b[7] == b'-'
            && [0, 1, 2, 3, 5, 6, 8, 9]
                .iter()
                .all(|&i| b[i].is_ascii_digit());
        (plan_ok && date_ok && (1..=365).contains(&r.platform_log_days)).then_some(r)
    }
}
