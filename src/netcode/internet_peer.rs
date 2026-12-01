//! Manual out-of-band peer descriptor exchange and cryptographic X25519 peer identities.
//!
//! Used by Phase 5C-1 developer/test workflows to exchange public connection information
//! without signaling servers, private keys, or asset payloads.

use crate::netcode::handshake::{BUILD_COMPAT_ID, INPUT_PROTOCOL_VERSION};
use crate::netcode::lan_session::LanPlayerRole;
use crate::netcode::transport_abstraction::{IceCandidate, TransportAddressSet};
use crate::simulation::MATCH_STATE_VERSION;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::net::SocketAddr;
use std::time::{SystemTime, UNIX_EPOCH};

pub const NOISE_PATTERN: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";
pub const INTERNET_CONN_PROTOCOL_VERSION: u16 = 1;
pub const ICE_CONN_PROTOCOL_VERSION: u16 = 2;
pub const DESCRIPTOR_PREFIX: &str = "BVN5C1:";
pub const ICE_DESCRIPTOR_PREFIX: &str = "BVN5C2:";
pub const MAX_DESCRIPTOR_TEXT_BYTES: usize = 4096;
pub const MAX_DESCRIPTOR_CANDIDATES: usize = 8;
pub const DEFAULT_DESCRIPTOR_TTL_SECS: u64 = 1800;
pub const MAX_DESCRIPTOR_TTL_SECS: u64 = 86_400;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum InternetRole {
    Host,
    Guest,
}

impl InternetRole {
    pub fn as_lan_role(self) -> LanPlayerRole {
        match self {
            Self::Host => LanPlayerRole::Host,
            Self::Guest => LanPlayerRole::Guest,
        }
    }

    pub fn from_lan_role(role: LanPlayerRole) -> Self {
        match role {
            LanPlayerRole::Host => Self::Host,
            LanPlayerRole::Guest => Self::Guest,
        }
    }
}

/// 32-byte X25519 static public key identifying a peer for a session/connection.
#[derive(Copy, Clone, PartialEq, Eq, Hash)]
pub struct PeerPublicIdentity(pub [u8; 32]);

impl PeerPublicIdentity {
    pub fn to_hex(self) -> String {
        encode_hex(&self.0)
    }

    pub fn short_fingerprint(self) -> String {
        encode_hex(&self.0[..6])
    }

    pub fn from_hex(hex_str: &str) -> Result<Self, String> {
        let raw = decode_hex_32(hex_str)?;
        Ok(Self(raw))
    }

    /// Constant-time comparison avoiding branch timing leaks on key checks.
    pub fn ct_eq(&self, other: &[u8]) -> bool {
        if other.len() != 32 {
            return false;
        }
        let mut diff = 0u8;
        for (a, b) in self.0.iter().zip(other.iter()) {
            diff |= a ^ b;
        }
        diff == 0
    }
}

impl fmt::Debug for PeerPublicIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PeerPublicIdentity({})", self.short_fingerprint())
    }
}

/// Session-specific X25519 static keypair backed by Noise (`snow`) + OS CSPRNG (`getrandom`).
/// Never implements `Serialize` and redacts private key material in `Debug`/`Drop`.
#[derive(Clone)]
pub struct PeerIdentityKeypair {
    public: PeerPublicIdentity,
    private: [u8; 32],
}

impl PeerIdentityKeypair {
    pub fn generate() -> Result<Self, String> {
        let params: snow::params::NoiseParams = NOISE_PATTERN
            .parse()
            .map_err(|e| format!("noise params parse: {e}"))?;
        let kp = snow::Builder::new(params)
            .generate_keypair()
            .map_err(|e| format!("x25519 keygen failed: {e}"))?;
        let mut public = [0u8; 32];
        let mut private = [0u8; 32];
        if kp.public.len() != 32 || kp.private.len() != 32 {
            return Err(format!(
                "unexpected X25519 key length pub={} priv={}",
                kp.public.len(),
                kp.private.len()
            ));
        }
        public.copy_from_slice(&kp.public);
        private.copy_from_slice(&kp.private);
        Ok(Self {
            public: PeerPublicIdentity(public),
            private,
        })
    }

