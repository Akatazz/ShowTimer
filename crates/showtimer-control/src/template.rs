use showtimer_core::TimerSnapshot;
use showtimer_core::export::format_duration_hms;

/// Template variable context populated on every ShowEvent dispatch.
#[derive(Debug, Clone)]
pub struct TemplateContext {
    pub show_title: String,
    pub segment_title: String,
    pub segment_cue_id: String,
    pub segment_speaker: String,
    pub remaining_hms: String,
    pub remaining_sec: i64,
    pub overtime_hms: String,
    pub overtime_sec: i64,
    pub variance_sec: i64,
    pub visual_state: String,
    pub run_state: String,
    pub alert_label: String,
    pub stage_message: String,
}

impl TemplateContext {
    pub fn from_snapshot(snap: &TimerSnapshot, alert_label: Option<&str>) -> Self {
        Self {
            show_title: snap.show_title.clone(),
            segment_title: snap.active_segment_title.clone().unwrap_or_default(),
            segment_cue_id: snap.active_cue_id.clone().unwrap_or_default(),
            segment_speaker: snap.active_segment_speaker.clone().unwrap_or_default(),
            remaining_hms: format_duration_hms(snap.segment_remaining_ms),
            remaining_sec: snap.segment_remaining_ms / 1000,
            overtime_hms: format_duration_hms(snap.segment_overtime_ms),
            overtime_sec: snap.segment_overtime_ms / 1000,
            variance_sec: snap.schedule_variance_ms / 1000,
            visual_state: format!("{:?}", snap.visual_state).to_lowercase(),
            run_state: format!("{:?}", snap.run_state).to_lowercase(),
            alert_label: alert_label.unwrap_or_default().to_string(),
            stage_message: snap
                .active_stage_message
                .as_ref()
                .map(|m| m.text.clone())
                .unwrap_or_default(),
        }
    }

    pub fn render(&self, template: &str) -> String {
        template
            .replace("{{show.title}}", &self.show_title)
            .replace("{{segment.title}}", &self.segment_title)
            .replace("{{segment.cue_id}}", &self.segment_cue_id)
            .replace("{{segment.speaker}}", &self.segment_speaker)
            .replace("{{remaining_hms}}", &self.remaining_hms)
            .replace("{{remaining_sec}}", &self.remaining_sec.to_string())
            .replace("{{overtime_hms}}", &self.overtime_hms)
            .replace("{{overtime_sec}}", &self.overtime_sec.to_string())
            .replace("{{variance_sec}}", &self.variance_sec.to_string())
            .replace("{{visual_state}}", &self.visual_state)
            .replace("{{run_state}}", &self.run_state)
            .replace("{{alert.label}}", &self.alert_label)
            .replace("{{stage_message}}", &self.stage_message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use showtimer_core::{ShowEngine, ShowPlan};

    #[test]
    fn interpolates_cue_templates() {
        let engine = ShowEngine::new(ShowPlan::sample_live_event(1_700_000_000_000));
        let snap = engine.snapshot();
        let ctx = TemplateContext::from_snapshot(&snap, Some("2 Minutes Left"));
        assert_eq!(
            ctx.render("/eos/cue/{{segment.cue_id}}/fire"),
            "/eos/cue/1/fire"
        );
        assert!(
            ctx.render("{{alert.label}}: {{segment.title}}")
                .contains("2 Minutes Left")
        );
    }
}
