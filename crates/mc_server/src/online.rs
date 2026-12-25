//! Mojang online-mode authentication (compiled with the `online-mode` feature).
//!
//! * [`AuthContext`] owns the server RSA-1024 keypair and decodes the client's
//!   encrypted shared secret and verify token.
//! * [`Cfb8`] is the continuous AES-128/CFB8 stream cipher used by Minecraft
//!   after Encryption Response; encryption covers the whole frame stream.
//! * [`server_hash`] implements Minecraft's signed two's-complement SHA-1 hex
//!   digest, and [`verify_session`] performs the bounded HTTP `hasJoined` call.
//!
//! All HTTP work runs inside `tokio::task::spawn_blocking` in the session
//! layer, never on the 20 TPS tick thread.

use std::fmt;
use std::io::Read;
use std::time::Duration;

use aes::cipher::generic_array::GenericArray;
use aes::cipher::{BlockEncrypt, KeyInit};
use aes::Aes128;
use mc_protocol::packets::login::{EncryptionResponse, Property, MAX_PROPERTIES};
use rsa::pkcs8::EncodePublicKey;
use rsa::{Pkcs1v15Encrypt, RsaPrivateKey, RsaPublicKey};
use serde::Deserialize;
use sha1::{Digest, Sha1};
use uuid::Uuid;

use crate::identity::is_valid_username;

/// Vanilla Minecraft uses a 1024-bit RSA keypair for login encryption.
pub const RSA_KEY_BITS: usize = 1024;
/// AES-128 shared secret length.
pub const SHARED_SECRET_LEN: usize = 16;

/// Hard cap on the session server JSON response (bytes) read into memory.
pub const MAX_SESSION_RESPONSE_BYTES: usize = 64 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_PROPERTY_NAME_CHARS: usize = 64;
const MAX_PROPERTY_VALUE_CHARS: usize = 32_767;
const MAX_PROPERTY_SIGNATURE_CHARS: usize = 1024;

/// Continuous AES-128/CFB8 stream cipher (segment size = 8 bits).
///
/// The same key initialises both the IV and the cipher. Encryption and
/// decryption maintain separate instances and cipher state never resets
/// between packets.
pub struct Cfb8 {
    cipher: Aes128,
    iv: [u8; 16],
}

impl Cfb8 {
    /// Create a new stream cipher with `key` used as both key and IV.
    #[must_use]
    pub fn new(key: &[u8; SHARED_SECRET_LEN]) -> Self {
        let cipher = Aes128::new(GenericArray::from_slice(key));
        Self { cipher, iv: *key }
    }

    /// Encrypt `data` in place, advancing the CFB8 feedback register.
    pub fn encrypt(&mut self, data: &mut [u8]) {
        self.apply(data, true);
    }

    /// Decrypt `data` in place, advancing the CFB8 feedback register.
    pub fn decrypt(&mut self, data: &mut [u8]) {
        self.apply(data, false);
    }

    fn apply(&mut self, data: &mut [u8], encrypting: bool) {
        for byte in data.iter_mut() {
            let mut block = GenericArray::from(self.iv);
            self.cipher.encrypt_block(&mut block);
            let keystream = block.first().copied().unwrap_or(0);
            let input = *byte;
            let output = input ^ keystream;
            // Feedback register shifts left by one byte and appends the
            // ciphertext byte (output when encrypting, input when decrypting).
            self.iv.copy_within(1.., 0);
            if let Some(last) = self.iv.get_mut(15) {
                *last = if encrypting { output } else { input };
            }
            *byte = output;
        }
    }
}

/// Server-side RSA identity used by online-mode logins.
pub struct AuthContext {
    private_key: RsaPrivateKey,
    public_key_der: Vec<u8>,
    server_id: String,
}

impl fmt::Debug for AuthContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthContext")
            .field("public_key_der_len", &self.public_key_der.len())
            .field("server_id", &self.server_id)
            .finish_non_exhaustive()
    }
}

/// Decrypted, validated shared secret plus the hash queried against Mojang.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedEncryption {
    pub shared_secret: [u8; SHARED_SECRET_LEN],
    pub server_hash: String,
}