    pub fn from_bytes(private_key: [u8; 32], public_key: [u8; 32]) -> Self {
        Self {
            public: PeerPublicIdentity(public_key),
            private: private_key,
        }
    }

    pub fn public_identity(&self) -> PeerPublicIdentity {
        self.public
    }

    pub fn public_key_bytes(&self) -> &[u8; 32] {
        &self.public.0
    }

    pub(crate) fn private_key_bytes(&self) -> &[u8; 32] {
        &self.private
    }
}

impl fmt::Debug for PeerIdentityKeypair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PeerIdentityKeypair")
            .field("public", &self.public.short_fingerprint())
            .field("private", &"[REDACTED]")
            .finish()
    }
}

impl Drop for PeerIdentityKeypair {
    fn drop(&mut self) {
        // Explicit volatile scrub of ephemeral/session static private scalar on drop.
        for b in &mut self.private {
            unsafe {
                std::ptr::write_volatile(b, 0);
            }
        }
        std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
    }
}

/// Generate a non-zero cryptographic connection identifier using OS CSPRNG (`getrandom`).
pub fn generate_secure_connection_id() -> Result<u64, String> {
    let mut bytes = [0u8; 8];
    for _ in 0..8 {
        getrandom::fill(&mut bytes).map_err(|e| format!("CSPRNG failed: {e}"))?;
        let val = u64::from_le_bytes(bytes);
        if val != 0 {
            return Ok(val);
        }
    }
    Err("CSPRNG returned zero repeatedly".to_string())
}

pub fn current_unix_timestamp_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Out-of-band developer connection descriptor exchanged manually between Host and Guest.
/// Supports both `BVN5C1:` (v1 direct endpoint) and `BVN5C2:` (v2 STUN/ICE candidates + creds).
/// Contains zero private keys, zero asset payloads, and zero telemetry.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerConnectionDescriptor {
    pub protocol_version: u16,
    pub build_compat: String,
    pub sim_version: u32,
    pub input_protocol_version: u16,
    pub connection_id: u64,
    #[serde(default)]
    pub connection_generation: u32,
    pub role: InternetRole,
    pub endpoint: String,
    pub public_key_hex: String,
    pub created_unix_s: u64,
    pub expires_unix_s: Option<u64>,
    #[serde(default)]
    pub ice_ufrag: Option<String>,
    #[serde(default)]
    pub ice_pwd: Option<String>,
    #[serde(default)]
    pub ice_candidates: Vec<IceCandidate>,
    #[serde(default)]
    pub sdp_candidates: Vec<String>,
}

impl fmt::Debug for PeerConnectionDescriptor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PeerConnectionDescriptor")
            .field("protocol_version", &self.protocol_version)
            .field("connection_id", &self.connection_id)
            .field("connection_generation", &self.connection_generation)
            .field("role", &self.role)
            .field("endpoint", &self.endpoint)
            .field("ice_ufrag", &self.ice_ufrag.as_ref().map(|_| "[REDACTED]"))
            .field("ice_pwd", &self.ice_pwd.as_ref().map(|_| "[REDACTED]"))
            .field("candidate_count", &self.ice_candidates.len())
            .finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidatedPeerDescriptor {
    pub connection_id: u64,
    pub connection_generation: u32,
    pub role: InternetRole,
    pub endpoint: SocketAddr,
    pub public_identity: PeerPublicIdentity,
    pub expires_unix_s: Option<u64>,
    pub ice_ufrag: Option<String>,
    pub ice_pwd: Option<String>,
    pub ice_candidates: Vec<IceCandidate>,
    pub sdp_candidates: Vec<String>,
}

