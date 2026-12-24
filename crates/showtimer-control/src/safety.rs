use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditDirection {
    Inbound,
    Outbound,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditSeverity {
    Info,
    Warn,
    Error,
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditEntry {
    pub id: u64,
    pub timestamp_utc_ms: i64,
    pub direction: AuditDirection,
    pub protocol: String,
    pub severity: AuditSeverity,
    pub summary: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockReason {
    OutputsDisarmed,
    RehearsalModeSuppressed,
    DebouncedCooldown,
    LoopDetected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutboundGateDecision {
    AllowLive,
    AllowTestMode,
    Blocked(BlockReason),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdapterHealth {
    Disabled,
    Connecting,
    Listening,
    Connected,
    Degraded,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdapterStatus {
    pub id: String,
    pub name: String,
    pub direction: AuditDirection,
    pub protocol: String,
    pub health: AdapterHealth,
    pub endpoint: Option<String>,
    pub packets_in: u64,
    pub packets_out: u64,
    pub last_activity_utc_ms: Option<i64>,
    pub last_message: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlStatusSnapshot {
    pub outputs_armed: bool,
    pub test_mode: bool,
    pub suppress_in_rehearsal: bool,
    pub adapters: Vec<AdapterStatus>,
    pub active_dmx_universes: Vec<u16>,
}

struct LoopFingerprint {
    protocol: String,
    signature: String,
    sent_utc_ms: i64,
}

/// Central safety interlock enforcing Master Outputs Armed, Test Mode, Rehearsal suppression,
/// per-cue anti-bounce cooldowns, self-loop packet rejection, and structured audit logging.
pub struct SafetyController {
    outputs_armed: AtomicBool,
    test_mode: AtomicBool,
    suppress_in_rehearsal: AtomicBool,
    cooldown_map: Mutex<HashMap<Uuid, i64>>,
    loop_cache: Mutex<VecDeque<LoopFingerprint>>,
    audit_ring: Mutex<VecDeque<AuditEntry>>,
    next_audit_id: Mutex<u64>,
    max_audit_entries: usize,
}

impl SafetyController {
    pub fn new(start_disarmed: bool, suppress_in_rehearsal: bool) -> Self {
        Self {
            outputs_armed: AtomicBool::new(!start_disarmed),
            test_mode: AtomicBool::new(false),
            suppress_in_rehearsal: AtomicBool::new(suppress_in_rehearsal),
            cooldown_map: Mutex::new(HashMap::new()),
            loop_cache: Mutex::new(VecDeque::with_capacity(64)),
            audit_ring: Mutex::new(VecDeque::with_capacity(1000)),
            next_audit_id: Mutex::new(1),
            max_audit_entries: 1000,
        }
    }

    pub fn is_outputs_armed(&self) -> bool {
        self.outputs_armed.load(Ordering::SeqCst)
    }

    pub fn set_outputs_armed(&self, armed: bool) {
        self.outputs_armed.store(armed, Ordering::SeqCst);
    }

    pub fn is_test_mode(&self) -> bool {
        self.test_mode.load(Ordering::SeqCst)
    }

    pub fn set_test_mode(&self, enabled: bool) {
        self.test_mode.store(enabled, Ordering::SeqCst);
    }

    pub fn suppress_in_rehearsal(&self) -> bool {
        self.suppress_in_rehearsal.load(Ordering::SeqCst)
    }

    pub fn set_suppress_in_rehearsal(&self, suppress: bool) {
        self.suppress_in_rehearsal.store(suppress, Ordering::SeqCst);
    }

    /// Evaluates whether an outbound cue is permitted to fire.
    pub fn check_outbound_gate(
        &self,
        mapping_id: Uuid,
        rehearsal_mode: bool,
        manual_override: bool,
        cooldown_ms: u64,
        now_utc_ms: i64,
    ) -> OutboundGateDecision {
        if self.is_test_mode() {
            return OutboundGateDecision::AllowTestMode;
        }
        if !manual_override {
            if !self.is_outputs_armed() {
                return OutboundGateDecision::Blocked(BlockReason::OutputsDisarmed);
            }
            if rehearsal_mode && self.suppress_in_rehearsal() {
                return OutboundGateDecision::Blocked(BlockReason::RehearsalModeSuppressed);
            }
            if cooldown_ms > 0 {
                let mut map = self.cooldown_map.lock().expect("cooldown lock");
                if let Some(&last_fired) = map.get(&mapping_id)
                    && now_utc_ms.saturating_sub(last_fired) < cooldown_ms as i64
                {
                    return OutboundGateDecision::Blocked(BlockReason::DebouncedCooldown);
                }
                map.insert(mapping_id, now_utc_ms);
            }
        }
        OutboundGateDecision::AllowLive
    }

    /// Records a fingerprint of an outbound message so an accidental loopback back into
    /// our own inbound listener within 500ms is detected and blocked.
    pub fn record_outbound_fingerprint(&self, protocol: &str, signature: &str, now_utc_ms: i64) {
        let mut cache = self.loop_cache.lock().expect("loop lock");
        while cache.len() >= 64 {
            cache.pop_front();
        }
        cache.push_back(LoopFingerprint {
            protocol: protocol.to_string(),
            signature: signature.to_string(),
            sent_utc_ms: now_utc_ms,
        });
    }

    /// Returns true if an inbound packet matches a message we just transmitted (<500ms ago).
    pub fn is_probable_loopback(&self, protocol: &str, signature: &str, now_utc_ms: i64) -> bool {
        let mut cache = self.loop_cache.lock().expect("loop lock");
        cache.retain(|f| now_utc_ms.saturating_sub(f.sent_utc_ms) < 500);
        cache
            .iter()
            .any(|f| f.protocol == protocol && f.signature == signature)
    }

    pub fn log(
        &self,
        timestamp_utc_ms: i64,
        direction: AuditDirection,
        protocol: impl Into<String>,
        severity: AuditSeverity,
        summary: impl Into<String>,
        detail: Option<String>,
    ) -> AuditEntry {
        let id = {
            let mut n = self.next_audit_id.lock().expect("audit id lock");
            let current = *n;
            *n += 1;
            current
        };
        let entry = AuditEntry {
            id,
            timestamp_utc_ms,
            direction,
            protocol: protocol.into(),
            severity,
            summary: summary.into(),
            detail,
        };
        let mut ring = self.audit_ring.lock().expect("audit ring lock");
        if ring.len() >= self.max_audit_entries {
            ring.pop_front();
        }
        ring.push_back(entry.clone());
        entry
    }

    pub fn recent_audit(&self, limit: usize) -> Vec<AuditEntry> {
        let ring = self.audit_ring.lock().expect("audit ring lock");
        ring.iter().rev().take(limit).cloned().collect()
    }

    pub fn clear_audit(&self) {
        self.audit_ring.lock().expect("audit ring lock").clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_arming_rehearsal_debounce_and_loopback_guards() {
        let safety = SafetyController::new(true, true);
        let id = Uuid::new_v4();

        // Starts disarmed
        assert_eq!(
            safety.check_outbound_gate(id, false, false, 250, 1000),
            OutboundGateDecision::Blocked(BlockReason::OutputsDisarmed)
        );

        // Arm outputs -> Rehearsal mode still suppresses live triggers
        safety.set_outputs_armed(true);
        assert_eq!(
            safety.check_outbound_gate(id, true, false, 250, 1000),
            OutboundGateDecision::Blocked(BlockReason::RehearsalModeSuppressed)
        );

        // Live mode allowed first time, debounced within 250ms, allowed after 250ms
        assert_eq!(
            safety.check_outbound_gate(id, false, false, 250, 1000),
            OutboundGateDecision::AllowLive
        );
        assert_eq!(
            safety.check_outbound_gate(id, false, false, 250, 1100),
            OutboundGateDecision::Blocked(BlockReason::DebouncedCooldown)
        );
        assert_eq!(
            safety.check_outbound_gate(id, false, false, 250, 1300),
            OutboundGateDecision::AllowLive
        );

        // Test Mode routes cleanly to AllowTestMode even if disarmed
        safety.set_outputs_armed(false);
        safety.set_test_mode(true);
        assert_eq!(
            safety.check_outbound_gate(id, true, false, 250, 1400),
            OutboundGateDecision::AllowTestMode
        );

        // Loopback protection
        safety.record_outbound_fingerprint("osc", "/showtimer/start", 2000);
        assert!(safety.is_probable_loopback("osc", "/showtimer/start", 2100));
        assert!(!safety.is_probable_loopback("osc", "/showtimer/start", 2600));
    }
}
