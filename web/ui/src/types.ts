export type TimingMode = 'duration' | 'fixed_start' | 'break' | 'optional'
export type VisualState = 'on_track' | 'near_end' | 'wrap' | 'overtime'
export type RunState = 'idle' | 'running' | 'paused' | 'completed'
export type SegmentStatus = 'pending' | 'active' | 'completed' | 'skipped'
export type ColorSafeMode =
	| 'standard'
	| 'high_contrast'
	| 'deuteranopia_safe'
	| 'protanopia_safe'
	| 'tritanopia_safe'
export type ClockFormat = 'twelve_hour' | 'twenty_four_hour'
export type StageLayout = 'presenter' | 'minimal' | 'backstage'

export interface SegmentGroup {
	id: string
	title: string
	color_token: string
	collapsed: boolean
	order_index: number
}

export interface AlertMark {
	id: string
	label: string
	trigger:
		| { type: 'time_remaining_ms'; value: number }
		| { type: 'overtime_ms'; value: number }
		| { type: 'percent_elapsed'; value: number }
	visual_state: VisualState
	sound: { type: string; value?: string }
	vibrate: boolean
	notify: boolean
	flash_stage: boolean
}

export interface Segment {
	id: string
	cue_id: string
	group_id: string | null
	title: string
	speaker: string
	notes: string
	timing_mode: TimingMode
	planned_duration_ms: number
	fixed_start_time: string | null
	hard_out: boolean
	absorb_overrun: boolean
	min_break_duration_ms: number
	auto_advance: boolean
	skippable: boolean
	alert_overrides: AlertMark[] | null
}

export interface ShowPlan {
	id: string
	schema_version: number
	title: string
	subtitle: string
	timezone: string
	scheduled_start_utc_ms: number | null
	default_alerts: AlertMark[]
	groups: SegmentGroup[]
	segments: Segment[]
	created_at_utc_ms: number
	updated_at_utc_ms: number
}

export interface StageMessage {
	text: string
	urgent: boolean
	flash: boolean
	issued_at_utc_ms: number
	expires_at_utc_ms: number | null
}

export interface ProjectedSegmentEntry {
	segment_id: string
	cue_id: string
	title: string
	status: SegmentStatus
	planned_duration_ms: number
	effective_duration_ms: number
	absorbed_overrun_ms: number
	projected_start_utc_ms: number
	projected_end_utc_ms: number
	fixed_time_conflict: boolean
}

export interface ScheduleProjection {
	show_planned_total_ms: number
	show_elapsed_ms: number
	show_remaining_ms: number
	baseline_end_utc_ms: number
	projected_end_utc_ms: number
	schedule_variance_ms: number
	entries: ProjectedSegmentEntry[]
}

export interface TimerSnapshot {
	revision: number
	timestamp_utc_ms: number
	show_id: string
	show_title: string
	run_id: string | null
	run_state: RunState
	rehearsal_mode: boolean
	rehearsal_speed: number
	visual_state: VisualState
	active_segment_index: number | null
	active_segment_id: string | null
	active_cue_id: string | null
	active_segment_title: string | null
	active_segment_speaker: string | null
	active_segment_notes: string | null
	next_segment_id: string | null
	next_cue_id: string | null
	next_segment_title: string | null
	segment_planned_ms: number
	segment_adjustment_ms: number
	segment_effective_ms: number
	segment_elapsed_ms: number
	segment_remaining_ms: number
	segment_overtime_ms: number
	progress_ratio: number
	show_elapsed_ms: number
	show_remaining_ms: number
	projected_end_utc_ms: number
	schedule_variance_ms: number
	skipped_segment_ids: string[]
	completed_segment_ids: string[]
	active_stage_message: StageMessage | null
	projection: ScheduleProjection
}

export interface ActualsEntry {
	id: string
	run_id: string
	show_id: string
	segment_id: string
	cue_id: string
	title: string
	planned_duration_ms: number
	adjusted_duration_ms: number
	actual_started_utc_ms: number | null
	actual_ended_utc_ms: number | null
	actual_elapsed_ms: number
	paused_total_ms: number
	overtime_ms: number
	variance_ms: number
	was_skipped: boolean
	rehearsal: boolean
}

export interface ActualsRunSummary {
	run_id: string
	show_id: string
	show_title: string
	started_at_utc_ms: number
	ended_at_utc_ms: number | null
	rehearsal: boolean
	entries: ActualsEntry[]
}

export interface AppSettings {
	ui_text_scale: number
	stage_text_scale: number
	color_safe_mode: ColorSafeMode
	clock_format: ClockFormat
	sound_enabled: boolean
	audio_device_name: string | null
	master_volume: number
	vibration_enabled: boolean
	notifications_enabled: boolean
	edit_lock_when_live: boolean
	hold_to_confirm_reset_ms: number
	hold_to_confirm_jump_ms: number
	start_outputs_disarmed: boolean
	default_stage_layout: StageLayout
	preferred_stage_monitor: string | null
}

export interface SyncConfig {
	role: 'standalone' | 'leader' | 'follower' | 'hot_standby'
	bind_interface: string
	port: number
	auth_token: string | null
	leader_url: string | null
	device_name: string
	enable_mdns: boolean
	default_ws_role: 'viewer' | 'producer' | 'operator'
}

