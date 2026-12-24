import { describe, expect, it } from 'vitest'
import { formatCountdown, formatHMS, formatVariance, raceFlagMeta, visualStateMeta } from './bridge'

describe('ShowTimer UI formatting & accessibility helpers', () => {
	it('formats countdown and positive overtime unambiguously', () => {
		expect(formatCountdown(125_000, 0)).toBe('02:05')
		expect(formatCountdown(3_661_000, 0)).toBe('01:01:01')
		expect(formatCountdown(-42_000, 42_000)).toBe('+00:42')
	})

	it('formats schedule ahead/behind variance accurately', () => {
		expect(formatVariance(400)).toEqual({ label: 'On Schedule', kind: 'on' })
		expect(formatVariance(95_000)).toEqual({ label: 'Behind +01:35', kind: 'behind' })
		expect(formatVariance(-120_000)).toEqual({ label: 'Ahead -02:00', kind: 'ahead' })
	})

	it('provides distinct non-color symbols for every visual state', () => {
		const symbols = new Set([
			visualStateMeta('on_track').symbol,
			visualStateMeta('near_end').symbol,
			visualStateMeta('wrap').symbol,
			visualStateMeta('overtime').symbol,
		])
		expect(symbols.size).toBe(4)
		expect(formatHMS(0)).toBe('00:00')
	})

	it('maps visual, rehearsal, and paused states to distinct race flags', () => {
		expect(raceFlagMeta('on_track').tone).toBe('on_track')
		expect(raceFlagMeta('overtime').flagLabel).toContain('RED FLAG')
		expect(raceFlagMeta('on_track', true).tone).toBe('rehearsal')
		expect(raceFlagMeta('on_track', false, true).tone).toBe('paused')
	})
})
