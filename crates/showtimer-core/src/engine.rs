use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::clock::{ClockProvider, SystemClock};
use crate::error::{CoreError, CoreResult};
use crate::model::{
    ActualsEntry, ActualsRunSummary, AlertMark, AlertTrigger, PersistedLiveState, RunState,
    Segment, ShowEvent, ShowPlan, StageMessage, TimerSnapshot, VisualState,
};
use crate::schedule::{ScheduleEvalInput, compute_projection};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum EngineCommand {
    Start,
    Pause,
    Resume,
    ToggleStartPause,
    ResetSegment,
    ResetShow,
    NextSegment,
    PreviousSegment,
    JumpToSegment {
        segment_id: Uuid,
    },
    JumpToCueId {
        cue_id: String,
    },
    JumpToIndex {
        index: usize,
    },
    SkipSegment {
        segment_id: Uuid,
    },
    UnskipSegment {
        segment_id: Uuid,
    },
    AdjustCurrentDuration {
        delta_ms: i64,
    },
    SetRehearsalMode {
        enabled: bool,
        speed_multiplier: f64,
    },
    SetStageMessage {
        message: StageMessage,
    },
    ClearStageMessage,
    ReorderSegments {
        ordered_ids: Vec<Uuid>,
    },
}

struct EngineInner {
    show: ShowPlan,
    revision: u64,
    run_id: Option<Uuid>,
    run_state: RunState,
    rehearsal_mode: bool,
    rehearsal_speed: f64,
    active_segment_id: Option<Uuid>,
    run_started_wall_utc_ms: Option<i64>,
    segment_started_wall_utc_ms: Option<i64>,
    segment_started_boot_ns: Option<u128>,
    segment_prior_elapsed_ms: i64,
    segment_paused_total_ms: i64,
    pause_started_wall_utc_ms: Option<i64>,
    show_prior_elapsed_ms: i64,
    adjustments_ms: HashMap<Uuid, i64>,
    skipped_ids: HashSet<Uuid>,
    completed_ids: HashSet<Uuid>,
    completed_elapsed_ms: HashMap<Uuid, i64>,
    fired_alert_ids: HashSet<String>,
    overtime_entered_for_active: bool,
    last_visual_state: VisualState,
    active_stage_message: Option<StageMessage>,
    actuals_run: Option<ActualsRunSummary>,
    last_tick_wall_ms: i64,
    last_tick_boot_ns: u128,
}

impl EngineInner {
    fn new(show: ShowPlan, now_wall: i64, now_boot: u128) -> Self {
        let first_id = show.segments.first().map(|s| s.id);
        Self {
            show,
            revision: 1,
            run_id: None,
            run_state: RunState::Idle,
            rehearsal_mode: false,
            rehearsal_speed: 1.0,
            active_segment_id: first_id,
            run_started_wall_utc_ms: None,
            segment_started_wall_utc_ms: None,
            segment_started_boot_ns: None,
            segment_prior_elapsed_ms: 0,
            segment_paused_total_ms: 0,
            pause_started_wall_utc_ms: None,
            show_prior_elapsed_ms: 0,
            adjustments_ms: HashMap::new(),
            skipped_ids: HashSet::new(),
            completed_ids: HashSet::new(),
            completed_elapsed_ms: HashMap::new(),
            fired_alert_ids: HashSet::new(),
            overtime_entered_for_active: false,
            last_visual_state: VisualState::OnTrack,
            active_stage_message: None,
            actuals_run: None,
            last_tick_wall_ms: now_wall,
            last_tick_boot_ns: now_boot,
        }
    }

    fn effective_speed(&self) -> f64 {
        if self.rehearsal_mode {
            self.rehearsal_speed.clamp(0.25, 20.0)
        } else {
            1.0
        }
    }

    fn current_segment_elapsed_ms(&self, now_boot: u128) -> i64 {
        let running_delta = match (self.run_state, self.segment_started_boot_ns) {
            (RunState::Running, Some(start_ns)) => {
                let raw_ns = now_boot.saturating_sub(start_ns);
                ((raw_ns as f64 / 1_000_000.0) * self.effective_speed()) as i64
            }
            _ => 0,
        };
        self.segment_prior_elapsed_ms.saturating_add(running_delta)
    }

    fn active_segment_index(&self) -> Option<usize> {
        let id = self.active_segment_id?;
        self.show.segments.iter().position(|s| s.id == id)
    }

    fn active_segment(&self) -> Option<&Segment> {
        let idx = self.active_segment_index()?;
        self.show.segments.get(idx)
    }

    fn next_non_skipped_index(&self, after_idx: usize) -> Option<usize> {
        ((after_idx + 1)..self.show.segments.len())
            .find(|&i| !self.skipped_ids.contains(&self.show.segments[i].id))
    }

    fn prev_non_skipped_index(&self, before_idx: usize) -> Option<usize> {
        (0..before_idx)
            .rev()
            .find(|&i| !self.skipped_ids.contains(&self.show.segments[i].id))
    }

    fn first_non_skipped_index(&self) -> Option<usize> {
        (0..self.show.segments.len())
            .find(|&i| !self.skipped_ids.contains(&self.show.segments[i].id))
    }

    fn evaluate_visual_state(
        &self,
        seg: &Segment,
        effective_ms: i64,
        elapsed_ms: i64,
    ) -> VisualState {
        let remaining_ms = effective_ms - elapsed_ms;
        if remaining_ms < 0 {
            return VisualState::Overtime;
        }
        let alerts = self.show.alerts_for_segment(seg);
        let mut state = VisualState::OnTrack;
        for mark in alerts {
            let triggered = match mark.trigger {
                AlertTrigger::TimeRemainingMs(t) => remaining_ms <= t,
                AlertTrigger::OvertimeMs(t) => remaining_ms <= -t,
                AlertTrigger::PercentElapsed(pct) => {
                    effective_ms > 0 && (elapsed_ms * 100) / effective_ms >= pct as i64
                }
            };
            if triggered && visual_severity(mark.visual_state) > visual_severity(state) {
                state = mark.visual_state;
            }
        }
        state
    }

