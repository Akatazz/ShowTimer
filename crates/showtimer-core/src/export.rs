use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::model::{ActualsRunSummary, SHOW_SCHEMA_VERSION, ShowPlan};

/// Portable cross-platform `.showtimer` bundle format (Windows <-> macOS).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShowTimerBundle {
    pub format: String,
    pub schema_version: u32,
    pub exported_at_utc_ms: i64,
    pub show: ShowPlan,
    /// Optional serialized per-show cue mappings JSON payload (opaque to core).
    pub cue_mappings_json: Option<serde_json::Value>,
}

pub fn export_show_bundle_json(
    show: &ShowPlan,
    cue_mappings_json: Option<serde_json::Value>,
    now_utc_ms: i64,
) -> CoreResult<String> {
    let bundle = ShowTimerBundle {
        format: "showtimer-bundle".to_string(),
        schema_version: SHOW_SCHEMA_VERSION,
        exported_at_utc_ms: now_utc_ms,
        show: show.clone(),
        cue_mappings_json,
    };
    Ok(serde_json::to_string_pretty(&bundle)?)
}

pub fn import_show_bundle_json(raw: &str) -> CoreResult<ShowTimerBundle> {
    let bundle: ShowTimerBundle = serde_json::from_str(raw)?;
    if bundle.schema_version > SHOW_SCHEMA_VERSION {
        return Err(CoreError::UnsupportedSchemaVersion {
            found: bundle.schema_version,
            supported: SHOW_SCHEMA_VERSION,
        });
    }
    Ok(bundle)
}

pub fn format_duration_hms(ms: i64) -> String {
    let negative = ms < 0;
    let total_secs = ms.unsigned_abs() / 1000;
    let hours = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    let prefix = if negative { "-" } else { "" };
    if hours > 0 {
        format!("{prefix}{hours:02}:{mins:02}:{secs:02}")
    } else {
        format!("{prefix}{mins:02}:{secs:02}")
    }
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Exports the Run of Show plan as a standard CSV rundown sheet.
pub fn export_rundown_csv(show: &ShowPlan) -> String {
    let mut out = String::from("Cue,Group,Title,Speaker,Mode,Planned Duration,Fixed Start,Notes\n");
    let group_names: std::collections::HashMap<_, _> = show
        .groups
        .iter()
        .map(|g| (g.id, g.title.as_str()))
        .collect();

    for seg in &show.segments {
        let group = seg
            .group_id
            .and_then(|gid| group_names.get(&gid).copied())
            .unwrap_or("");
        let line = format!(
            "{},{},{},{},{:?},{},{},{}\n",
            csv_escape(&seg.cue_id),
            csv_escape(group),
            csv_escape(&seg.title),
            csv_escape(&seg.speaker),
            seg.timing_mode,
            format_duration_hms(seg.planned_duration_ms),
            csv_escape(seg.fixed_start_time.as_deref().unwrap_or("")),
            csv_escape(&seg.notes),
        );
        out.push_str(&line);
    }
    out
}

/// Exports the Run of Show as a clean Markdown cue sheet.
pub fn export_rundown_markdown(show: &ShowPlan) -> String {
    let mut out = format!("# {}\n", show.title);
    if !show.subtitle.is_empty() {
        out.push_str(&format!("_{}_\n", show.subtitle));
    }
    out.push_str("\n| Cue | Segment | Speaker | Mode | Duration | Fixed Start | Notes |\n");
    out.push_str("| --- | --- | --- | --- | ---: | --- | --- |\n");
    for seg in &show.segments {
        out.push_str(&format!(
            "| {} | {} | {} | {:?} | {} | {} | {} |\n",
            seg.cue_id,
            seg.title.replace('|', "\\|"),
            seg.speaker.replace('|', "\\|"),
            seg.timing_mode,
            format_duration_hms(seg.planned_duration_ms),
            seg.fixed_start_time.as_deref().unwrap_or("—"),
            seg.notes.replace('|', "\\|").replace('\n', " "),
        ));
    }
    out
}

/// Exports post-show Actuals Log comparing Planned vs. Actual durations, overtime, and variance.
pub fn export_actuals_csv(run: &ActualsRunSummary) -> String {
    let mut out = String::from(
        "Cue,Title,Rehearsal,Skipped,Planned,Adjusted,Actual Elapsed,Paused,Overtime,Variance\n",
    );
    for entry in &run.entries {
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{}\n",
            csv_escape(&entry.cue_id),
            csv_escape(&entry.title),
            entry.rehearsal,
            entry.was_skipped,
            format_duration_hms(entry.planned_duration_ms),
            format_duration_hms(entry.adjusted_duration_ms),
            format_duration_hms(entry.actual_elapsed_ms),
            format_duration_hms(entry.paused_total_ms),
            format_duration_hms(entry.overtime_ms),
            format_duration_hms(entry.variance_ms),
        ));
    }
    out
}
