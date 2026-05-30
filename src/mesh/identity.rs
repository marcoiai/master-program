use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Destination {
    Direct,
    Broadcast,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransmissionProfile {
    pub id: String,
    pub intentional_artifacts: bool,
    pub budget_class: String,
    pub target_fps: u16,
    pub target_video_kbps: u32,
    pub max_video_kbps: u32,
    pub audio_mode: String,
    #[serde(default)]
    pub visual_masking: Vec<String>,
}

impl TransmissionProfile {
    pub fn clean_arcade() -> Self {
        Self {
            id: "clean_arcade".to_string(),
            intentional_artifacts: false,
            budget_class: "medium".to_string(),
            target_fps: 30,
            target_video_kbps: 1800,
            max_video_kbps: 2600,
            audio_mode: "stereo".to_string(),
            visual_masking: vec![],
        }
    }

    pub fn pirate_broadcast() -> Self {
        Self {
            id: "pirate_broadcast".to_string(),
            intentional_artifacts: true,
            budget_class: "low".to_string(),
            target_fps: 18,
            target_video_kbps: 900,
            max_video_kbps: 1400,
            audio_mode: "mono_or_off".to_string(),
            visual_masking: vec![
                "scanlines".to_string(),
                "color_crawl".to_string(),
                "jitter".to_string(),
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransportEndpoint {
    pub kind: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub metadata: Value,
}

impl TransportEndpoint {
    pub fn http(url: impl Into<String>) -> Self {
        Self {
            kind: "local_http".to_string(),
            status: "registered".to_string(),
            url: Some(url.into()),
            metadata: Value::Null,
        }
    }

    pub fn unavailable(kind: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            status: "unavailable".to_string(),
            url: None,
            metadata: Value::Null,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeIdentity {
    pub node_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub known_transports: Vec<TransportEndpoint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_seen: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transmission_profile: Option<TransmissionProfile>,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub metadata: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerTelemetry {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rtt_ms: Option<u128>,
    pub ack_delay_ms: u128,
    pub queue_depth: usize,
    pub dropped_messages: u64,
    pub retransmit_count: u64,
    pub rate_limited_count: u64,
}

impl Default for PeerTelemetry {
    fn default() -> Self {
        Self {
            rtt_ms: None,
            ack_delay_ms: 0,
            queue_depth: 0,
            dropped_messages: 0,
            retransmit_count: 0,
            rate_limited_count: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerIdentity {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    pub status: String,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub transports: Vec<TransportEndpoint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_seen: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<u128>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_transport: Option<String>,
    pub escalation_state: String,
    pub telemetry: PeerTelemetry,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transmission_profile: Option<TransmissionProfile>,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub metadata: Value,
}

impl PeerIdentity {
    pub fn registered_http(id: impl Into<String>, url: impl Into<String>) -> Self {
        let url = url.into();
        Self {
            id: id.into(),
            display_name: None,
            url: Some(url.clone()),
            status: "registered".to_string(),
            capabilities: vec!["core.ping".to_string(), "mesh.control".to_string()],
            transports: vec![TransportEndpoint::http(url)],
            last_seen: None,
            latency_ms: None,
            last_transport: None,
            escalation_state: "normal".to_string(),
            telemetry: PeerTelemetry::default(),
            transmission_profile: Some(TransmissionProfile::clean_arcade()),
            metadata: Value::Null,
        }
    }

    pub fn registered_stub(id: impl Into<String>, kind: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            display_name: None,
            url: None,
            status: "registered".to_string(),
            capabilities: vec!["mesh.control".to_string()],
            transports: vec![TransportEndpoint::unavailable(kind)],
            last_seen: None,
            latency_ms: None,
            last_transport: None,
            escalation_state: "normal".to_string(),
            telemetry: PeerTelemetry::default(),
            transmission_profile: Some(TransmissionProfile::pirate_broadcast()),
            metadata: Value::Null,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeshPeer {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    pub status: String,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub transports: Vec<TransportEndpoint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_seen: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<u128>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_transport: Option<String>,
    pub escalation_state: String,
    pub telemetry: PeerTelemetry,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transmission_profile: Option<TransmissionProfile>,
}

impl From<PeerIdentity> for MeshPeer {
    fn from(peer: PeerIdentity) -> Self {
        Self {
            id: peer.id,
            display_name: peer.display_name,
            url: peer.url,
            status: peer.status,
            capabilities: peer.capabilities,
            transports: peer.transports,
            last_seen: peer.last_seen,
            latency_ms: peer.latency_ms,
            last_transport: peer.last_transport,
            escalation_state: peer.escalation_state,
            telemetry: peer.telemetry,
            transmission_profile: peer.transmission_profile,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterPeerRequest {
    pub id: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub transport: Option<String>,
    #[serde(default)]
    pub transports: Vec<TransportEndpoint>,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub transmission_profile: Option<TransmissionProfile>,
    #[serde(default)]
    pub metadata: Value,
}
