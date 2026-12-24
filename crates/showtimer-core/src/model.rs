use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const SHOW_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimingMode {
    /// Runs for planned_duration_ms sequentially from prior segment.
    Duration,
    /// Anchored to a fixed wall-clock start time ("HH:MM:SS").
    FixedStart,
    /// Buffer / intermission that can optionally absorb prior overrun.
    Break,
    /// Optional segment easily skipped without disrupting schedule math.
    Optional,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VisualState {
    OnTrack,
    NearEnd,
    Wrap,
    Overtime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    Idle,
    Running,
    Paused,
    Completed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SegmentStatus {
    Pending,
    Active,
    Completed,
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum AlertTrigger {
    /// Fires when remaining time reaches or drops below this threshold (ms >= 0).
    TimeRemainingMs(i64),
    /// Fires when overtime reaches or exceeds this threshold (ms >= 0).
    OvertimeMs(i64),
    /// Fires when elapsed percentage of effective duration reaches threshold (1..=100).
    PercentElapsed(u8),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum AlertSound {
    None,
    SoftChime,
    DoubleChime,
    WrapPulse,
    OvertimeBeep,
    CustomFile(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertMark {
    pub id: String,
    pub label: String,
    pub trigger: AlertTrigger,
    pub visual_state: VisualState,
    pub sound: AlertSound,
    pub vibrate: bool,
    pub notify: bool,
    pub flash_stage: bool,
}

impl AlertMark {
    pub fn default_marks() -> Vec<Self> {
        vec![
            Self {
                id: "warn_2m".to_string(),
                label: "2 Minutes Left".to_string(),
                trigger: AlertTrigger::TimeRemainingMs(120_000),
                visual_state: VisualState::NearEnd,
                sound: AlertSound::SoftChime,
                vibrate: true,
                notify: true,
                flash_stage: false,
            },
            Self {
                id: "wrap_30s".to_string(),
                label: "Wrap".to_string(),
                trigger: AlertTrigger::TimeRemainingMs(30_000),
                visual_state: VisualState::Wrap,
                sound: AlertSound::WrapPulse,
                vibrate: true,
                notify: true,
                flash_stage: true,
            },
            Self {
                id: "overtime_0s".to_string(),
                label: "Overtime".to_string(),
                trigger: AlertTrigger::OvertimeMs(0),
                visual_state: VisualState::Overtime,
                sound: AlertSound::OvertimeBeep,
                vibrate: true,
                notify: true,
                flash_stage: true,
            },
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegmentGroup {
    pub id: Uuid,
    pub title: String,
    pub color_token: String,
    pub collapsed: bool,
    pub order_index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Segment {
    pub id: Uuid,
    /// Stable human-readable cue identifier (e.g. "1", "1.5", "A1") for OSC/Companion jumps.
    pub cue_id: String,
    pub group_id: Option<Uuid>,
    pub title: String,
    pub speaker: String,
    pub notes: String,
    pub timing_mode: TimingMode,
    pub planned_duration_ms: i64,
    /// Optional wall-clock start time in "HH:MM:SS" (24h) format for FixedStart segments.
    pub fixed_start_time: Option<String>,
    /// When true on a FixedStart segment, treats start as a hard-out anchor.
    pub hard_out: bool,
    /// When true on a Break segment, automatically trims break to absorb prior overrun.
    pub absorb_overrun: bool,
    /// Minimum duration preserved when a Break absorbs overrun.
    pub min_break_duration_ms: i64,
    /// Automatically advance to next segment when reaching 0:00 instead of entering overtime.
    pub auto_advance: bool,
    pub skippable: bool,
    pub alert_overrides: Option<Vec<AlertMark>>,
}

impl Segment {
    pub fn new(cue_id: impl Into<String>, title: impl Into<String>, duration_secs: i64) -> Self {
        Self {
            id: Uuid::new_v4(),
            cue_id: cue_id.into(),
            group_id: None,
            title: title.into(),
            speaker: String::new(),
            notes: String::new(),
            timing_mode: TimingMode::Duration,
            planned_duration_ms: duration_secs.max(0) * 1000,
            fixed_start_time: None,
            hard_out: false,
            absorb_overrun: false,
            min_break_duration_ms: 0,
            auto_advance: false,
            skippable: true,
            alert_overrides: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShowPlan {
    pub id: Uuid,
    pub schema_version: u32,
    pub title: String,
    pub subtitle: String,
    pub timezone: String,
    pub scheduled_start_utc_ms: Option<i64>,
    pub default_alerts: Vec<AlertMark>,
    pub groups: Vec<SegmentGroup>,
    pub segments: Vec<Segment>,
    pub created_at_utc_ms: i64,
    pub updated_at_utc_ms: i64,
}

impl ShowPlan {
    pub fn new(title: impl Into<String>, now_utc_ms: i64) -> Self {
        Self {
            id: Uuid::new_v4(),
            schema_version: SHOW_SCHEMA_VERSION,
            title: title.into(),
            subtitle: String::new(),
            timezone: "Local".to_string(),
            scheduled_start_utc_ms: None,
            default_alerts: AlertMark::default_marks(),
            groups: Vec::new(),
            segments: Vec::new(),
            created_at_utc_ms: now_utc_ms,
            updated_at_utc_ms: now_utc_ms,
        }
    }

    pub fn alerts_for_segment<'a>(&'a self, segment: &'a Segment) -> &'a [AlertMark] {
        segment
            .alert_overrides
            .as_deref()
            .unwrap_or(&self.default_alerts)
    }

    /// Generates a rich starter rundown demonstrating groups, breaks, fixed start times, and notes.
    pub fn sample_live_event(now_utc_ms: i64) -> Self {
        let mut plan = Self::new("Annual Tech Summit — Main Stage", now_utc_ms);
        plan.subtitle = "Live Keynote & Breakout Run of Show".to_string();

        let g_open = SegmentGroup {
            id: Uuid::new_v4(),
            title: "Opening Session".to_string(),
            color_token: "blue".to_string(),
            collapsed: false,
            order_index: 0,
        };
        let g_panel = SegmentGroup {
            id: Uuid::new_v4(),
            title: "Keynote & Panel".to_string(),
            color_token: "violet".to_string(),
            collapsed: false,
            order_index: 1,
        };
        let g_close = SegmentGroup {
            id: Uuid::new_v4(),
            title: "Afternoon & Wrap".to_string(),
            color_token: "emerald".to_string(),
            collapsed: false,
            order_index: 2,
        };

        let mut s1 = Segment::new("1", "Doors Open & Walk-In Music", 300);
        s1.group_id = Some(g_open.id);
        s1.speaker = "Audio / Lighting Crew".to_string();
        s1.notes = "House at 70%, walk-in playlist on Deck A, stage display showing welcome clock."
            .to_string();
        s1.auto_advance = true;

        let mut s2 = Segment::new("2", "Welcome & Housekeeping", 180);
        s2.group_id = Some(g_open.id);
        s2.speaker = "Alex Rivera (MC)".to_string();
        s2.notes = "Handheld Mic 1. Remind audience of Wi-Fi and Q&A QR code.".to_string();

        let mut s3 = Segment::new("3", "Opening Keynote: Future of Live Systems", 900);
        s3.group_id = Some(g_panel.id);
        s3.speaker = "Dr. Maya Lin".to_string();
        s3.notes = "Lav Mic 2 + Slide Clicker A. Lighting Cue 12 on segment start.".to_string();

        let mut s4 = Segment::new("4", "Coffee & Networking Break", 600);
        s4.group_id = Some(g_panel.id);
        s4.timing_mode = TimingMode::Break;
        s4.absorb_overrun = true;
        s4.min_break_duration_ms = 300_000;
        s4.notes = "Absorbs up to 5 min of keynote overrun to keep panel on time.".to_string();

        let mut s5 = Segment::new("5", "Live Architecture Panel & Q&A", 1200);
        s5.group_id = Some(g_panel.id);
        s5.speaker = "Panelists (Mics 1–4)".to_string();
        s5.notes = "Open floor mics at 5 min remaining.".to_string();

        let mut s6 = Segment::new("6", "Sponsor Spotlight (Optional)", 180);
        s6.group_id = Some(g_close.id);
        s6.timing_mode = TimingMode::Optional;
        s6.speaker = "MC".to_string();
        s6.notes = "Skip if schedule is more than 3 minutes behind.".to_string();

        let mut s7 = Segment::new("7", "Closing Remarks & Walk-Out", 240);
        s7.group_id = Some(g_close.id);
        s7.speaker = "Alex Rivera (MC)".to_string();
        s7.notes = "Bring house lights up on Wrap cue.".to_string();

        plan.groups = vec![g_open, g_panel, g_close];
        plan.segments = vec![s1, s2, s3, s4, s5, s6, s7];
        plan
    }

    /// Deep-clones the show with fresh UUIDs and an updated title for Show Duplication.
    pub fn duplicate(&self, new_title: impl Into<String>, now_utc_ms: i64) -> Self {
        let mut group_id_map = std::collections::HashMap::new();
        let groups = self
            .groups
            .iter()
            .map(|g| {
                let new_id = Uuid::new_v4();
                group_id_map.insert(g.id, new_id);
                SegmentGroup {
                    id: new_id,
                    ..g.clone()
                }
            })
            .collect();

        let segments = self
            .segments
            .iter()
            .map(|s| Segment {
                id: Uuid::new_v4(),
                group_id: s.group_id.and_then(|old| group_id_map.get(&old).copied()),
                ..s.clone()
            })
            .collect();

        Self {
            id: Uuid::new_v4(),
            schema_version: SHOW_SCHEMA_VERSION,
            title: new_title.into(),
            subtitle: self.subtitle.clone(),
            timezone: self.timezone.clone(),
            scheduled_start_utc_ms: self.scheduled_start_utc_ms,
            default_alerts: self.default_alerts.clone(),
            groups,
            segments,
            created_at_utc_ms: now_utc_ms,
            updated_at_utc_ms: now_utc_ms,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageMessage {
    pub text: String,
    pub urgent: bool,
    pub flash: bool,
    pub issued_at_utc_ms: i64,
    pub expires_at_utc_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectedSegmentEntry {
    pub segment_id: Uuid,
    pub cue_id: String,
    pub title: String,
    pub status: SegmentStatus,
    pub planned_duration_ms: i64,
    pub effective_duration_ms: i64,
    pub absorbed_overrun_ms: i64,
    pub projected_start_utc_ms: i64,
    pub projected_end_utc_ms: i64,
    pub fixed_time_conflict: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleProjection {
    pub show_planned_total_ms: i64,
    pub show_elapsed_ms: i64,
    pub show_remaining_ms: i64,
    pub baseline_end_utc_ms: i64,
    pub projected_end_utc_ms: i64,
    /// Negative = ahead of schedule, Positive = behind schedule, 0 = on track.
    pub schedule_variance_ms: i64,
    pub entries: Vec<ProjectedSegmentEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimerSnapshot {
    pub revision: u64,
    pub timestamp_utc_ms: i64,
    pub show_id: Uuid,
    pub show_title: String,
    pub run_id: Option<Uuid>,
    pub run_state: RunState,
    pub rehearsal_mode: bool,
    pub rehearsal_speed: f64,
    pub visual_state: VisualState,
    pub active_segment_index: Option<usize>,
    pub active_segment_id: Option<Uuid>,
    pub active_cue_id: Option<String>,
    pub active_segment_title: Option<String>,
    pub active_segment_speaker: Option<String>,
    pub active_segment_notes: Option<String>,
    pub next_segment_id: Option<Uuid>,
    pub next_cue_id: Option<String>,
    pub next_segment_title: Option<String>,
    pub segment_planned_ms: i64,
    pub segment_adjustment_ms: i64,
    pub segment_effective_ms: i64,
    pub segment_elapsed_ms: i64,
    /// Positive when counting down, negative when in overtime.
    pub segment_remaining_ms: i64,
    /// 0 when on time; positive ms when in overtime.
    pub segment_overtime_ms: i64,
    pub progress_ratio: f64,
    pub show_elapsed_ms: i64,
    pub show_remaining_ms: i64,
    pub projected_end_utc_ms: i64,
    pub schedule_variance_ms: i64,
    pub skipped_segment_ids: Vec<Uuid>,
    pub completed_segment_ids: Vec<Uuid>,
    pub active_stage_message: Option<StageMessage>,
    pub projection: ScheduleProjection,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActualsEntry {
    pub id: Uuid,
    pub run_id: Uuid,
    pub show_id: Uuid,
    pub segment_id: Uuid,
    pub cue_id: String,
    pub title: String,
    pub planned_duration_ms: i64,
    pub adjusted_duration_ms: i64,
    pub actual_started_utc_ms: Option<i64>,
    pub actual_ended_utc_ms: Option<i64>,
    pub actual_elapsed_ms: i64,
    pub paused_total_ms: i64,
    pub overtime_ms: i64,
    pub variance_ms: i64,
    pub was_skipped: bool,
    pub rehearsal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActualsRunSummary {
    pub run_id: Uuid,
    pub show_id: Uuid,
    pub show_title: String,
    pub started_at_utc_ms: i64,
    pub ended_at_utc_ms: Option<i64>,
    pub rehearsal: bool,
    pub entries: Vec<ActualsEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum ShowEvent {
    ShowStarted {
        show_id: Uuid,
        run_id: Uuid,
        rehearsal: bool,
        timestamp_utc_ms: i64,
    },
    ShowPaused {
        show_id: Uuid,
        segment_id: Option<Uuid>,
        timestamp_utc_ms: i64,
    },
    ShowResumed {
        show_id: Uuid,
        segment_id: Option<Uuid>,
        timestamp_utc_ms: i64,
    },
    ShowReset {
        show_id: Uuid,
        segment_only: bool,
        timestamp_utc_ms: i64,
    },
    ShowEnded {
        show_id: Uuid,
        run_id: Option<Uuid>,
        timestamp_utc_ms: i64,
    },
    SegmentStarted {
        show_id: Uuid,
        segment_id: Uuid,
        cue_id: String,
        title: String,
        planned_duration_ms: i64,
        timestamp_utc_ms: i64,
    },
    SegmentEnded {
        show_id: Uuid,
        segment_id: Uuid,
        cue_id: String,
        actual_elapsed_ms: i64,
        overtime_ms: i64,
        timestamp_utc_ms: i64,
    },
    SegmentSkipped {
        show_id: Uuid,
        segment_id: Uuid,
        cue_id: String,
        timestamp_utc_ms: i64,
    },
    SegmentExtended {
        show_id: Uuid,
        segment_id: Uuid,
        cue_id: String,
        delta_ms: i64,
        new_effective_ms: i64,
        timestamp_utc_ms: i64,
    },
    AlertMarkReached {
        show_id: Uuid,
        segment_id: Uuid,
        cue_id: String,
        alert: AlertMark,
        remaining_ms: i64,
        overtime_ms: i64,
        timestamp_utc_ms: i64,
    },
    OvertimeEntered {
        show_id: Uuid,
        segment_id: Uuid,
        cue_id: String,
        timestamp_utc_ms: i64,
    },
    VisualStateChanged {
        show_id: Uuid,
        segment_id: Option<Uuid>,
        previous: VisualState,
        current: VisualState,
        timestamp_utc_ms: i64,
    },
    StageMessageChanged {
        show_id: Uuid,
        message: Option<StageMessage>,
        timestamp_utc_ms: i64,
    },
    ClockJumpDetected {
        wall_drift_ms: i64,
        timestamp_utc_ms: i64,
    },
    ContinuousTick {
        snapshot: Box<TimerSnapshot>,
    },
}

/// Persisted snapshot for crash/power-loss recovery via SQLite WAL.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersistedLiveState {
    pub show_id: Uuid,
    pub run_id: Option<Uuid>,
    pub run_state: RunState,
    pub rehearsal_mode: bool,
    pub rehearsal_speed: f64,
    pub active_segment_id: Option<Uuid>,
    pub run_started_wall_utc_ms: Option<i64>,
    pub segment_started_wall_utc_ms: Option<i64>,
    pub segment_prior_elapsed_ms: i64,
    pub segment_paused_total_ms: i64,
    pub pause_started_wall_utc_ms: Option<i64>,
    pub show_prior_elapsed_ms: i64,
    pub adjustments_ms: std::collections::HashMap<Uuid, i64>,
    pub skipped_ids: Vec<Uuid>,
    pub completed_ids: Vec<Uuid>,
    pub completed_elapsed_ms: std::collections::HashMap<Uuid, i64>,
    pub active_stage_message: Option<StageMessage>,
    pub saved_at_utc_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorSafeMode {
    Standard,
    HighContrast,
    DeuteranopiaSafe,
    ProtanopiaSafe,
    TritanopiaSafe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClockFormat {
    TwelveHour,
    TwentyFourHour,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppSettings {
    pub ui_text_scale: f32,
    pub stage_text_scale: f32,
    pub color_safe_mode: ColorSafeMode,
    pub clock_format: ClockFormat,
    pub sound_enabled: bool,
    pub audio_device_name: Option<String>,
    pub master_volume: f32,
    pub vibration_enabled: bool,
    pub notifications_enabled: bool,
    pub edit_lock_when_live: bool,
    pub hold_to_confirm_reset_ms: u32,
    pub hold_to_confirm_jump_ms: u32,
    pub start_outputs_disarmed: bool,
    pub default_stage_layout: String,
    pub preferred_stage_monitor: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            ui_text_scale: 1.0,
            stage_text_scale: 1.0,
            color_safe_mode: ColorSafeMode::Standard,
            clock_format: ClockFormat::TwentyFourHour,
            sound_enabled: true,
            audio_device_name: None,
            master_volume: 0.75,
            vibration_enabled: true,
            notifications_enabled: true,
            edit_lock_when_live: true,
            hold_to_confirm_reset_ms: 600,
            hold_to_confirm_jump_ms: 0,
            start_outputs_disarmed: true,
            default_stage_layout: "presenter".to_string(),
            preferred_stage_monitor: None,
        }
    }
}