    fn build_snapshot(&self, now_wall: i64, now_boot: u128) -> TimerSnapshot {
        let active_idx = self.active_segment_index();
        let active_seg = active_idx.and_then(|i| self.show.segments.get(i));
        let next_seg = active_idx
            .and_then(|i| self.next_non_skipped_index(i))
            .and_then(|ni| self.show.segments.get(ni));

        let elapsed_ms = self.current_segment_elapsed_ms(now_boot);
        let (planned_ms, adj_ms, effective_ms, remaining_ms, overtime_ms, progress_ratio, visual) =
            if let Some(seg) = active_seg {
                let adj = self.adjustments_ms.get(&seg.id).copied().unwrap_or(0);
                let eff = (seg.planned_duration_ms + adj).max(0);
                let rem = eff - elapsed_ms;
                let ot = if rem < 0 { -rem } else { 0 };
                let ratio = if eff > 0 {
                    (elapsed_ms as f64 / eff as f64).clamp(0.0, 1.0)
                } else if self.run_state == RunState::Running {
                    1.0
                } else {
                    0.0
                };
                let vis = if self.run_state == RunState::Idle {
                    VisualState::OnTrack
                } else {
                    self.evaluate_visual_state(seg, eff, elapsed_ms)
                };
                (seg.planned_duration_ms, adj, eff, rem, ot, ratio, vis)
            } else {
                (0, 0, 0, 0, 0, 0.0, VisualState::OnTrack)
            };

        let projection = compute_projection(&ScheduleEvalInput {
            show: &self.show,
            now_utc_ms: now_wall,
            run_started_wall_utc_ms: self.run_started_wall_utc_ms,
            active_segment_id: self.active_segment_id,
            active_elapsed_ms: elapsed_ms,
            adjustments_ms: &self.adjustments_ms,
            skipped_ids: &self.skipped_ids,
            completed_ids: &self.completed_ids,
            completed_elapsed_ms: &self.completed_elapsed_ms,
        });

        let active_msg = self.active_stage_message.clone().filter(|m| {
            m.expires_at_utc_ms
                .map(|exp| now_wall < exp)
                .unwrap_or(true)
        });

        TimerSnapshot {
            revision: self.revision,
            timestamp_utc_ms: now_wall,
            show_id: self.show.id,
            show_title: self.show.title.clone(),
            run_id: self.run_id,
            run_state: self.run_state,
            rehearsal_mode: self.rehearsal_mode,
            rehearsal_speed: self.effective_speed(),
            visual_state: visual,
            active_segment_index: active_idx,
            active_segment_id: active_seg.map(|s| s.id),
            active_cue_id: active_seg.map(|s| s.cue_id.clone()),
            active_segment_title: active_seg.map(|s| s.title.clone()),
            active_segment_speaker: active_seg.map(|s| s.speaker.clone()),
            active_segment_notes: active_seg.map(|s| s.notes.clone()),
            next_segment_id: next_seg.map(|s| s.id),
            next_cue_id: next_seg.map(|s| s.cue_id.clone()),
            next_segment_title: next_seg.map(|s| s.title.clone()),
            segment_planned_ms: planned_ms,
            segment_adjustment_ms: adj_ms,
            segment_effective_ms: effective_ms,
            segment_elapsed_ms: elapsed_ms,
            segment_remaining_ms: remaining_ms,
            segment_overtime_ms: overtime_ms,
            progress_ratio,
            show_elapsed_ms: projection.show_elapsed_ms,
            show_remaining_ms: projection.show_remaining_ms,
            projected_end_utc_ms: projection.projected_end_utc_ms,
            schedule_variance_ms: projection.schedule_variance_ms,
            skipped_segment_ids: self.skipped_ids.iter().copied().collect(),
            completed_segment_ids: self.completed_ids.iter().copied().collect(),
            active_stage_message: active_msg,
            projection,
        }
    }

    fn finalize_active_segment_actuals(
        &mut self,
        now_wall: i64,
        now_boot: u128,
    ) -> Option<ShowEvent> {
        let seg = self.active_segment()?.clone();
        let elapsed = self.current_segment_elapsed_ms(now_boot);
        let adj = self.adjustments_ms.get(&seg.id).copied().unwrap_or(0);
        let effective = (seg.planned_duration_ms + adj).max(0);
        let overtime = (elapsed - effective).max(0);
        let variance = elapsed - seg.planned_duration_ms;

        if self.run_state == RunState::Paused
            && let Some(ps) = self.pause_started_wall_utc_ms.take()
        {
            self.segment_paused_total_ms += (now_wall - ps).max(0);
        }

        self.completed_ids.insert(seg.id);
        self.completed_elapsed_ms.insert(seg.id, elapsed);
        self.show_prior_elapsed_ms += elapsed;

        if let (Some(run_id), Some(run)) = (self.run_id, self.actuals_run.as_mut()) {
            run.entries.push(ActualsEntry {
                id: Uuid::new_v4(),
                run_id,
                show_id: self.show.id,
                segment_id: seg.id,
                cue_id: seg.cue_id.clone(),
                title: seg.title.clone(),
                planned_duration_ms: seg.planned_duration_ms,
                adjusted_duration_ms: effective,
                actual_started_utc_ms: self.segment_started_wall_utc_ms,
                actual_ended_utc_ms: Some(now_wall),
                actual_elapsed_ms: elapsed,
                paused_total_ms: self.segment_paused_total_ms,
                overtime_ms: overtime,
                variance_ms: variance,
                was_skipped: false,
                rehearsal: self.rehearsal_mode,
            });
        }

        Some(ShowEvent::SegmentEnded {
            show_id: self.show.id,
            segment_id: seg.id,
            cue_id: seg.cue_id,
            actual_elapsed_ms: elapsed,
            overtime_ms: overtime,
            timestamp_utc_ms: now_wall,
        })
    }