impl PeerConnectionDescriptor {
    pub fn build(
        connection_id: u64,
        role: InternetRole,
        endpoint: SocketAddr,
        public_identity: PeerPublicIdentity,
        ttl_secs: Option<u64>,
        ice_candidates: Vec<IceCandidate>,
    ) -> Result<Self, String> {
        if connection_id == 0 {
            return Err("connection_id cannot be 0".to_string());
        }
        if ice_candidates.len() > MAX_DESCRIPTOR_CANDIDATES {
            return Err(format!(
                "candidate count {} exceeds MAX_DESCRIPTOR_CANDIDATES {}",
                ice_candidates.len(),
                MAX_DESCRIPTOR_CANDIDATES
            ));
        }
        TransportAddressSet::validate_remote_candidate(endpoint).map_err(|e| e.to_string())?;
        let now = current_unix_timestamp_secs();
        let expires_unix_s = match ttl_secs {
            Some(0) => return Err("descriptor TTL cannot be 0 seconds".to_string()),
            Some(ttl) if ttl > MAX_DESCRIPTOR_TTL_SECS => {
                return Err(format!(
                    "descriptor TTL {ttl}s exceeds limit {MAX_DESCRIPTOR_TTL_SECS}s"
                ))
            }
            Some(ttl) => Some(now.saturating_add(ttl)),
            None => None,
        };
        let desc = Self {
            protocol_version: INTERNET_CONN_PROTOCOL_VERSION,
            build_compat: BUILD_COMPAT_ID.to_string(),
            sim_version: MATCH_STATE_VERSION,
            input_protocol_version: INPUT_PROTOCOL_VERSION,
            connection_id,
            connection_generation: 0,
            role,
            endpoint: endpoint.to_string(),
            public_key_hex: public_identity.to_hex(),
            created_unix_s: now,
            expires_unix_s,
            ice_ufrag: None,
            ice_pwd: None,
            ice_candidates,
            sdp_candidates: Vec::new(),
        };
        let encoded = desc.encode_compact()?;
        if encoded.len() > MAX_DESCRIPTOR_TEXT_BYTES {
            return Err(format!(
                "descriptor length {} exceeds MAX_DESCRIPTOR_TEXT_BYTES {}",
                encoded.len(),
                MAX_DESCRIPTOR_TEXT_BYTES
            ));
        }
        Ok(desc)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build_ice(
        connection_id: u64,
        connection_generation: u32,
        role: InternetRole,
        primary_endpoint: SocketAddr,
        public_identity: PeerPublicIdentity,
        ttl_secs: Option<u64>,
        ice_ufrag: String,
        ice_pwd: String,
        ice_candidates: Vec<IceCandidate>,
        sdp_candidates: Vec<String>,
    ) -> Result<Self, String> {
        if connection_id == 0 {
            return Err("connection_id cannot be 0".to_string());
        }
        if ice_ufrag.trim().len() < 4 || ice_pwd.trim().len() < 16 {
            return Err("invalid ICE credentials (too short)".to_string());
        }
        if ice_candidates.is_empty() || ice_candidates.len() > MAX_DESCRIPTOR_CANDIDATES {
            return Err(format!(
                "ICE descriptor requires 1..={MAX_DESCRIPTOR_CANDIDATES} candidates"
            ));
        }
        if sdp_candidates.len() > MAX_DESCRIPTOR_CANDIDATES {
            return Err(format!(
                "SDP candidate list exceeds {MAX_DESCRIPTOR_CANDIDATES}"
            ));
        }
        TransportAddressSet::validate_remote_candidate(primary_endpoint)
            .map_err(|e| e.to_string())?;
        for c in &ice_candidates {
            TransportAddressSet::validate_remote_candidate(c.address).map_err(|e| e.to_string())?;
        }
        let now = current_unix_timestamp_secs();
        let expires_unix_s = match ttl_secs {
            Some(0) => return Err("descriptor TTL cannot be 0 seconds".to_string()),
            Some(ttl) if ttl > MAX_DESCRIPTOR_TTL_SECS => {
                return Err(format!(
                    "descriptor TTL {ttl}s exceeds limit {MAX_DESCRIPTOR_TTL_SECS}s"
                ))
            }
            Some(ttl) => Some(now.saturating_add(ttl)),
            None => None,
        };
        let desc = Self {
            protocol_version: ICE_CONN_PROTOCOL_VERSION,
            build_compat: BUILD_COMPAT_ID.to_string(),
            sim_version: MATCH_STATE_VERSION,
            input_protocol_version: INPUT_PROTOCOL_VERSION,
            connection_id,
            connection_generation,
            role,
            endpoint: primary_endpoint.to_string(),
            public_key_hex: public_identity.to_hex(),
            created_unix_s: now,
            expires_unix_s,
            ice_ufrag: Some(ice_ufrag),
            ice_pwd: Some(ice_pwd),
            ice_candidates,
            sdp_candidates,
        };
        let encoded = desc.encode_compact()?;
        if encoded.len() > MAX_DESCRIPTOR_TEXT_BYTES {
            return Err(format!(
                "ICE descriptor length {} exceeds MAX_DESCRIPTOR_TEXT_BYTES {}",
                encoded.len(),
                MAX_DESCRIPTOR_TEXT_BYTES
            ));
        }
        Ok(desc)
    }

    pub fn prefix_for_version(&self) -> &'static str {
        if self.protocol_version >= ICE_CONN_PROTOCOL_VERSION {
            ICE_DESCRIPTOR_PREFIX
        } else {
            DESCRIPTOR_PREFIX
        }
    }

