import React, { useEffect, useState } from 'react'
import { formatCountdown, formatHMS, formatVariance, formatWallClock, visualStateMeta } from '../bridge'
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

	// Discreet vibration feedback on mobile/tablet Stage Displays when crossing warning/overtime
	useEffect(() => {
		if (!snapshot || !settings.vibration_enabled || !('vibrate' in navigator)) return
		if (snapshot.visual_state === 'near_end') navigator.vibrate(120)
		if (snapshot.visual_state === 'wrap') navigator.vibrate([150, 80, 150])
		if (snapshot.visual_state === 'overtime') navigator.vibrate([250, 100, 250, 100, 250])
	}, [snapshot?.visual_state, settings.vibration_enabled])

	const state = snapshot?.visual_state ?? 'on_track'
	const meta = visualStateMeta(state)
	const variance = formatVariance(snapshot?.schedule_variance_ms ?? 0)
	const upcoming = snapshot?.projection.entries.filter((e) => e.status === 'pending').slice(0, 3) ?? []

	return (
		<main
			className="stage-screen"
			data-state={state}
			onMouseMove={() => setShowBar(true)}
			onClick={() => setShowBar((v) => !v)}
			aria-label="Stage Display"
		>
			<header style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: '1rem', flexWrap: 'wrap' }}>
				<div style={{ fontSize: 'clamp(1rem, 0.8rem + 1.4vmin, 2rem)', fontWeight: 700 }}>
					{snapshot?.show_title ?? 'ShowTimer Stage Display'}
					{snapshot?.rehearsal_mode && (
						<span className="pill rehearsal" style={{ marginLeft: '0.75rem' }}>
							REHEARSAL {snapshot.rehearsal_speed}x
						</span>
					)}
				</div>

				<div style={{ display: 'flex', alignItems: 'center', gap: '1rem' }}>
					<span className="pill" style={{ fontSize: 'clamp(0.9rem, 0.7rem + 1.2vmin, 1.5rem)' }}>
						<span aria-hidden="true">{meta.symbol}</span> {meta.label}
					</span>
					<span className="tabular" style={{ fontSize: 'clamp(1.1rem, 0.8rem + 1.6vmin, 2.2rem)', fontWeight: 700 }}>
						{formatWallClock(nowMs, settings.clock_format)}
					</span>
				</div>
			</header>

			<section style={{ my: 'auto' } as React.CSSProperties}>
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
					<div style={{ textAlign: 'center', marginTop: '0.75rem' }}>
						<h1 style={{ margin: 0, fontSize: 'calc(clamp(1.5rem, 1rem + 3vmin, 3.6rem) * var(--stage-scale))' }}>
							{snapshot?.active_cue_id ? `[${snapshot.active_cue_id}] ` : ''}
							{snapshot?.active_segment_title ?? 'Ready'}
						</h1>
						{snapshot?.active_segment_speaker && (
							<p style={{ margin: '0.35rem 0 0', fontSize: 'clamp(1.1rem, 0.8rem + 1.5vmin, 2rem)', color: 'var(--fg-muted)' }}>
								{snapshot.active_segment_speaker}
							</p>
						)}
					</div>
				)}

				{layout === 'backstage' && upcoming.length > 0 && (
					<div style={{ marginTop: '1.5rem', display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(14rem, 1fr))', gap: '0.75rem' }}>
						{upcoming.map((entry) => (
							<div key={entry.segment_id} className="card">
								<div style={{ fontSize: '0.85rem', color: 'var(--fg-muted)' }}>
									UP NEXT · Cue {entry.cue_id} · {formatHMS(entry.effective_duration_ms)}
								</div>
								<div style={{ fontWeight: 700, fontSize: '1.15rem' }}>{entry.title}</div>
							</div>
						))}
					</div>
				)}
			</section>

			<footer>
				<div className="progress-track" role="progressbar" aria-valuenow={Math.round((snapshot?.progress_ratio ?? 0) * 100)} aria-valuemin={0} aria-valuemax={100}>
					<div className="progress-fill" style={{ width: `${Math.round((snapshot?.progress_ratio ?? 0) * 100)}%` }} />
				</div>

				<div style={{ display: 'flex', justifyContent: 'space-between', flexWrap: 'wrap', gap: '1rem', fontSize: 'clamp(1rem, 0.75rem + 1.4vmin, 1.9rem)', fontWeight: 600 }} className="tabular">
					<div>
						{snapshot?.next_segment_title
							? `Next: [${snapshot.next_cue_id ?? ''}] ${snapshot.next_segment_title}`
							: 'End of Run of Show'}
					</div>
					<div>Event Left: {formatHMS(snapshot?.show_remaining_ms ?? 0)}</div>
					<div className={`pill ${variance.kind}`}>{variance.label}</div>
				</div>

				{showBar && (
					<div style={{ display: 'flex', gap: '0.5rem', marginTop: '0.85rem', justifyContent: 'flex-end' }} onClick={(e) => e.stopPropagation()}>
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
								Return to Operator
							</button>
						)}
					</div>
				)}
			</footer>
		</main>
	)
}
