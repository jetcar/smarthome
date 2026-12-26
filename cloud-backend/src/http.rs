//! Correlation ID extraction and generation using a fast thread-local AES-128-CTR CSPRNG.
use aes::Aes128;
use aes::cipher::{BlockEncrypt, KeyInit, generic_array::GenericArray};
use axum::http::{HeaderMap, HeaderValue};
use std::cell::RefCell;

struct FastRng {
    cipher: Aes128,
    counter: u128,
}

impl FastRng {
    fn new() -> Self {
        let mut key = [0u8; 16];
        let mut nonce = [0u8; 16];
        let _ = crate::os_rng::OsRng.try_fill_bytes(&mut key);
        let _ = crate::os_rng::OsRng.try_fill_bytes(&mut nonce);
        Self {
            cipher: Aes128::new(GenericArray::from_slice(&key)),
            counter: u128::from_le_bytes(nonce),
        }
    }

    fn next_uuid_v4_simple(&mut self) -> HeaderValue {
        self.counter = self.counter.wrapping_add(1);
        let mut block = GenericArray::clone_from_slice(&self.counter.to_le_bytes());
        self.cipher.encrypt_block(&mut block);
        let mut bytes: [u8; 16] = block.into();
        bytes[6] = (bytes[6] & 0x0f) | 0x40;
        bytes[8] = (bytes[8] & 0x3f) | 0x80;
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut out = [0u8; 32];
        for (i, b) in bytes.iter().enumerate() {
            out[i * 2] = HEX[(b >> 4) as usize];
            out[i * 2 + 1] = HEX[(b & 0x0f) as usize];
        }
        HeaderValue::from_bytes(&out).expect("hex ascii is valid HeaderValue")
    }
}

thread_local! {
    static THREAD_RNG: RefCell<FastRng> = RefCell::new(FastRng::new());
}

pub fn correlation_id(headers: &HeaderMap) -> HeaderValue {
    if let Some(existing) = headers
        .get("x-correlation-id")
        .or_else(|| headers.get("custom_trace_id"))
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|v| {
            !v.is_empty()
                && v.len() <= 128
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        })
        && let Ok(val) = HeaderValue::from_str(existing)
    {
        return val;
    }
    THREAD_RNG.with(|rng| rng.borrow_mut().next_uuid_v4_simple())
}
