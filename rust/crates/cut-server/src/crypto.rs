//! Pure-Rust HMAC-SHA256, constant-time byte comparison, webhook payload signing, and
//! AWS Signature Version 4 (`AWS4-HMAC-SHA256`) header generation for S3-compatible uploads.

use cut_media::{sha256_bytes, sha256_hex};

/// Constant-time equality comparison for secrets, bearer tokens, and HMAC digests.
#[must_use]
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Computes RFC 2104 HMAC-SHA256 raw 32-byte MAC.
#[must_use]
pub fn hmac_sha256_bytes(key: &[u8], message: &[u8]) -> [u8; 32] {
    const BLOCK_SIZE: usize = 64;
    let mut k_block = [0u8; BLOCK_SIZE];
    if key.len() > BLOCK_SIZE {
        let hashed = sha256_bytes(key);
        k_block[..32].copy_from_slice(&hashed);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }

    let mut i_pad = [0x36u8; BLOCK_SIZE];
    let mut o_pad = [0x5cu8; BLOCK_SIZE];
    for i in 0..BLOCK_SIZE {
        i_pad[i] ^= k_block[i];
        o_pad[i] ^= k_block[i];
    }

    let mut inner = Vec::with_capacity(BLOCK_SIZE + message.len());
    inner.extend_from_slice(&i_pad);
    inner.extend_from_slice(message);
    let inner_hash = sha256_bytes(&inner);

    let mut outer = Vec::with_capacity(BLOCK_SIZE + 32);
    outer.extend_from_slice(&o_pad);
    outer.extend_from_slice(&inner_hash);
    sha256_bytes(&outer)
}

/// Computes lowercase hexadecimal HMAC-SHA256 string (64 chars).
#[must_use]
pub fn hmac_sha256_hex(key: &[u8], message: &[u8]) -> String {
    let bytes = hmac_sha256_bytes(key, message);
    let mut out = String::with_capacity(64);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// Signs a webhook body using timestamped domain separation:
/// `sha256=<HMAC_SHA256(secret, "{timestamp}.{body}")>`.
#[must_use]
pub fn sign_webhook_payload(secret: &str, timestamp_secs: u64, body: &[u8]) -> String {
    let mut material = format!("{timestamp_secs}.").into_bytes();
    material.extend_from_slice(body);
    format!("sha256={}", hmac_sha256_hex(secret.as_bytes(), &material))
}

/// Verifies a `X-Cut-Signature-256` header against `secret`, `timestamp_secs`, and `body`
/// using constant-time comparison.
#[must_use]
pub fn verify_webhook_signature(
    secret: &str,
    timestamp_secs: u64,
    body: &[u8],
    header_signature: &str,
) -> bool {
    let expected = sign_webhook_payload(secret, timestamp_secs, body);
    constant_time_eq(expected.as_bytes(), header_signature.as_bytes())
}

/// Input parameters for signing an S3-compatible HTTP PUT request with AWS Signature V4.
pub struct S3SigV4Params<'a> {
    pub access_key_id: &'a str,
    pub secret_access_key: &'a str,
    pub region: &'a str,
    pub host: &'a str,
    pub canonical_uri: &'a str,
    pub amz_date: &'a str,
    pub date_stamp: &'a str,
    pub payload: &'a [u8],
}

/// Signed headers produced for an S3-compatible PUT request.
#[derive(Debug, Clone)]
pub struct S3SigV4Headers {
    pub authorization: String,
    pub payload_sha256: String,
    pub amz_date: String,
}

/// Computes `AWS4-HMAC-SHA256` Authorization and content digest headers for an S3 PUT request.
#[must_use]
pub fn sign_s3_put_v4(params: &S3SigV4Params<'_>) -> S3SigV4Headers {
    let payload_sha256 = sha256_hex(params.payload);
    let canonical_headers = format!(
        "host:{}\nx-amz-content-sha256:{}\nx-amz-date:{}\n",
        params.host, payload_sha256, params.amz_date
    );
    let signed_headers = "host;x-amz-content-sha256;x-amz-date";
    let canonical_request = format!(
        "PUT\n{}\n\n{}\n{}\n{}",
        params.canonical_uri, canonical_headers, signed_headers, payload_sha256
    );
    let canonical_hash = sha256_hex(canonical_request.as_bytes());
    let credential_scope = format!("{}/{}/s3/aws4_request", params.date_stamp, params.region);
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{}\n{}\n{}",
        params.amz_date, credential_scope, canonical_hash
    );

    let k_date = hmac_sha256_bytes(
        format!("AWS4{}", params.secret_access_key).as_bytes(),
        params.date_stamp.as_bytes(),
    );
    let k_region = hmac_sha256_bytes(&k_date, params.region.as_bytes());
    let k_service = hmac_sha256_bytes(&k_region, b"s3");
    let k_signing = hmac_sha256_bytes(&k_service, b"aws4_request");
    let signature = hmac_sha256_hex(&k_signing, string_to_sign.as_bytes());

    let authorization = format!(
        "AWS4-HMAC-SHA256 Credential={}/{}, SignedHeaders={}, Signature={}",
        params.access_key_id, credential_scope, signed_headers, signature
    );

    S3SigV4Headers {
        authorization,
        payload_sha256,
        amz_date: params.amz_date.to_string(),
    }
}
