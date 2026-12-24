import React, { useEffect, useState } from 'react'
import { formatCountdown, formatHMS, formatVariance, formatWallClock, raceFlagMeta } from '../bridge'
import { LumosMark } from './LumosMark'
import { RaceFlagGlyph } from './ShowTimerSymbols'
import type { AppSettings, StageLayout, TimerSnapshot } from '../types'

interface StageDisplayProps {
	snapshot: TimerSnapshot | null
	settings: AppSettings
	onExitStage?: () => void
}

export const StageDisplay: React.FC<StageDisplayProps> = ({ snapshot, settings, onExitStage }) => {
	const [layout, setLayout] = useState<StageLayout>(settings.default_stage_layout || 'presenter')
	const [nowMs, setNowMs] = useState(Date.now())
	const [showBar, setShowBar] = useState(false)

	useEffect(() => {
		const id = window.setInterval(() => setNowMs(Date.now()), 250)
		return () => window.clearInterval(id)
	}, [])

	useEffect(() => {
		if (!snapshot || !settings.vibration_enabled || !('vibrate' in navigator)) return
		if (snapshot.visual_state === 'near_end') navigator.vibrate(120)
		if (snapshot.visual_state === 'wrap') navigator.vibrate([150, 80, 150])
		if (snapshot.visual_state === 'overtime') navigator.vibrate([250, 100, 250, 100, 250])
	}, [snapshot?.visual_state, settings.vibration_enabled])

	const state = snapshot?.visual_state ?? 'on_track'
	const isRehearsal = Boolean(snapshot?.rehearsal_mode)
	const isPaused = snapshot?.run_state === 'paused'
	const flagMeta = raceFlagMeta(state, isRehearsal, isPaused)
	const variance = formatVariance(snapshot?.schedule_variance_ms ?? 0)
	const upcoming = snapshot?.projection.entries.filter((e) => e.status === 'pending').slice(0, 3) ?? []
	const pct = Math.min(100, Math.max(0, Math.round((snapshot?.progress_ratio ?? 0) * 100)))

	return (
		<main
			className="stage-screen"
			data-state={state}
			onMouseMove={() => setShowBar(true)}
			onClick={() => setShowBar((v) => !v)}
			aria-label="Lumos ShowTimer Stage Display"
		>
			<header className="stage-top-strip">
				<div style={{ display: 'flex', alignItems: 'center', gap: '0.9rem', flexWrap: 'wrap' }}>
					<LumosMark size={24} />
					<span style={{ fontSize: 'clamp(1rem, 0.8rem + 1.2vmin, 1.8rem)', fontWeight: 800 }}>
						{snapshot?.show_title ?? 'Stage Confidence Monitor'}
					</span>
					{isRehearsal && (
						<span className="pill rehearsal mono">REHEARSAL {snapshot?.rehearsal_speed}x</span>
					)}
				</div>

				<div style={{ display: 'flex', alignItems: 'center', gap: '0.75rem', flexWrap: 'wrap' }}>
					<span
						className="flag-solid mono"
						data-tone={flagMeta.tone}
						style={{ fontSize: 'clamp(0.85rem, 0.65rem + 1.1vmin, 1.35rem)', padding: '0.3rem 0.75rem' }}
					>
						<RaceFlagGlyph tone={flagMeta.tone} size={18} /> {flagMeta.flagLabel}
					</span>
					<span
						className="master-clock tabular mono"
						style={{ fontSize: 'clamp(1.1rem, 0.8rem + 1.5vmin, 2rem)' }}
					>
						{formatWallClock(nowMs, settings.clock_format)}
					</span>
				</div>
			</header>

			<section className="stage-center">
				{snapshot?.active_stage_message && (
					<div
						role="alert"
						className={`stage-message-banner ${snapshot.active_stage_message.urgent ? 'urgent' : ''}`}
					>
						{snapshot.active_stage_message.text}
					</div>
				)}

				<div className="stage-clock tabular" aria-live="off">
					{snapshot
						? formatCountdown(snapshot.segment_remaining_ms, snapshot.segment_overtime_ms)
						: '00:00'}
				</div>

				{layout !== 'minimal' && (
					<div style={{ textAlign: 'center', marginBlockStart: '0.65rem' }}>
						<h1 style={{ margin: 0, fontSize: 'calc(clamp(1.5rem, 1rem + 3vmin, 3.5rem) * var(--stage-scale))' }}>
							{snapshot?.active_cue_id ? `[${snapshot.active_cue_id}] ` : ''}
							{snapshot?.active_segment_title ?? 'Ready on Grid'}
						</h1>
						{snapshot?.active_segment_speaker && (
							<p
								style={{
									margin: '0.35rem 0 0',
									fontSize: 'clamp(1.1rem, 0.8rem + 1.5vmin, 2rem)',
									color: 'var(--fg-muted)',
								}}
							>
								{snapshot.active_segment_speaker}
							</p>
						)}
					</div>
				)}

				{layout === 'backstage' && upcoming.length > 0 && (
					<div
						style={{
							marginBlockStart: '1.5rem',
							inlineSize: '100%',
							display: 'grid',
							gridTemplateColumns: 'repeat(auto-fit, minmax(14rem, 1fr))',
							gap: '0.75rem',
						}}
					>
						{upcoming.map((entry) => (
							<div key={entry.segment_id} className="card">
								<div className="mono" style={{ fontSize: '0.8rem', color: 'var(--fg-muted)' }}>
									NEXT SECTOR · {entry.cue_id} · {formatHMS(entry.effective_duration_ms)}
								</div>
								<div style={{ fontWeight: 800, fontSize: '1.15rem', marginBlockStart: '0.2rem' }}>
									{entry.title}
								</div>
							</div>
						))}
					</div>
				)}
			</section>

			<footer className="stage-footer-bar">
				<div
					className="progress-strip"
					data-state={state}
					style={{ blockSize: '0.9rem' }}
					role="progressbar"
					aria-valuenow={pct}
					aria-valuemin={0}
					aria-valuemax={100}
				>
					<div className="progress-fill" style={{ width: `${pct}%` }} />
					<div className="progress-checker-end checker-band" style={{ inlineSize: '2.4rem' }} aria-hidden="true" />
				</div>

				<div
					style={{
						display: 'flex',
						justifyContent: 'space-between',
						alignItems: 'center',
						flexWrap: 'wrap',
						gap: '1rem',
						fontSize: 'clamp(1rem, 0.75rem + 1.3vmin, 1.75rem)',
						fontWeight: 700,
					}}
					className="tabular"
				>
					<div>
						{snapshot?.next_segment_title
							? `UP NEXT: [${snapshot.next_cue_id ?? ''}] ${snapshot.next_segment_title}`
							: 'CHECKERED FLAG — END OF SHOW'}
					</div>
					<div className="mono">EVENT LEFT: {formatHMS(snapshot?.show_remaining_ms ?? 0)}</div>
					<div className={`delta-block mono ${variance.kind}`}>SHOW {variance.label}</div>
				</div>

				{showBar && (
					<div
						style={{ display: 'flex', gap: '0.45rem', justifyContent: 'flex-end', flexWrap: 'wrap' }}
						onClick={(e) => e.stopPropagation()}
					>
						{(['presenter', 'minimal', 'backstage'] as StageLayout[]).map((mode) => (
							<button
								key={mode}
								type="button"
								className={layout === mode ? 'primary' : ''}
								onClick={() => setLayout(mode)}
							>
								Layout: {mode}
							</button>
						))}
						{document.fullscreenElement ? (
							<button type="button" onClick={() => document.exitFullscreen()}>
								Exit Fullscreen
							</button>
						) : (
							<button type="button" onClick={() => document.documentElement.requestFullscreen?.()}>
								Fullscreen
							</button>
						)}
						{onExitStage && (
							<button type="button" onClick={onExitStage}>
								Return to Pit Wall
							</button>
						)}
					</div>
				)}
			</footer>
		</main>
	)
}
