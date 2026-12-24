import { combineRgb, type CompanionPresetDefinitions } from '@companion-module/base'

export function buildPresets(): CompanionPresetDefinitions {
	return {
		toggle_play: {
			type: 'button',
			category: 'Transport',
			name: 'Start / Pause',
			style: {
				text: 'PLAY / PAUSE\n$(showtimer:remaining_hms)',
				size: '14',
				color: combineRgb(255, 255, 255),
				bgcolor: combineRgb(30, 41, 59),
			},
			steps: [{ down: [{ actionId: 'toggle', options: {} }], up: [] }],
			feedbacks: [
				{
					feedbackId: 'timer_running',
					options: {},
					style: { bgcolor: combineRgb(22, 163, 74), color: combineRgb(255, 255, 255) },
				},
				{
					feedbackId: 'visual_state',
					options: { state: 'overtime' },
					style: { bgcolor: combineRgb(220, 38, 38), color: combineRgb(255, 255, 255) },
				},
			],
		},
		next_cue: {
			type: 'button',
			category: 'Transport',
			name: 'Next Segment',
			style: {
				text: 'NEXT\n$(showtimer:next_title)',
				size: '14',
				color: combineRgb(255, 255, 255),
				bgcolor: combineRgb(37, 99, 235),
			},
			steps: [{ down: [{ actionId: 'next', options: {} }], up: [] }],
			feedbacks: [],
		},
		add_one_min: {
			type: 'button',
			category: 'Adjustments',
			name: '+1 Min',
			style: {
				text: '+1 MIN',
				size: '18',
				color: combineRgb(255, 255, 255),
				bgcolor: combineRgb(15, 118, 110),
			},
			steps: [{ down: [{ actionId: 'adjust_time', options: { seconds: 60 } }], up: [] }],
			feedbacks: [],
		},
		sub_thirty_sec: {
			type: 'button',
			category: 'Adjustments',
			name: '-30 Sec',
			style: {
				text: '-30 SEC',
				size: '18',
				color: combineRgb(255, 255, 255),
				bgcolor: combineRgb(180, 83, 9),
			},
			steps: [{ down: [{ actionId: 'adjust_time', options: { seconds: -30 } }], up: [] }],
			feedbacks: [],
		},
		outputs_safety: {
			type: 'button',
			category: 'Show Control Safety',
			name: 'Outputs Armed Status',
			style: {
				text: 'OUTPUTS\n$(showtimer:outputs_armed)',
				size: '14',
				color: combineRgb(255, 255, 255),
				bgcolor: combineRgb(51, 65, 85),
			},
			steps: [{ down: [{ actionId: 'outputs_arm', options: { state: 'outputs_disarm' } }], up: [] }],
			feedbacks: [
				{
					feedbackId: 'outputs_armed',
					options: {},
					style: { bgcolor: combineRgb(220, 38, 38), color: combineRgb(255, 255, 255) },
				},
			],
		},
	}
}
