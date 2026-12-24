import type { CompanionVariableDefinition } from '@companion-module/base'

export const VARIABLE_DEFINITIONS: CompanionVariableDefinition[] = [
	{ variableId: 'show_title', name: 'Active Show Title' },
	{ variableId: 'current_title', name: 'Current Segment Title' },
	{ variableId: 'current_cue_id', name: 'Current Cue ID' },
	{ variableId: 'next_title', name: 'Next Segment Title' },
	{ variableId: 'next_cue_id', name: 'Next Cue ID' },
	{ variableId: 'remaining_hms', name: 'Current Segment Remaining / Overtime (MM:SS)' },
	{ variableId: 'elapsed_hms', name: 'Current Segment Elapsed' },
	{ variableId: 'overtime_hms', name: 'Current Segment Overtime' },
	{ variableId: 'show_remaining_hms', name: 'Overall Event Remaining' },
	{ variableId: 'variance_hms', name: 'Schedule Variance (-Ahead / +Behind)' },
	{ variableId: 'visual_state', name: 'Visual State (on_track / near_end / wrap / overtime)' },
	{ variableId: 'run_state', name: 'Run State (idle / running / paused / completed)' },
	{ variableId: 'outputs_armed', name: 'External Outputs State (ARMED / DISARMED)' },
	{ variableId: 'rehearsal_mode', name: 'Rehearsal Mode (ON / OFF)' },
]
