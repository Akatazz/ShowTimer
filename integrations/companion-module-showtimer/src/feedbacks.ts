import { combineRgb, type CompanionFeedbackDefinitions } from '@companion-module/base'
import type { CompanionFeedbackFlags } from './types.js'

export function buildFeedbackDefinitions(
	getFlags: () => CompanionFeedbackFlags,
): CompanionFeedbackDefinitions {
	return {
		timer_running: {
			type: 'boolean',
			name: 'Timer is Running',
			description: 'Highlights button when the live timer is actively counting',
			defaultStyle: {
				bgcolor: combineRgb(22, 163, 74),
				color: combineRgb(255, 255, 255),
			},
			options: [],
			callback: () => getFlags().is_running,
		},
		timer_paused: {
			type: 'boolean',
			name: 'Timer is Paused',
			description: 'Highlights button when the show timer is paused',
			defaultStyle: {
				bgcolor: combineRgb(217, 119, 6),
				color: combineRgb(0, 0, 0),
			},
			options: [],
			callback: () => getFlags().is_paused,
		},
		visual_state: {
			type: 'boolean',
			name: 'Timer Visual State Matches',
			description: 'Change button appearance for On-Track, Near-End, Wrap, or Overtime',
			defaultStyle: {
				bgcolor: combineRgb(220, 38, 38),
				color: combineRgb(255, 255, 255),
			},
			options: [
				{
					type: 'dropdown',
					id: 'state',
					label: 'Visual State',
					default: 'overtime',
					choices: [
						{ id: 'on_track', label: 'On Track' },
						{ id: 'near_end', label: 'Near End (Warning)' },
						{ id: 'wrap', label: 'Wrap' },
						{ id: 'overtime', label: 'Overtime' },
					],
				},
			],
			callback: (fb) => getFlags().visual_state === String(fb.options.state),
		},
		schedule_behind: {
			type: 'boolean',
			name: 'Show Behind Schedule',
			description: 'Highlights when overall show is running behind schedule',
			defaultStyle: {
				bgcolor: combineRgb(185, 28, 28),
				color: combineRgb(255, 255, 255),
			},
			options: [],
			callback: () => getFlags().is_behind_schedule,
		},
		outputs_armed: {
			type: 'boolean',
			name: 'External Cue Outputs Armed',
			description: 'Highlights brightly whenever Art-Net/sACN/OSC/MIDI outputs are ARMED',
			defaultStyle: {
				bgcolor: combineRgb(239, 68, 68),
				color: combineRgb(255, 255, 255),
			},
			options: [],
			callback: () => getFlags().outputs_armed,
		},
		rehearsal_mode: {
			type: 'boolean',
			name: 'Rehearsal Mode Active',
			description: 'Indicates the timer is in Rehearsal Mode',
			defaultStyle: {
				bgcolor: combineRgb(124, 58, 237),
				color: combineRgb(255, 255, 255),
			},
			options: [],
			callback: () => getFlags().rehearsal_mode,
		},
		active_cue_matches: {
			type: 'boolean',
			name: 'Active Segment Cue ID Matches',
			description: 'Highlights when the currently active segment matches a given Cue ID',
			defaultStyle: {
				bgcolor: combineRgb(37, 99, 235),
				color: combineRgb(255, 255, 255),
			},
			options: [
				{
					type: 'textinput',
					id: 'cue_id',
					label: 'Cue ID',
					default: '1',
				},
			],
			callback: (fb) =>
				getFlags().active_cue_id.toLowerCase() === String(fb.options.cue_id ?? '').trim().toLowerCase(),
		},
	}
}
