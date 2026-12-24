export interface ShowTimerModuleConfig {
	host: string
	port: number
	token?: string
}

export interface CompanionFeedbackFlags {
	is_running: boolean
	is_paused: boolean
	is_idle: boolean
	visual_state: 'on_track' | 'near_end' | 'wrap' | 'overtime' | string
	is_overtime: boolean
	is_behind_schedule: boolean
	is_ahead_schedule: boolean
	outputs_armed: boolean
	test_mode: boolean
	rehearsal_mode: boolean
	active_cue_id: string
}

export interface CompanionStatePayload {
	type: 'companion_state'
	variables: Record<string, string>
	feedbacks: CompanionFeedbackFlags
}

export const DEFAULT_FEEDBACK_FLAGS: CompanionFeedbackFlags = {
	is_running: false,
	is_paused: false,
	is_idle: true,
	visual_state: 'on_track',
	is_overtime: false,
	is_behind_schedule: false,
	is_ahead_schedule: false,
	outputs_armed: false,
	test_mode: false,
	rehearsal_mode: false,
	active_cue_id: '',
}

export interface CompanionActionMessage {
	action: string
	argument?: string
}

export function formatActionMessage(action: string, argument?: string): string {
	const payload: CompanionActionMessage = argument !== undefined ? { action, argument } : { action }
	return JSON.stringify(payload)
}