export interface DiscoveredPeer {
	instance_name: string
	host: string
	ip: string
	port: number
	role: string
	show_title: string
	last_seen_utc_ms: number
}

export interface SyncStatus {
	role: string
	listening: boolean
	listening_url: string | null
	stage_display_url: string | null
	connected_clients: number
	leader_connected: boolean
	clock_offset_ms: number
	rtt_ms: number
	discovered_peers: DiscoveredPeer[]
	last_error: string | null
}

export interface AdapterStatus {
	id: string
	name: string
	direction: 'inbound' | 'outbound' | 'system'
	protocol: string
	health: 'disabled' | 'connecting' | 'listening' | 'connected' | 'degraded' | 'error'
	endpoint: string | null
	packets_in: number
	packets_out: number
	last_activity_utc_ms: number | null
	last_message: string | null
	last_error: string | null
}

export interface ControlStatusSnapshot {
	outputs_armed: boolean
	test_mode: boolean
	suppress_in_rehearsal: boolean
	adapters: AdapterStatus[]
	active_dmx_universes: number[]
}

export interface AuditEntry {
	id: number
	timestamp_utc_ms: number
	direction: 'inbound' | 'outbound' | 'system'
	protocol: string
	severity: 'info' | 'warn' | 'error' | 'blocked'
	summary: string
	detail: string | null
}

export interface DiagnosticIssue {
	level: 'ok' | 'warning' | 'error'
	code: string
	title: string
	detail: string
	remediation: string
}

export interface LocalNetworkInterface {
	name: string
	ipv4: string
	netmask: string | null
	broadcast: string | null
	is_loopback: boolean
}

export interface NetworkDiagnosticReport {
	interfaces: LocalNetworkInterface[]
	issues: DiagnosticIssue[]
	artnet_nodes: Array<{ ip: string; short_name: string; long_name: string; port: number; universes: number[] }>
	sacn_sources: Array<{ cid: string; source_name: string; ip: string; universe: number; priority: number; preview_data: boolean }>
}

export interface CueMapping {
	id: string
	name: string
	enabled: boolean
	trigger: Record<string, unknown>
	action: Record<string, unknown>
	cooldown_ms: number | null
	notes: string
}

export interface CuePreset {
	id: string
	name: string
	category: string
	description: string
	mappings: CueMapping[]
}

export interface ShowControlConfig {
	inputs: {
		osc_in: {
			enabled: boolean
			bind_interface: string
			port: number
			feedback_enabled: boolean
			feedback_target_host: string
			feedback_target_port: number
		}
		companion: {
			enabled: boolean
			bind_interface: string
			port: number
			auth_token: string | null
		}
		midi_in: {
			enabled: boolean
			port_name: string | null
			accept_msc: boolean
			msc_device_id: number
			bindings: Array<{ channel: number; note_or_cc: number; is_cc: boolean; command_name: string; argument: string | null }>
		}
		net_in: {
			enabled: boolean
			transport: 'tcp' | 'udp'
			bind_interface: string
			port: number
			rules: Array<{ match_prefix: string; command_name: string; argument: string | null }>
		}
		gpi_in: {
			enabled: boolean
			serial_port: string | null
			baud_rate: number
			debounce_ms: number
			bindings: Array<{ token: string; command_name: string; argument: string | null }>
		}
	}
	outputs: {
		start_disarmed: boolean
		suppress_in_rehearsal: boolean
		default_cooldown_ms: number
		artnet: {
			enabled: boolean
			bind_interface: string
			port: number
			target_ip: string
			broadcast: boolean
			net: number
			subnet: number
			universes: number[]
			refresh_hz: number
			merge_mode: 'htp' | 'ltp'
		}
		sacn: {
			enabled: boolean
			bind_interface: string
			source_name: string
			priority: number
			use_multicast: boolean
			unicast_targets: string[]
			universes: number[]
			preview_flag_in_test_mode: boolean
			refresh_hz: number
			merge_mode: 'htp' | 'ltp'
		}
		osc_targets: Array<{
			id: string
			name: string
			host: string
			port: number
			bind_interface: string
			enabled: boolean
		}>
		midi_out: {
			enabled: boolean
			port_name: string | null
			default_msc_device_id: number
			default_msc_format: number
		}
		net_targets: Array<{
			id: string
			name: string
			transport: 'tcp' | 'udp'
			host: string
			port: number
			append_newline: boolean
			enabled: boolean
		}>
		webhook_targets: Array<{
			id: string
			name: string
			base_url: string
			auth_header: string | null
			timeout_ms: number
			enabled: boolean
		}>
		relay_targets: Array<{
			id: string
			name: string
			driver: Record<string, unknown>
			enabled: boolean
		}>
	}
	global_mappings: CueMapping[]
	per_show_mappings: Record<string, CueMapping[]>
	presets: CuePreset[]
}

export interface MonitorInfo {
	index: number
	name: string
	width: number
	height: number
	x: number
	y: number
	is_primary: boolean
}

export interface HardwareInventory {
	network_interfaces: LocalNetworkInterface[]
	midi_devices: { inputs: string[]; outputs: string[] }
	serial_ports: Array<{ name: string; description: string }>
	audio_outputs: string[]
}
