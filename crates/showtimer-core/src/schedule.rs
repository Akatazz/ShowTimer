use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Local, NaiveTime, TimeZone, Utc};
use uuid::Uuid;

use crate::model::{
    ProjectedSegmentEntry, ScheduleProjection, SegmentStatus, ShowPlan, TimingMode,
};

/// Input parameters for computing a deterministic schedule projection.
pub struct ScheduleEvalInput<'a> {
    pub show: &'a ShowPlan,
    pub now_utc_ms: i64,
    pub run_started_wall_utc_ms: Option<i64>,
    pub active_segment_id: Option<Uuid>,
    pub active_elapsed_ms: i64,
    pub adjustments_ms: &'a HashMap<Uuid, i64>,
    pub skipped_ids: &'a HashSet<Uuid>,
    pub completed_ids: &'a HashSet<Uuid>,
    pub completed_elapsed_ms: &'a HashMap<Uuid, i64>,
}

/// Parses an "HH:MM" or "HH:MM:SS" wall-clock time string onto the same calendar day as `anchor_utc_ms`.
pub fn resolve_fixed_start_utc_ms(
    fixed_time: &str,
    anchor_utc_ms: i64,
    timezone: &str,
) -> Option<i64> {
    let naive = NaiveTime::parse_from_str(fixed_time, "%H:%M:%S")
        .or_else(|_| NaiveTime::parse_from_str(fixed_time, "%H:%M"))
        .ok()?;

    if timezone.eq_ignore_ascii_case("UTC") {
        let dt = DateTime::<Utc>::from_timestamp_millis(anchor_utc_ms)?;
        let candidate = dt.date_naive().and_time(naive);
        Some(Utc.from_utc_datetime(&candidate).timestamp_millis())
    } else {
        let dt_utc = DateTime::<Utc>::from_timestamp_millis(anchor_utc_ms)?;
        let dt_local = dt_utc.with_timezone(&Local);
        let candidate = dt_local.date_naive().and_time(naive);
        let local_dt = Local
            .from_local_datetime(&candidate)
            .earliest()
            .or_else(|| Local.from_local_datetime(&candidate).latest())?;
        Some(local_dt.with_timezone(&Utc).timestamp_millis())
    }
}