impl AuthContext {
    /// Generate the per-process RSA keypair and export its SPKI DER key.
    ///
    /// Call from a blocking context (the server does this in `spawn_blocking`).
    pub fn generate() -> Result<Self, String> {
        let mut rng = rand::rngs::OsRng;
        let private_key = RsaPrivateKey::new(&mut rng, RSA_KEY_BITS)
            .map_err(|err| format!("failed to generate RSA keypair: {err}"))?;
        let public_key = RsaPublicKey::from(&private_key);
        let public_document = public_key
            .to_public_key_der()
            .map_err(|err| format!("failed to encode RSA public key: {err}"))?;
        Ok(Self {
            private_key,
            public_key_der: public_document.as_bytes().to_vec(),
            // Modern vanilla sends an empty server id string.
            server_id: String::new(),
        })
    }

    /// Server id string included in Encryption Request and the login hash.
    #[must_use]
    pub fn server_id(&self) -> &str {
        &self.server_id
    }

    /// X.509 `SubjectPublicKeyInfo` DER bytes sent in Encryption Request.
    #[must_use]
    pub fn public_key_der(&self) -> &[u8] {
        &self.public_key_der
    }

    /// Decrypt Encryption Response and verify the echoed token.
    pub fn decrypt_response(
        &self,
        expected_token: &[u8; 4],
        response: &EncryptionResponse,
    ) -> Result<VerifiedEncryption, String> {
        let secret = self
            .private_key
            .decrypt(Pkcs1v15Encrypt, &response.shared_secret)
            .map_err(|_| "failed to decrypt shared secret".to_owned())?;
        let token = self
            .private_key
            .decrypt(Pkcs1v15Encrypt, &response.verify_token)
            .map_err(|_| "failed to decrypt verify token".to_owned())?;
        let shared_secret: [u8; SHARED_SECRET_LEN] = secret
            .as_slice()
            .try_into()
            .map_err(|_| "invalid shared secret length".to_owned())?;
        if token.as_slice() != expected_token {
            return Err("verify token mismatch".to_owned());
        }
        let server_hash = server_hash(&self.server_id, &shared_secret, &self.public_key_der);
        Ok(VerifiedEncryption {
            shared_secret,
            server_hash,
        })
    }
}

/// Minecraft's login hash: SHA-1 of `server_id || shared_secret || public_key`.
///
/// The digest is interpreted as a signed big-endian two's-complement integer
/// and rendered as lowercase hexadecimal (with a leading `-` for negative
/// values), matching Java's `BigInteger.toString(16)`.
#[must_use]
pub fn server_hash(server_id: &str, shared_secret: &[u8], public_key_der: &[u8]) -> String {
    let mut hasher = Sha1::new();
    hasher.update(server_id.as_bytes());
    hasher.update(shared_secret);
    hasher.update(public_key_der);
    let digest = hasher.finalize();
    format_signed_sha1(digest.as_slice())
}

fn format_signed_sha1(digest: &[u8]) -> String {
    use std::fmt::Write as _;

    let negative = digest.first().is_some_and(|byte| byte & 0x80 != 0);
    let mut magnitude = digest.to_vec();
    if negative {
        for byte in &mut magnitude {
            *byte = !*byte;
        }
        for byte in magnitude.iter_mut().rev() {
            let (next, carry) = byte.overflowing_add(1);
            *byte = next;
            if !carry {
                break;
            }
        }
    }
    let mut out = String::with_capacity(digest.len().saturating_mul(2).saturating_add(1));
    if negative {
        out.push('-');
    }
    match magnitude.iter().position(|&byte| byte != 0) {
        None => out.push('0'),
        Some(start) => {
            for (index, byte) in magnitude.iter().enumerate().skip(start) {
                if index == start {
                    let _ = write!(out, "{byte:x}");
                } else {
                    let _ = write!(out, "{byte:02x}");
                }
            }
        }
    }
    out
}

/// Verified Mojang game profile returned by `hasJoined`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthenticatedProfile {
    pub uuid: Uuid,
    pub username: String,
    pub properties: Vec<Property>,
}

