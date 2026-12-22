// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Pigweed pw_rpc service/method ID hash (matches pw_rpc/internal/hash.h).

/// Computes the 32-bit Pigweed pw_rpc hash for a fully-qualified service name
/// (e.g. `"nearlybench.v1.ScopeService"`) or method name (e.g. `"CaptureFrame"`).
pub const fn pw_rpc_hash(s: &str) -> u32 {
    const HASH_CONSTANT: u32 = 65599;
    let bytes = s.as_bytes();
    let mut hash: u32 = bytes.len() as u32;
    let mut coefficient: u32 = HASH_CONSTANT;
    let mut i = 0;
    while i < bytes.len() {
        hash = hash.wrapping_add(coefficient.wrapping_mul(bytes[i] as u32));
        coefficient = coefficient.wrapping_mul(HASH_CONSTANT);
        i += 1;
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_matches_pigweed_known_vectors() {
        // Known upstream Pigweed test vectors + shared tests/fixtures/pw_wire_vectors.json
        assert_eq!(pw_rpc_hash(""), 0);
        // 1 + 65599 * 'a'(97) = 6,363,104 = 0x006117E0
        assert_eq!(pw_rpc_hash("a"), 0x006117E0);
        assert_eq!(pw_rpc_hash("nearlybench.v1.SystemService"), 821_707_362);
        assert_eq!(pw_rpc_hash("Ping"), 2_248_956_694);
        assert_eq!(pw_rpc_hash("nearlybench.v1.ScopeService"), 111_657_274);
        assert_eq!(pw_rpc_hash("CaptureFrame"), 25_319_155);
    }
}