/// Evaluates the complete timetable projection, break overrun absorption, fixed-time conflicts,
/// remaining time, projected finish time, and ahead/behind schedule variance.
pub fn compute_projection(input: &ScheduleEvalInput<'_>) -> ScheduleProjection {
    let show = input.show;
    let baseline_start_utc_ms = show
        .scheduled_start_utc_ms
        .or(input.run_started_wall_utc_ms)
        .unwrap_or(input.now_utc_ms);

    // 1. Compute baseline planned timetable (assuming no skips, no manual adjustments, no overrun).
    let mut baseline_cursor = baseline_start_utc_ms;
    let mut baseline_planned_total_ms: i64 = 0;
    let mut baseline_starts: HashMap<Uuid, i64> = HashMap::with_capacity(show.segments.len());

    for seg in &show.segments {
        if seg.timing_mode == TimingMode::FixedStart
            && let Some(ref ts) = seg.fixed_start_time
            && let Some(fixed_ms) =
                resolve_fixed_start_utc_ms(ts, baseline_start_utc_ms, &show.timezone)
            && fixed_ms > baseline_cursor
        {
            baseline_cursor = fixed_ms;
        }
        baseline_starts.insert(seg.id, baseline_cursor);
        baseline_cursor += seg.planned_duration_ms.max(0);
        baseline_planned_total_ms += seg.planned_duration_ms.max(0);
    }
    let baseline_end_utc_ms = baseline_cursor;

    // 2. Walk live/projected timetable incorporating completed actuals, active overrun/adjustments,
    //    skipped segments, Break overrun absorption, and FixedStart anchors.
    let mut cursor = input
        .run_started_wall_utc_ms
        .unwrap_or(baseline_start_utc_ms);
    let mut show_elapsed_ms: i64 = 0;
    let mut show_remaining_ms: i64 = 0;
    let mut entries = Vec::with_capacity(show.segments.len());

    for seg in &show.segments {
        let is_skipped = input.skipped_ids.contains(&seg.id);
        let is_completed = input.completed_ids.contains(&seg.id);
        let is_active = input.active_segment_id == Some(seg.id);
        let adj = input.adjustments_ms.get(&seg.id).copied().unwrap_or(0);
        let base_effective = (seg.planned_duration_ms + adj).max(0);

        if is_skipped {
            entries.push(ProjectedSegmentEntry {
                segment_id: seg.id,
                cue_id: seg.cue_id.clone(),
                title: seg.title.clone(),
                status: SegmentStatus::Skipped,
                planned_duration_ms: seg.planned_duration_ms,
                effective_duration_ms: 0,
                absorbed_overrun_ms: 0,
                projected_start_utc_ms: cursor,
                projected_end_utc_ms: cursor,
                fixed_time_conflict: false,
            });
            continue;
        }

        if is_completed {
            let actual = input
                .completed_elapsed_ms
                .get(&seg.id)
                .copied()
                .unwrap_or(base_effective)
                .max(0);
            let start = cursor;
            let end = cursor + actual;
            show_elapsed_ms += actual;
            cursor = end;
            entries.push(ProjectedSegmentEntry {
                segment_id: seg.id,
                cue_id: seg.cue_id.clone(),
                title: seg.title.clone(),
                status: SegmentStatus::Completed,
                planned_duration_ms: seg.planned_duration_ms,
                effective_duration_ms: actual,
                absorbed_overrun_ms: 0,
                projected_start_utc_ms: start,
                projected_end_utc_ms: end,
                fixed_time_conflict: false,
            });
            continue;
        }

        if is_active {
            let active_elapsed = input.active_elapsed_ms.max(0);
            // Active segment started at now - active_elapsed if running, or cursor.
            let start = (input.now_utc_ms - active_elapsed).max(cursor.min(input.now_utc_ms));
            let remaining = (base_effective - active_elapsed).max(0);
            // If already in overtime, projected end is at least now_utc_ms.
            let end = if active_elapsed > base_effective {
                input.now_utc_ms
            } else {
                input.now_utc_ms + remaining
            };
            show_elapsed_ms += active_elapsed;
            show_remaining_ms += remaining;
            cursor = end;

            entries.push(ProjectedSegmentEntry {
                segment_id: seg.id,
                cue_id: seg.cue_id.clone(),
                title: seg.title.clone(),
                status: SegmentStatus::Active,
                planned_duration_ms: seg.planned_duration_ms,
                effective_duration_ms: base_effective.max(active_elapsed),
                absorbed_overrun_ms: 0,
                projected_start_utc_ms: start,
                projected_end_utc_ms: end,
                fixed_time_conflict: false,
            });
            continue;
        }

        // Pending future segment
        let mut fixed_conflict = false;
        let mut start = cursor;
        if seg.timing_mode == TimingMode::FixedStart
            && let Some(ref ts) = seg.fixed_start_time
            && let Some(fixed_ms) =
                resolve_fixed_start_utc_ms(ts, baseline_start_utc_ms, &show.timezone)
        {
            if cursor > fixed_ms {
                fixed_conflict = true;
                if seg.hard_out {
                    // Hard-out flags conflict and snaps start to fixed anchor for downstream clarity.
                    start = fixed_ms;
                }
            } else {
                start = fixed_ms;
            }
        }

        let mut effective_duration = base_effective;
        let mut absorbed = 0;

        // If this pending segment is a Break configured to absorb overrun, trim its duration
        // down to min_break_duration_ms to recover behind-schedule drift.
        if seg.timing_mode == TimingMode::Break
            && seg.absorb_overrun
            && let Some(&planned_start) = baseline_starts.get(&seg.id)
        {
            let current_behind_ms = start - planned_start;
            if current_behind_ms > 0 {
                let min_dur = seg.min_break_duration_ms.max(0).min(effective_duration);
                let max_trimmable = effective_duration - min_dur;
                absorbed = current_behind_ms.min(max_trimmable);
                effective_duration -= absorbed;
            }
        }

        let end = start + effective_duration;
        show_remaining_ms += effective_duration;
        cursor = end;

        entries.push(ProjectedSegmentEntry {
            segment_id: seg.id,
            cue_id: seg.cue_id.clone(),
            title: seg.title.clone(),
            status: SegmentStatus::Pending,
            planned_duration_ms: seg.planned_duration_ms,
            effective_duration_ms: effective_duration,
            absorbed_overrun_ms: absorbed,
            projected_start_utc_ms: start,
            projected_end_utc_ms: end,
            fixed_time_conflict: fixed_conflict,
        });
    }

    let projected_end_utc_ms = cursor;
    let schedule_variance_ms = projected_end_utc_ms - baseline_end_utc_ms;

    ScheduleProjection {
        show_planned_total_ms: baseline_planned_total_ms,
        show_elapsed_ms,
        show_remaining_ms,
        baseline_end_utc_ms,
        projected_end_utc_ms,
        schedule_variance_ms,
        entries,
    }
}
