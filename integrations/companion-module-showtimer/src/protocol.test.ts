import assert from 'node:assert/strict'
import test from 'node:test'
import { buildFeedbackDefinitions } from './feedbacks.js'
import { DEFAULT_FEEDBACK_FLAGS, formatActionMessage, type CompanionFeedbackFlags } from './types.js'
import { VARIABLE_DEFINITIONS } from './variables.js'

test('formats action messages with and without argument', () => {
	assert.equal(formatActionMessage('start'), '{"action":"start"}')
	assert.equal(formatActionMessage('jump_cue', '3'), '{"action":"jump_cue","argument":"3"}')
})

test('evaluates Companion feedbacks against live ShowTimer flags', () => {
	let current: CompanionFeedbackFlags = {
		...DEFAULT_FEEDBACK_FLAGS,
		is_running: true,
		is_idle: false,
		visual_state: 'overtime',
		is_overtime: true,
		outputs_armed: true,
		active_cue_id: 'A2',
	}
	const fbs = buildFeedbackDefinitions(() => current)
	const runBool = (id: string, options: Record<string, unknown> = {}) => {
		const def = fbs[id]
		assert.ok(def && def.type === 'boolean')
		return def.callback(
			{
				id: 'test',
				feedbackId: id,
				controlId: '0/0/0',
				options,
				type: 'boolean',
			} as never,
			{} as never,
		)
	}
	assert.equal(runBool('timer_running'), true)
	assert.equal(runBool('outputs_armed'), true)
	assert.equal(runBool('visual_state', { state: 'overtime' }), true)
	assert.equal(runBool('active_cue_matches', { cue_id: 'a2' }), true)
	assert.ok(VARIABLE_DEFINITIONS.some((v) => v.variableId === 'remaining_hms'))
	assert.ok(VARIABLE_DEFINITIONS.some((v) => v.variableId === 'outputs_armed'))
})