    fn activate_segment(
        &mut self,
        target_id: Uuid,
        start_running: bool,
        now_wall: i64,
        now_boot: u128,
    ) -> Option<ShowEvent> {
        let seg = self
            .show
            .segments
            .iter()
            .find(|s| s.id == target_id)?
            .clone();
        self.active_segment_id = Some(seg.id);
        self.completed_ids.remove(&seg.id);
        self.segment_prior_elapsed_ms = 0;
        self.segment_paused_total_ms = 0;
        self.pause_started_wall_utc_ms = None;
        self.fired_alert_ids.clear();
        self.overtime_entered_for_active = false;
        self.last_visual_state = VisualState::OnTrack;

        if start_running {
            self.run_state = RunState::Running;
            self.segment_started_wall_utc_ms = Some(now_wall);
            self.segment_started_boot_ns = Some(now_boot);
            Some(ShowEvent::SegmentStarted {
                show_id: self.show.id,
                segment_id: seg.id,
                cue_id: seg.cue_id,
                title: seg.title,
                planned_duration_ms: seg.planned_duration_ms,
                timestamp_utc_ms: now_wall,
            })
        } else {
            self.segment_started_wall_utc_ms = None;
            self.segment_started_boot_ns = None;
            None
        }
    }

    fn export_persisted_state(&self, now_wall: i64, now_boot: u128) -> PersistedLiveState {
        let current_elapsed = self.current_segment_elapsed_ms(now_boot);
        PersistedLiveState {
            show_id: self.show.id,
            run_id: self.run_id,
            run_state: self.run_state,
            rehearsal_mode: self.rehearsal_mode,
            rehearsal_speed: self.effective_speed(),
            active_segment_id: self.active_segment_id,
            run_started_wall_utc_ms: self.run_started_wall_utc_ms,
            segment_started_wall_utc_ms: self.segment_started_wall_utc_ms,
            segment_prior_elapsed_ms: current_elapsed,
            segment_paused_total_ms: self.segment_paused_total_ms,
            pause_started_wall_utc_ms: self.pause_started_wall_utc_ms,
            show_prior_elapsed_ms: self.show_prior_elapsed_ms,
            adjustments_ms: self.adjustments_ms.clone(),
            skipped_ids: self.skipped_ids.iter().copied().collect(),
            completed_ids: self.completed_ids.iter().copied().collect(),
            completed_elapsed_ms: self.completed_elapsed_ms.clone(),
            active_stage_message: self.active_stage_message.clone(),
            saved_at_utc_ms: now_wall,
        }
    }
}

fn visual_severity(v: VisualState) -> u8 {
    match v {
        VisualState::OnTrack => 0,
        VisualState::NearEnd => 1,
        VisualState::Wrap => 2,
        VisualState::Overtime => 3,
    }
}

/// Thread-safe live show timing engine shared across Windows Tauri, macOS Swift/UniFFI,
/// LAN Sync, and Show Control adapters.
pub struct ShowEngine {
    clock: Arc<dyn ClockProvider>,
    inner: RwLock<EngineInner>,
    events_tx: broadcast::Sender<ShowEvent>,
}

impl ShowEngine {
    pub fn new(show: ShowPlan) -> Self {
        Self::with_clock(show, Arc::new(SystemClock::new()))
    }

