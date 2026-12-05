use std::fmt::Write as _;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;

const PAIRING_WINDOW: Duration = Duration::from_secs(300);

pub fn is_tailnet_ipv4(ip: Ipv4Addr) -> bool {
    let [a, b, _, _] = ip.octets();
    a == 100 && (64..=127).contains(&b)
}

pub fn generate_code() -> Option<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).ok()?;
    let mut code = String::with_capacity(32);
    for byte in bytes {
        write!(&mut code, "{byte:02x}").ok()?;
    }
    Some(code)
}

pub struct Pairing {
    code: String,
    expires: Instant,
    used: AtomicBool,
}

impl Pairing {
    pub fn new(code: String) -> Self {
        Self {
            code,
            expires: Instant::now() + PAIRING_WINDOW,
            used: AtomicBool::new(false),
        }
    }

    pub fn accept(&self, candidate: &str) -> bool {
        Instant::now() < self.expires
            && bool::from(self.code.as_bytes().ct_eq(candidate.as_bytes()))
            && self.used.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_one_success_and_rejects_expired_codes() {
        let test_code = "test-only";
        let pairing = Pairing::new(test_code.into());
        assert!(!pairing.accept("different"));
        assert!(pairing.accept(test_code));
        assert!(!pairing.accept(test_code));
        let mut expired = Pairing::new(test_code.into());
        expired.expires = Instant::now();
        assert!(!expired.accept(test_code));
    }

    #[test]
    fn checks_address_bounds_and_random_code_format() {
        for ip in ["100.64.0.0", "100.127.255.255"] {
            assert!(is_tailnet_ipv4(ip.parse().unwrap()));
        }
        for ip in ["0.0.0.0", "127.0.0.1", "192.0.2.1", "100.63.255.255", "100.128.0.0"] {
            assert!(!is_tailnet_ipv4(ip.parse().unwrap()));
        }
        let code = generate_code().unwrap();
        assert_eq!(code.len(), 32);
        assert!(code.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(code, generate_code().unwrap());
    }
}