#[derive(Debug, Deserialize)]
struct SessionProfileResponse {
    id: String,
    name: String,
    #[serde(default)]
    properties: Vec<SessionPropertyResponse>,
}

#[derive(Debug, Deserialize)]
struct SessionPropertyResponse {
    name: String,
    value: String,
    #[serde(default)]
    signature: Option<String>,
}

/// Query the Mojang session server's `hasJoined` endpoint.
///
/// This function performs blocking network I/O and must only be called from a
/// blocking thread (`tokio::task::spawn_blocking`).
pub fn verify_session(
    session_server_url: &str,
    username: &str,
    server_hash: &str,
) -> Result<AuthenticatedProfile, String> {
    let base = session_server_url.trim_end_matches('/');
    let url =
        format!("{base}/session/minecraft/hasJoined?username={username}&serverId={server_hash}");
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(CONNECT_TIMEOUT)
        .timeout(REQUEST_TIMEOUT)
        .build();
    let response = match agent.get(&url).call() {
        Ok(response) => response,
        Err(ureq::Error::Status(code, _)) => {
            return Err(format!("authentication server returned HTTP {code}"));
        }
        Err(ureq::Error::Transport(err)) => {
            return Err(format!("authentication server unreachable: {err}"));
        }
    };
    match response.status() {
        200 => {}
        204 => return Err("Failed to verify username!".to_owned()),
        code => return Err(format!("authentication server returned HTTP {code}")),
    }

    let mut body = Vec::new();
    let limit = u64::try_from(MAX_SESSION_RESPONSE_BYTES)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    response
        .into_reader()
        .take(limit)
        .read_to_end(&mut body)
        .map_err(|err| format!("failed to read authentication response: {err}"))?;
    if body.len() > MAX_SESSION_RESPONSE_BYTES {
        return Err("authentication response too large".to_owned());
    }
    let parsed: SessionProfileResponse = serde_json::from_slice(&body)
        .map_err(|err| format!("invalid authentication response: {err}"))?;

    if !parsed.name.eq_ignore_ascii_case(username) || !is_valid_username(&parsed.name) {
        return Err("authentication response name mismatch".to_owned());
    }
    let uuid = Uuid::parse_str(parsed.id.trim())
        .map_err(|_| "invalid profile uuid in authentication response".to_owned())?;
    if uuid.is_nil() {
        return Err("nil profile uuid in authentication response".to_owned());
    }
    if parsed.properties.len() > MAX_PROPERTIES {
        return Err("too many profile properties in authentication response".to_owned());
    }
    let mut properties = Vec::with_capacity(parsed.properties.len());
    for property in parsed.properties {
        if property.name.chars().count() > MAX_PROPERTY_NAME_CHARS
            || property.value.chars().count() > MAX_PROPERTY_VALUE_CHARS
        {
            return Err("profile property exceeds protocol limits".to_owned());
        }
        if property
            .signature
            .as_ref()
            .is_some_and(|sig| sig.chars().count() > MAX_PROPERTY_SIGNATURE_CHARS)
        {
            return Err("profile property signature exceeds protocol limits".to_owned());
        }
        properties.push(Property {
            name: property.name,
            value: property.value,
            signature: property.signature,
        });
    }
    Ok(AuthenticatedProfile {
        uuid,
        username: parsed.name,
        properties,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use mc_protocol::packets::login::EncryptionRequest;
    use rsa::pkcs8::DecodePublicKey;

    #[test]
    fn cfb8_matches_nist_aes128_vector() {
        let key: [u8; 16] = [
            0x2b, 0x7e, 0x15, 0x16, 0x28, 0xae, 0xd2, 0xa6, 0xab, 0xf7, 0x15, 0x88, 0x09, 0xcf,
            0x4f, 0x3c,
        ];
        let plaintext = hex(
            "6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e51\
             30c81c46a35ce411e5fbc1191a0a52eff69f2445df4f9b17ad2b417be66c3710",
        );
        let expected = hex(
            "3b79424c9c0dd436bace9e0ed4586a4f32b9ded50ae3ba69d472e88267fb5052\
             70cbad1e257691f7c47c5038297edda32ff26d0ed19174096161ecc14086dd62",
        );
        let mut cipher = Cfb8::new(&key);
        // NIST IV is 000102...0f, while Minecraft initialises IV = key. Verify
        // both the standard vector (using explicit IV) and the shared-key path.
        cipher.iv = [
            0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d,
            0x0e, 0x0f,
        ];
        let mut encrypted = plaintext.clone();
        cipher.encrypt(&mut encrypted);
        assert_eq!(encrypted, expected);

        let mut decipher = Cfb8::new(&key);
        decipher.iv = [
            0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d,
            0x0e, 0x0f,
        ];
        decipher.decrypt(&mut encrypted);
        assert_eq!(encrypted, plaintext);

        // Minecraft uses IV = key on both sides.
        let mut client = Cfb8::new(&key);
        let mut server = Cfb8::new(&key);
        let mut data = b"minecraft-stream".to_vec();
        client.encrypt(&mut data);
        server.decrypt(&mut data);
        assert_eq!(&data, b"minecraft-stream");
    }

    #[test]
    fn signed_sha1_matches_notchian_examples() {
        let digest = |message: &[u8]| {
            let mut hasher = Sha1::new();
            hasher.update(message);
            let out = hasher.finalize();
            format_signed_sha1(out.as_slice())
        };
        assert_eq!(digest(b"Notch"), "4ed1f46bbe04bc756bcb17c0c7ce3e4632f06a48");
        assert_eq!(digest(b"jeb_"), "-7c9d5b0044c130109a5d7b5fb5c317c02b4e28c1");
        assert_eq!(digest(b"simon"), "88e16a1019277b15d58faf0541e11910eb756f6");
    }

    #[test]
    fn server_hash_matches_reference_order() {
        assert_eq!(
            server_hash("test", b"secret", b"key"),
            "714a13f7d8d5bfb79725e60ff0f68f663cdb7a45"
        );
    }

    #[test]
    fn auth_context_round_trips_encrypted_response() {
        let auth = AuthContext::generate().unwrap();
        assert_eq!(auth.server_id(), "");
        let public_key = RsaPublicKey::from_public_key_der(auth.public_key_der()).unwrap();
        let token = [0x11u8, 0x22, 0x33, 0x44];
        let shared_secret = [0x5au8; SHARED_SECRET_LEN];
        let mut rng = rand::thread_rng();
        let response = EncryptionResponse {
            shared_secret: public_key
                .encrypt(&mut rng, Pkcs1v15Encrypt, &shared_secret)
                .unwrap(),
            verify_token: public_key
                .encrypt(&mut rng, Pkcs1v15Encrypt, &token)
                .unwrap(),
        };
        let verified = auth.decrypt_response(&token, &response).unwrap();
        assert_eq!(verified.shared_secret, shared_secret);
        assert_eq!(
            verified.server_hash,
            server_hash("", &shared_secret, auth.public_key_der())
        );

        let wrong = [0u8; 4];
        assert!(auth.decrypt_response(&wrong, &response).is_err());

        let request = EncryptionRequest {
            server_id: auth.server_id().to_owned(),
            public_key: auth.public_key_der().to_vec(),
            verify_token: token.to_vec(),
            should_authenticate: true,
        };
        let request_body = request.encode();
        let (request_id, request_payload) =
            mc_protocol::packets::split_packet(&request_body).unwrap();
        assert_eq!(request_id, EncryptionRequest::ID);
        assert_eq!(EncryptionRequest::decode(request_payload).unwrap(), request);
        // 1024-bit RSA SPKI DER fits the Encryption Request key cap.
        assert!(
            request.public_key.len()
                <= mc_protocol::packets::login::MAX_ENCRYPTION_PUBLIC_KEY_BYTES
        );
    }

    fn hex(text: &str) -> Vec<u8> {
        let cleaned: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        (0..cleaned.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&cleaned[index..index + 2], 16).unwrap())
            .collect()
    }
}
