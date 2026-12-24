import type { CompanionActionDefinitions } from '@companion-module/base'

export function buildActionDefinitions(
	sendAction: (action: string, argument?: string) => void,
): CompanionActionDefinitions {
	return {
		start: {
			name: 'Timer: Start',
			options: [],
			callback: () => sendAction('start'),
		},
		pause: {
			name: 'Timer: Pause',
			options: [],
			callback: () => sendAction('pause'),
		},
		resume: {
			name: 'Timer: Resume',
			options: [],
			callback: () => sendAction('resume'),
		},
		toggle: {
			name: 'Timer: Toggle Start / Pause',
			options: [],
			callback: () => sendAction('toggle'),
		},
		next: {
			name: 'Rundown: Next Segment',
			options: [],
			callback: () => sendAction('next'),
		},
		prev: {
			name: 'Rundown: Previous Segment',
			options: [],
			callback: () => sendAction('prev'),
		},
		reset_segment: {
			name: 'Timer: Reset Current Segment',
			options: [],
			callback: () => sendAction('reset_segment'),
		},
		reset_show: {
			name: 'Timer: Reset Entire Show',
			options: [],
			callback: () => sendAction('reset_show'),
		},
		jump_cue: {
			name: 'Rundown: Jump to Cue ID',
			options: [
				{
					type: 'textinput',
					id: 'cue_id',
					label: 'Cue ID (e.g. 1, 2.5, A1)',
					default: '1',
				},
			],
			callback: (ev) => sendAction('jump_cue', String(ev.options.cue_id ?? '')),
		},
		adjust_time: {
			name: 'Timer: Adjust Segment Time (+/- Seconds)',
			options: [
				{
					type: 'number',
					id: 'seconds',
					label: 'Delta Seconds (e.g. 60 or -30)',
					default: 60,
					min: -3600,
					max: 3600,
				},
			],
			callback: (ev) => sendAction('adjust', String(ev.options.seconds ?? 0)),
		},
		stage_message: {
			name: 'Stage Display: Send Flash Message',
			options: [
				{
					type: 'textinput',
					id: 'text',
					label: 'Message Text (empty clears)',
					default: 'WRAP UP PLEASE',
				},
			],
			callback: (ev) => sendAction('message', String(ev.options.text ?? '')),
		},
		clear_message: {
			name: 'Stage Display: Clear Flash Message',
			options: [],
			callback: () => sendAction('clear_message'),
		},
		outputs_arm: {
			name: 'Show Control: Set External Outputs Armed / Disarmed',
			options: [
				{
					type: 'dropdown',
					id: 'state',
					label: 'Output Master Gate',
					default: 'outputs_disarm',
					choices: [
						{ id: 'outputs_arm', label: 'ARM Outputs (Live)' },
						{ id: 'outputs_disarm', label: 'DISARM Outputs (Safe)' },
					],
				},
			],
			callback: (ev) => sendAction(String(ev.options.state)),
		},
		emergency_release: {
			name: 'Show Control: PANIC / Release DMX & Disarm All',
			options: [],
			callback: () => sendAction('panic'),
		},
	}
}