    pub fn with_clock(show: ShowPlan, clock: Arc<dyn ClockProvider>) -> Self {
        let now_wall = clock.wall_utc_ms();
        let now_boot = clock.continuous_boot_ns();
        let (events_tx, _) = broadcast::channel(512);
        Self {
            clock,
            inner: RwLock::new(EngineInner::new(show, now_wall, now_boot)),
            events_tx,
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<ShowEvent> {
        self.events_tx.subscribe()
    }

    pub fn clock(&self) -> &Arc<dyn ClockProvider> {
        &self.clock
    }

    pub fn current_show(&self) -> ShowPlan {
        self.inner.read().expect("engine lock").show.clone()
    }

    pub fn snapshot(&self) -> TimerSnapshot {
        let now_wall = self.clock.wall_utc_ms();
        let now_boot = self.clock.continuous_boot_ns();
        let guard = self.inner.read().expect("engine lock");
        guard.build_snapshot(now_wall, now_boot)
    }

    pub fn current_actuals_run(&self) -> Option<ActualsRunSummary> {
        self.inner.read().expect("engine lock").actuals_run.clone()
    }

    pub fn persisted_live_state(&self) -> PersistedLiveState {
        let now_wall = self.clock.wall_utc_ms();
        let now_boot = self.clock.continuous_boot_ns();
        let guard = self.inner.read().expect("engine lock");
        guard.export_persisted_state(now_wall, now_boot)
    }

    /// Loads a new ShowPlan and resets transport state to Idle on segment 0.
    pub fn load_show(&self, show: ShowPlan) -> TimerSnapshot {
        let now_wall = self.clock.wall_utc_ms();
        let now_boot = self.clock.continuous_boot_ns();
        let mut guard = self.inner.write().expect("engine lock");
        let rev = guard.revision + 1;
        *guard = EngineInner::new(show, now_wall, now_boot);
        guard.revision = rev;
        guard.build_snapshot(now_wall, now_boot)
    }

    /// Updates the current show plan in place without interrupting the running clock if
    /// the active segment still exists.
    pub fn update_show_live(&self, updated: ShowPlan) -> TimerSnapshot {
        let now_wall = self.clock.wall_utc_ms();
        let now_boot = self.clock.continuous_boot_ns();
        let mut guard = self.inner.write().expect("engine lock");
        let active_still_exists = guard
            .active_segment_id
            .map(|id| updated.segments.iter().any(|s| s.id == id))
            .unwrap_or(false);
        guard.show = updated;
        if !active_still_exists {
            guard.active_segment_id = guard
                .first_non_skipped_index()
                .map(|i| guard.show.segments[i].id);
        }
        guard.revision += 1;
        guard.build_snapshot(now_wall, now_boot)
    }

    /// Crash/restart recovery: restores a persisted live session and reconciles wall time
    /// elapsed while the app was closed.
    pub fn restore_live_state(&self, persisted: PersistedLiveState) -> CoreResult<TimerSnapshot> {
        let now_wall = self.clock.wall_utc_ms();
        let now_boot = self.clock.continuous_boot_ns();
        let mut guard = self.inner.write().expect("engine lock");
        if guard.show.id != persisted.show_id {
            return Err(CoreError::ShowNotFound(persisted.show_id));
        }

        let offline_delta_ms = if persisted.run_state == RunState::Running {
            ((now_wall - persisted.saved_at_utc_ms).max(0) as f64
                * if persisted.rehearsal_mode {
                    persisted.rehearsal_speed
                } else {
                    1.0
                }) as i64
        } else {
            0
        };

        guard.run_id = persisted.run_id;
        guard.run_state = persisted.run_state;
        guard.rehearsal_mode = persisted.rehearsal_mode;
        guard.rehearsal_speed = persisted.rehearsal_speed;
        guard.active_segment_id = persisted.active_segment_id;
        guard.run_started_wall_utc_ms = persisted.run_started_wall_utc_ms;
        guard.segment_started_wall_utc_ms = persisted.segment_started_wall_utc_ms;
        guard.segment_prior_elapsed_ms = persisted
            .segment_prior_elapsed_ms
            .saturating_add(offline_delta_ms);
        guard.segment_started_boot_ns = if persisted.run_state == RunState::Running {
            Some(now_boot)
        } else {
            None
        };
        guard.segment_paused_total_ms = persisted.segment_paused_total_ms;
        guard.pause_started_wall_utc_ms = persisted.pause_started_wall_utc_ms;
        guard.show_prior_elapsed_ms = persisted.show_prior_elapsed_ms;
        guard.adjustments_ms = persisted.adjustments_ms;
        guard.skipped_ids = persisted.skipped_ids.into_iter().collect();
        guard.completed_ids = persisted.completed_ids.into_iter().collect();
        guard.completed_elapsed_ms = persisted.completed_elapsed_ms;
        guard.active_stage_message = persisted.active_stage_message;
        guard.revision += 1;
        guard.last_tick_wall_ms = now_wall;
        guard.last_tick_boot_ns = now_boot;

        Ok(guard.build_snapshot(now_wall, now_boot))
    }

    pub fn execute(&self, cmd: EngineCommand) -> CoreResult<TimerSnapshot> {
        let now_wall = self.clock.wall_utc_ms();
        let now_boot = self.clock.continuous_boot_ns();
        let mut emitted: Vec<ShowEvent> = Vec::new();

        let snapshot = {
            let mut g = self.inner.write().expect("engine lock");

            match cmd {
                EngineCommand::Start => {
                    if g.show.segments.is_empty() {
                        return Err(CoreError::EmptyShow);
                    }
                    match g.run_state {
                        RunState::Running => {}
                        RunState::Paused => {
                            if let Some(ps) = g.pause_started_wall_utc_ms.take() {
                                g.segment_paused_total_ms += (now_wall - ps).max(0);
                            }
                            g.segment_started_boot_ns = Some(now_boot);
                            g.run_state = RunState::Running;
                            emitted.push(ShowEvent::ShowResumed {
                                show_id: g.show.id,
                                segment_id: g.active_segment_id,
                                timestamp_utc_ms: now_wall,
                            });
                        }
                        RunState::Idle | RunState::Completed => {
                            let target_id = g
                                .active_segment_id
                                .filter(|id| {
                                    g.show.segments.iter().any(|s| s.id == *id)
                                        && !g.skipped_ids.contains(id)
                                })
                                .or_else(|| {
                                    g.first_non_skipped_index().map(|i| g.show.segments[i].id)
                                })
                                .ok_or(CoreError::EmptyShow)?;

                            let run_id = Uuid::new_v4();
                            g.run_id = Some(run_id);
                            g.run_started_wall_utc_ms = Some(now_wall);
                            g.completed_ids.clear();
                            g.completed_elapsed_ms.clear();
                            g.show_prior_elapsed_ms = 0;
                            g.actuals_run = Some(ActualsRunSummary {
                                run_id,
                                show_id: g.show.id,
                                show_title: g.show.title.clone(),
                                started_at_utc_ms: now_wall,
                                ended_at_utc_ms: None,
                                rehearsal: g.rehearsal_mode,
                                entries: Vec::new(),
                            });

                            emitted.push(ShowEvent::ShowStarted {
                                show_id: g.show.id,
                                run_id,
                                rehearsal: g.rehearsal_mode,
                                timestamp_utc_ms: now_wall,
                            });
                            if let Some(ev) =
                                g.activate_segment(target_id, true, now_wall, now_boot)
                            {
                                emitted.push(ev);
                            }
                        }
                    }
                }

                EngineCommand::Pause => {
                    if g.run_state == RunState::Running {
                        g.segment_prior_elapsed_ms = g.current_segment_elapsed_ms(now_boot);
                        g.segment_started_boot_ns = None;
                        g.pause_started_wall_utc_ms = Some(now_wall);
                        g.run_state = RunState::Paused;
                        emitted.push(ShowEvent::ShowPaused {
                            show_id: g.show.id,
                            segment_id: g.active_segment_id,
                            timestamp_utc_ms: now_wall,
                        });
                    }
                }

                EngineCommand::Resume => {
                    if g.run_state == RunState::Paused {
                        if let Some(ps) = g.pause_started_wall_utc_ms.take() {
                            g.segment_paused_total_ms += (now_wall - ps).max(0);
                        }
                        g.segment_started_boot_ns = Some(now_boot);
                        g.run_state = RunState::Running;
                        emitted.push(ShowEvent::ShowResumed {
                            show_id: g.show.id,
                            segment_id: g.active_segment_id,
                            timestamp_utc_ms: now_wall,
                        });
                    }
                }

                EngineCommand::ToggleStartPause => {
                    drop(g);
                    let state = self.inner.read().expect("engine lock").run_state;
                    return match state {
                        RunState::Running => self.execute(EngineCommand::Pause),
                        RunState::Paused => self.execute(EngineCommand::Resume),
                        RunState::Idle | RunState::Completed => self.execute(EngineCommand::Start),
                    };
                }

                EngineCommand::ResetSegment => {
                    if let Some(seg_id) = g.active_segment_id {
                        let was_running = g.run_state == RunState::Running;
                        g.adjustments_ms.remove(&seg_id);
                        g.segment_prior_elapsed_ms = 0;
                        g.segment_paused_total_ms = 0;
                        g.fired_alert_ids.clear();
                        g.overtime_entered_for_active = false;
                        g.last_visual_state = VisualState::OnTrack;
                        if was_running {
                            g.segment_started_wall_utc_ms = Some(now_wall);
                            g.segment_started_boot_ns = Some(now_boot);
                        } else {
                            g.segment_started_boot_ns = None;
                        }
                        emitted.push(ShowEvent::ShowReset {
                            show_id: g.show.id,
                            segment_only: true,
                            timestamp_utc_ms: now_wall,
                        });
                    }
                }

                EngineCommand::ResetShow => {
                    let show_clone = g.show.clone();
                    let rehearsal = g.rehearsal_mode;
                    let speed = g.rehearsal_speed;
                    let rev = g.revision + 1;
                    *g = EngineInner::new(show_clone, now_wall, now_boot);
                    g.rehearsal_mode = rehearsal;
                    g.rehearsal_speed = speed;
                    g.revision = rev;
                    emitted.push(ShowEvent::ShowReset {
                        show_id: g.show.id,
                        segment_only: false,
                        timestamp_utc_ms: now_wall,
                    });
                }

                EngineCommand::NextSegment => {
                    if g.show.segments.is_empty() {
                        return Err(CoreError::EmptyShow);
                    }
                    let cur_idx = g.active_segment_index().unwrap_or(0);
                    let is_active_run = matches!(g.run_state, RunState::Running | RunState::Paused);
                    if is_active_run
                        && let Some(ev) = g.finalize_active_segment_actuals(now_wall, now_boot)
                    {
                        emitted.push(ev);
                    }

                    if let Some(next_idx) = g.next_non_skipped_index(cur_idx) {
                        let next_id = g.show.segments[next_idx].id;
                        let start_now = g.run_state == RunState::Running;
                        if let Some(ev) = g.activate_segment(next_id, start_now, now_wall, now_boot)
                        {
                            emitted.push(ev);
                        }
                    } else if is_active_run {
                        g.run_state = RunState::Completed;
                        g.segment_started_boot_ns = None;
                        if let Some(run) = g.actuals_run.as_mut() {
                            run.ended_at_utc_ms = Some(now_wall);
                        }
                        emitted.push(ShowEvent::ShowEnded {
                            show_id: g.show.id,
                            run_id: g.run_id,
                            timestamp_utc_ms: now_wall,
                        });
                    }
                }

                EngineCommand::PreviousSegment => {
                    if g.show.segments.is_empty() {
                        return Err(CoreError::EmptyShow);
                    }
                    let cur_idx = g.active_segment_index().unwrap_or(0);
                    if let Some(prev_idx) = g.prev_non_skipped_index(cur_idx) {
                        let prev_id = g.show.segments[prev_idx].id;
                        let start_now = g.run_state == RunState::Running;
                        if let Some(ev) = g.activate_segment(prev_id, start_now, now_wall, now_boot)
                        {
                            emitted.push(ev);
                        }
                    }
                }

                EngineCommand::JumpToSegment { segment_id } => {
                    if !g.show.segments.iter().any(|s| s.id == segment_id) {
                        return Err(CoreError::SegmentNotFound(segment_id.to_string()));
                    }
                    g.skipped_ids.remove(&segment_id);
                    if matches!(g.run_state, RunState::Running | RunState::Paused)
                        && let Some(ev) = g.finalize_active_segment_actuals(now_wall, now_boot)
                    {
                        emitted.push(ev);
                    }
                    let start_now = g.run_state == RunState::Running;
                    if let Some(ev) = g.activate_segment(segment_id, start_now, now_wall, now_boot)
                    {
                        emitted.push(ev);
                    }
                }

                EngineCommand::JumpToCueId { cue_id } => {
                    let target_id = g
                        .show
                        .segments
                        .iter()
                        .find(|s| s.cue_id.eq_ignore_ascii_case(&cue_id))
                        .map(|s| s.id)
                        .ok_or_else(|| CoreError::SegmentNotFound(cue_id.clone()))?;
                    drop(g);
                    return self.execute(EngineCommand::JumpToSegment {
                        segment_id: target_id,
                    });
                }

                EngineCommand::JumpToIndex { index } => {
                    let target_id = g
                        .show
                        .segments
                        .get(index)
                        .map(|s| s.id)
                        .ok_or_else(|| CoreError::SegmentNotFound(format!("index {index}")))?;
                    drop(g);
                    return self.execute(EngineCommand::JumpToSegment {
                        segment_id: target_id,
                    });
                }

                EngineCommand::SkipSegment { segment_id } => {
                    let seg = g
                        .show
                        .segments
                        .iter()
                        .find(|s| s.id == segment_id)
                        .cloned()
                        .ok_or_else(|| CoreError::SegmentNotFound(segment_id.to_string()))?;

                    g.skipped_ids.insert(segment_id);
                    let show_id = g.show.id;
                    let rehearsal = g.rehearsal_mode;
                    if let (Some(run_id), Some(run)) = (g.run_id, g.actuals_run.as_mut()) {
                        run.entries.push(ActualsEntry {
                            id: Uuid::new_v4(),
                            run_id,
                            show_id,
                            segment_id: seg.id,
                            cue_id: seg.cue_id.clone(),
                            title: seg.title.clone(),
                            planned_duration_ms: seg.planned_duration_ms,
                            adjusted_duration_ms: 0,
                            actual_started_utc_ms: None,
                            actual_ended_utc_ms: Some(now_wall),
                            actual_elapsed_ms: 0,
                            paused_total_ms: 0,
                            overtime_ms: 0,
                            variance_ms: -seg.planned_duration_ms,
                            was_skipped: true,
                            rehearsal,
                        });
                    }
                    emitted.push(ShowEvent::SegmentSkipped {
                        show_id: g.show.id,
                        segment_id: seg.id,
                        cue_id: seg.cue_id,
                        timestamp_utc_ms: now_wall,
                    });

                    // If skipping the currently active segment, advance immediately.
                    if g.active_segment_id == Some(segment_id) {
                        let cur_idx = g.active_segment_index().unwrap_or(0);
                        if let Some(next_idx) = g.next_non_skipped_index(cur_idx) {
                            let next_id = g.show.segments[next_idx].id;
                            let start_now = g.run_state == RunState::Running;
                            if let Some(ev) =
                                g.activate_segment(next_id, start_now, now_wall, now_boot)
                            {
                                emitted.push(ev);
                            }
                        } else {
                            g.run_state = RunState::Completed;
                            g.segment_started_boot_ns = None;
                            emitted.push(ShowEvent::ShowEnded {
                                show_id: g.show.id,
                                run_id: g.run_id,
                                timestamp_utc_ms: now_wall,
                            });
                        }
                    }
                }

                EngineCommand::UnskipSegment { segment_id } => {
                    g.skipped_ids.remove(&segment_id);
                }

                EngineCommand::AdjustCurrentDuration { delta_ms } => {
                    if let Some(seg) = g.active_segment().cloned() {
                        let entry = g.adjustments_ms.entry(seg.id).or_insert(0);
                        // Clamp so effective duration never drops below 0.
                        let new_adj = (*entry + delta_ms).max(-seg.planned_duration_ms);
                        *entry = new_adj;
                        let new_eff = (seg.planned_duration_ms + new_adj).max(0);
                        let elapsed = g.current_segment_elapsed_ms(now_boot);
                        let remaining = new_eff - elapsed;

                        // Re-arm future alerts with 5s hysteresis when extending a running segment.
                        if delta_ms > 0 {
                            let alerts = g.show.alerts_for_segment(&seg).to_vec();
                            for mark in alerts {
                                let should_rearm = match mark.trigger {
                                    AlertTrigger::TimeRemainingMs(t) => remaining > t + 5_000,
                                    AlertTrigger::OvertimeMs(_) => remaining > 5_000,
                                    AlertTrigger::PercentElapsed(p) => {
                                        new_eff > 0 && ((elapsed * 100) / new_eff) + 5 < p as i64
                                    }
                                };
                                if should_rearm {
                                    g.fired_alert_ids.remove(&mark.id);
                                }
                            }
                            if remaining > 0 {
                                g.overtime_entered_for_active = false;
                            }
                        }

                        emitted.push(ShowEvent::SegmentExtended {
                            show_id: g.show.id,
                            segment_id: seg.id,
                            cue_id: seg.cue_id,
                            delta_ms,
                            new_effective_ms: new_eff,
                            timestamp_utc_ms: now_wall,
                        });
                    }
                }

                EngineCommand::SetRehearsalMode {
                    enabled,
                    speed_multiplier,
                } => {
                    // Commit running elapsed time before changing speed so no time jumps occur.
                    if g.run_state == RunState::Running {
                        g.segment_prior_elapsed_ms = g.current_segment_elapsed_ms(now_boot);
                        g.segment_started_boot_ns = Some(now_boot);
                    }
                    g.rehearsal_mode = enabled;
                    g.rehearsal_speed = speed_multiplier.clamp(0.25, 20.0);
                }

                EngineCommand::SetStageMessage { message } => {
                    g.active_stage_message = Some(message.clone());
                    emitted.push(ShowEvent::StageMessageChanged {
                        show_id: g.show.id,
                        message: Some(message),
                        timestamp_utc_ms: now_wall,
                    });
                }

                EngineCommand::ClearStageMessage => {
                    g.active_stage_message = None;
                    emitted.push(ShowEvent::StageMessageChanged {
                        show_id: g.show.id,
                        message: None,
                        timestamp_utc_ms: now_wall,
                    });
                }

                EngineCommand::ReorderSegments { ordered_ids } => {
                    let mut by_id: HashMap<Uuid, Segment> =
                        g.show.segments.drain(..).map(|s| (s.id, s)).collect();
                    let mut reordered = Vec::with_capacity(by_id.len());
                    for id in ordered_ids {
                        if let Some(seg) = by_id.remove(&id) {
                            reordered.push(seg);
                        }
                    }
                    // Preserve any segments omitted from ordered_ids at the tail safely.
                    reordered.extend(by_id.into_values());
                    g.show.segments = reordered;
                }
            }

            g.revision += 1;
            g.build_snapshot(now_wall, now_boot)
        };

        for ev in emitted {
            let _ = self.events_tx.send(ev);
        }
        Ok(snapshot)
    }

    /// Periodic evaluation tick (e.g. 20Hz). Never accumulates drift; inspects anchor clocks,
    /// fires threshold alerts, handles auto-advance, detects NTP clock jumps, and emits ContinuousTick.
    pub fn tick(&self) -> TimerSnapshot {
        let now_wall = self.clock.wall_utc_ms();
        let now_boot = self.clock.continuous_boot_ns();
        let mut emitted: Vec<ShowEvent> = Vec::new();

        let snapshot = {
            let mut g = self.inner.write().expect("engine lock");

            // 1. Detect unexpected wall-clock NTP jumps (> 2.5s divergence from continuous monotonic boot clock).
            let wall_delta = now_wall - g.last_tick_wall_ms;
            let boot_delta = (now_boot.saturating_sub(g.last_tick_boot_ns) / 1_000_000) as i64;
            let clock_divergence = wall_delta - boot_delta;
            if clock_divergence.abs() > 2_500 {
                emitted.push(ShowEvent::ClockJumpDetected {
                    wall_drift_ms: clock_divergence,
                    timestamp_utc_ms: now_wall,
                });
            }
            g.last_tick_wall_ms = now_wall;
            g.last_tick_boot_ns = now_boot;

            // 2. Expire timed stage messages automatically.
            if let Some(ref msg) = g.active_stage_message
                && let Some(exp) = msg.expires_at_utc_ms
                && now_wall >= exp
            {
                g.active_stage_message = None;
                g.revision += 1;
                emitted.push(ShowEvent::StageMessageChanged {
                    show_id: g.show.id,
                    message: None,
                    timestamp_utc_ms: now_wall,
                });
            }

            // 3. Evaluate running segment alerts, visual state transitions, overtime, and auto-advance.
            if g.run_state == RunState::Running
                && let Some(seg) = g.active_segment().cloned()
            {
                let elapsed = g.current_segment_elapsed_ms(now_boot);
                let adj = g.adjustments_ms.get(&seg.id).copied().unwrap_or(0);
                let effective = (seg.planned_duration_ms + adj).max(0);
                let remaining = effective - elapsed;
                let overtime = if remaining < 0 { -remaining } else { 0 };

                // Fire alert marks whose threshold has been crossed.
                let alerts: Vec<AlertMark> = g.show.alerts_for_segment(&seg).to_vec();
                for mark in alerts {
                    if g.fired_alert_ids.contains(&mark.id) {
                        continue;
                    }
                    let crossed = match mark.trigger {
                        AlertTrigger::TimeRemainingMs(t) => remaining <= t,
                        AlertTrigger::OvertimeMs(t) => remaining < 0 && overtime >= t,
                        AlertTrigger::PercentElapsed(pct) => {
                            effective > 0 && (elapsed * 100) / effective >= pct as i64
                        }
                    };
                    if crossed {
                        g.fired_alert_ids.insert(mark.id.clone());
                        emitted.push(ShowEvent::AlertMarkReached {
                            show_id: g.show.id,
                            segment_id: seg.id,
                            cue_id: seg.cue_id.clone(),
                            alert: mark,
                            remaining_ms: remaining,
                            overtime_ms: overtime,
                            timestamp_utc_ms: now_wall,
                        });
                    }
                }

                // Overtime entry event
                if remaining < 0 && !g.overtime_entered_for_active {
                    g.overtime_entered_for_active = true;
                    emitted.push(ShowEvent::OvertimeEntered {
                        show_id: g.show.id,
                        segment_id: seg.id,
                        cue_id: seg.cue_id.clone(),
                        timestamp_utc_ms: now_wall,
                    });
                }

                // Visual state change event
                let new_visual = g.evaluate_visual_state(&seg, effective, elapsed);
                if new_visual != g.last_visual_state {
                    let prev = g.last_visual_state;
                    g.last_visual_state = new_visual;
                    emitted.push(ShowEvent::VisualStateChanged {
                        show_id: g.show.id,
                        segment_id: Some(seg.id),
                        previous: prev,
                        current: new_visual,
                        timestamp_utc_ms: now_wall,
                    });
                }

                // Auto-advance when segment reaches 0:00
                if seg.auto_advance && remaining <= 0 {
                    let cur_idx = g.active_segment_index().unwrap_or(0);
                    if let Some(ev) = g.finalize_active_segment_actuals(now_wall, now_boot) {
                        emitted.push(ev);
                    }
                    if let Some(next_idx) = g.next_non_skipped_index(cur_idx) {
                        let next_id = g.show.segments[next_idx].id;
                        if let Some(ev) = g.activate_segment(next_id, true, now_wall, now_boot) {
                            emitted.push(ev);
                        }
                    } else {
                        g.run_state = RunState::Completed;
                        g.segment_started_boot_ns = None;
                        if let Some(run) = g.actuals_run.as_mut() {
                            run.ended_at_utc_ms = Some(now_wall);
                        }
                        emitted.push(ShowEvent::ShowEnded {
                            show_id: g.show.id,
                            run_id: g.run_id,
                            timestamp_utc_ms: now_wall,
                        });
                    }
                    g.revision += 1;
                }
            }

            g.build_snapshot(now_wall, now_boot)
        };

        for ev in emitted {
            let _ = self.events_tx.send(ev);
        }
        let _ = self.events_tx.send(ShowEvent::ContinuousTick {
            snapshot: Box::new(snapshot.clone()),
        });
        snapshot
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::MockClock;
    use crate::model::TimingMode;

    fn make_test_show() -> ShowPlan {
        let mut plan = ShowPlan::new("Test Show", 1_700_000_000_000);
        let s1 = Segment::new("1", "Opening", 300); // 5m
        let mut s2 = Segment::new("2", "Break", 300); // 5m break absorbs overrun down to 2m
        s2.timing_mode = TimingMode::Break;
        s2.absorb_overrun = true;
        s2.min_break_duration_ms = 120_000;
        let s3 = Segment::new("3", "Closing", 300); // 5m
        plan.segments = vec![s1, s2, s3];
        plan
    }

    #[test]
    fn zero_drift_across_sleep_and_ntp_jump() {
        let clock = Arc::new(MockClock::new(1_700_000_000_000));
        let engine = ShowEngine::with_clock(make_test_show(), clock.clone());
        let mut rx = engine.subscribe();

        engine.execute(EngineCommand::Start).unwrap();
        // Normal 60s
        clock.advance_ms(60_000);
        // Simulate 2 minute screen lock / sleep
        clock.simulate_sleep_ms(120_000);
        let snap = engine.tick();
        assert_eq!(snap.segment_elapsed_ms, 180_000);
        assert_eq!(snap.segment_remaining_ms, 120_000);
        assert_eq!(snap.visual_state, VisualState::NearEnd);

        // Simulate a 10-second backward NTP jump: countdown MUST remain anchored to monotonic clock!
        clock.simulate_ntp_jump_ms(-10_000);
        let snap2 = engine.tick();
        assert_eq!(snap2.segment_elapsed_ms, 180_000);
        assert_eq!(snap2.segment_remaining_ms, 120_000);

        let mut saw_jump = false;
        while let Ok(ev) = rx.try_recv() {
            if matches!(ev, ShowEvent::ClockJumpDetected { .. }) {
                saw_jump = true;
            }
        }
        assert!(saw_jump, "expected ClockJumpDetected telemetry event");
    }

    #[test]
    fn break_absorbs_overrun_to_keep_schedule_on_time() {
        let clock = Arc::new(MockClock::new(1_700_000_000_000));
        let engine = ShowEngine::with_clock(make_test_show(), clock.clone());
        engine.execute(EngineCommand::Start).unwrap();

        // Segment 1 runs 6 minutes (1 min overrun on 5 min planned)
        clock.advance_ms(360_000);
        let snap = engine.tick();
        assert_eq!(snap.visual_state, VisualState::Overtime);
        assert_eq!(snap.segment_overtime_ms, 60_000);
        // Because Segment 2 (Break) absorbs up to 3 min of overrun, overall schedule variance is 0!
        assert_eq!(snap.schedule_variance_ms, 0);
        assert_eq!(snap.projection.entries[1].absorbed_overrun_ms, 60_000);
        assert_eq!(snap.projection.entries[1].effective_duration_ms, 240_000);
    }

    #[test]
    fn live_extension_preserves_planned_and_rearms_alerts() {
        let clock = Arc::new(MockClock::new(1_700_000_000_000));
        let engine = ShowEngine::with_clock(make_test_show(), clock.clone());
        engine.execute(EngineCommand::Start).unwrap();

        // Advance to 20s remaining (crosses 2m and 30s wrap)
        clock.advance_ms(280_000);
        let snap = engine.tick();
        assert_eq!(snap.visual_state, VisualState::Wrap);

        // Extend by +3 minutes -> now 3m20s remaining, planned remains 5m00s!
        let snap_ext = engine
            .execute(EngineCommand::AdjustCurrentDuration { delta_ms: 180_000 })
            .unwrap();
        assert_eq!(snap_ext.segment_planned_ms, 300_000);
        assert_eq!(snap_ext.segment_adjustment_ms, 180_000);
        assert_eq!(snap_ext.segment_effective_ms, 480_000);
        assert_eq!(snap_ext.visual_state, VisualState::OnTrack);
    }

    #[test]
    fn crash_recovery_resumes_with_offline_elapsed_time() {
        let clock = Arc::new(MockClock::new(1_700_000_000_000));
        let show = make_test_show();
        let engine = ShowEngine::with_clock(show.clone(), clock.clone());
        engine.execute(EngineCommand::Start).unwrap();
        clock.advance_ms(60_000);
        let saved = engine.persisted_live_state();

        // Simulate app crash and relaunch 45 seconds later
        clock.advance_ms(45_000);
        let recovered_engine = ShowEngine::with_clock(show, clock.clone());
        let snap = recovered_engine.restore_live_state(saved).unwrap();
        assert_eq!(snap.run_state, RunState::Running);
        assert_eq!(snap.segment_elapsed_ms, 105_000);
        assert_eq!(snap.segment_remaining_ms, 195_000);
    }

    #[test]
    fn actuals_log_records_completed_and_skipped_segments() {
        let clock = Arc::new(MockClock::new(1_700_000_000_000));
        let show = make_test_show();
        let seg2_id = show.segments[1].id;
        let engine = ShowEngine::with_clock(show, clock.clone());

        engine.execute(EngineCommand::Start).unwrap();
        clock.advance_ms(290_000);
        engine
            .execute(EngineCommand::SkipSegment {
                segment_id: seg2_id,
            })
            .unwrap();
        engine.execute(EngineCommand::NextSegment).unwrap(); // jumps over skipped seg2 into seg3
        clock.advance_ms(310_000);
        engine.execute(EngineCommand::NextSegment).unwrap(); // completes show

        let run = engine.current_actuals_run().expect("actuals run");
        assert_eq!(run.entries.len(), 3);
        assert!(run.entries.iter().any(|e| e.was_skipped && e.cue_id == "2"));
        assert!(
            run.entries
                .iter()
                .any(|e| e.cue_id == "1" && e.actual_elapsed_ms == 290_000)
        );
        assert!(
            run.entries
                .iter()
                .any(|e| e.cue_id == "3" && e.overtime_ms == 10_000)
        );
    }
}