    pub fn encode_compact(&self) -> Result<String, String> {
        let json = serde_json::to_string(self).map_err(|e| format!("descriptor encode: {e}"))?;
        let out = format!("{}{json}", self.prefix_for_version());
        if out.len() > MAX_DESCRIPTOR_TEXT_BYTES {
            return Err(format!(
                "encoded descriptor size {} exceeds limit {}",
                out.len(),
                MAX_DESCRIPTOR_TEXT_BYTES
            ));
        }
        Ok(out)
    }

    pub fn encode_pretty_json(&self) -> Result<String, String> {
        let json =
            serde_json::to_string_pretty(self).map_err(|e| format!("descriptor encode: {e}"))?;
        if json.len() > MAX_DESCRIPTOR_TEXT_BYTES {
            return Err(format!(
                "pretty descriptor size {} exceeds limit {}",
                json.len(),
                MAX_DESCRIPTOR_TEXT_BYTES
            ));
        }
        Ok(json)
    }

    /// Parse `"BVN5C1:{...}"`, `"BVN5C2:{...}"` or plain JSON object, enforcing strict byte cap.
    pub fn decode_str(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("empty peer connection descriptor".to_string());
        }
        if trimmed.len() > MAX_DESCRIPTOR_TEXT_BYTES {
            return Err(format!(
                "peer descriptor exceeds maximum length ({} > {MAX_DESCRIPTOR_TEXT_BYTES} bytes)",
                trimmed.len()
            ));
        }
        let json_body = trimmed
            .strip_prefix(ICE_DESCRIPTOR_PREFIX)
            .or_else(|| trimmed.strip_prefix(DESCRIPTOR_PREFIX))
            .unwrap_or(trimmed);
        serde_json::from_str::<Self>(json_body)
            .map_err(|e| format!("invalid peer descriptor JSON: {e}"))
    }

    pub fn validate_for_connect(
        &self,
        expected_role: Option<InternetRole>,
        now_unix_s: u64,
    ) -> Result<ValidatedPeerDescriptor, String> {
        if self.protocol_version != INTERNET_CONN_PROTOCOL_VERSION
            && self.protocol_version != ICE_CONN_PROTOCOL_VERSION
        {
            return Err(format!(
                "unsupported connection protocol version {} (expected {} or {})",
                self.protocol_version, INTERNET_CONN_PROTOCOL_VERSION, ICE_CONN_PROTOCOL_VERSION
            ));
        }
        if self.build_compat != BUILD_COMPAT_ID {
            return Err(format!(
                "incompatible build '{}' (expected '{}')",
                self.build_compat, BUILD_COMPAT_ID
            ));
        }
        if self.sim_version != MATCH_STATE_VERSION {
            return Err(format!(
                "incompatible sim_version {} (expected {})",
                self.sim_version, MATCH_STATE_VERSION
            ));
        }
        if self.input_protocol_version != INPUT_PROTOCOL_VERSION {
            return Err(format!(
                "incompatible input_protocol_version {} (expected {})",
                self.input_protocol_version, INPUT_PROTOCOL_VERSION
            ));
        }
        if self.connection_id == 0 {
            return Err("descriptor connection_id cannot be 0".to_string());
        }
        if self.ice_candidates.len() > MAX_DESCRIPTOR_CANDIDATES
            || self.sdp_candidates.len() > MAX_DESCRIPTOR_CANDIDATES
        {
            return Err(format!(
                "descriptor candidate list exceeds {MAX_DESCRIPTOR_CANDIDATES}"
            ));
        }
        if let Some(exp_role) = expected_role {
            if self.role != exp_role {
                return Err(format!(
                    "descriptor role mismatch: expected {:?}, got {:?}",
                    exp_role, self.role
                ));
            }
        }
        if let Some(exp) = self.expires_unix_s {
            if exp == 0 || now_unix_s > exp {
                return Err(format!(
                    "connection descriptor expired (now={now_unix_s} > expires={exp})"
                ));
            }
        }
        let parsed_addr: SocketAddr = self
            .endpoint
            .trim()
            .parse()
            .map_err(|e| format!("invalid descriptor endpoint '{}': {e}", self.endpoint))?;
        let endpoint = TransportAddressSet::validate_remote_candidate(parsed_addr)
            .map_err(|e| e.to_string())?;
        for c in &self.ice_candidates {
            TransportAddressSet::validate_remote_candidate(c.address).map_err(|e| e.to_string())?;
        }
        let public_identity = PeerPublicIdentity::from_hex(&self.public_key_hex)?;
        Ok(ValidatedPeerDescriptor {
            connection_id: self.connection_id,
            connection_generation: self.connection_generation,
            role: self.role,
            endpoint,
            public_identity,
            expires_unix_s: self.expires_unix_s,
            ice_ufrag: self.ice_ufrag.clone(),
            ice_pwd: self.ice_pwd.clone(),
            ice_candidates: self.ice_candidates.clone(),
            sdp_candidates: self.sdp_candidates.clone(),
        })
    }

    pub fn validate_for_ice_connect(
        &self,
        expected_role: Option<InternetRole>,
        expected_generation: Option<u32>,
        now_unix_s: u64,
    ) -> Result<ValidatedPeerDescriptor, String> {
        if self.protocol_version < ICE_CONN_PROTOCOL_VERSION {
            return Err(format!(
                "ICE connection requires descriptor protocol version >= {} (got {})",
                ICE_CONN_PROTOCOL_VERSION, self.protocol_version
            ));
        }
        let validated = self.validate_for_connect(expected_role, now_unix_s)?;
        if let Some(exp_gen) = expected_generation {
            if validated.connection_generation != exp_gen {
                return Err(format!(
                    "stale or mismatched connection generation {} != expected {exp_gen}",
                    validated.connection_generation
                ));
            }
        }
        let Some(ref ufrag) = validated.ice_ufrag else {
            return Err("ICE descriptor missing ice_ufrag".to_string());
        };
        let Some(ref pwd) = validated.ice_pwd else {
            return Err("ICE descriptor missing ice_pwd".to_string());
        };
        if ufrag.trim().len() < 4 || pwd.trim().len() < 16 {
            return Err("ICE descriptor contains invalid/weak credentials".to_string());
        }
        if validated.ice_candidates.is_empty() && validated.sdp_candidates.is_empty() {
            return Err("ICE descriptor contains zero candidates".to_string());
        }
        Ok(validated)
    }
}

pub fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub fn decode_hex_32(input: &str) -> Result<[u8; 32], String> {
    let trimmed = input.trim();
    if trimmed.len() != 64 {
        return Err(format!(
            "public key hex must be 64 characters (got {})",
            trimmed.len()
        ));
    }
    let bytes = trimmed.as_bytes();
    let mut out = [0u8; 32];
    for i in 0..32 {
        let hi = hex_nibble(bytes[i * 2])?;
        let lo = hex_nibble(bytes[i * 2 + 1])?;
        out[i] = (hi << 4) | lo;
    }
    Ok(out)
}

fn hex_nibble(b: u8) -> Result<u8, String> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(format!("invalid hex character '{}'", b as char)),
    }
}
