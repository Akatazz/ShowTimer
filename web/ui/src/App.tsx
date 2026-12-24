import React, { useEffect, useMemo, useState } from 'react'
import {
	bridge,
	formatCountdown,
	formatHMS,
	formatVariance,
	formatWallClock,
	visualStateMeta,
} from './bridge'
import { HoldButton } from './components/HoldButton'
import { RunOfShowPanel } from './components/RunOfShowPanel'
import { SettingsAndSyncPanel } from './components/SettingsAndSyncPanel'
import { ShowControlPanel } from './components/ShowControlPanel'
import { StageDisplay } from './components/StageDisplay'
import type {
	ActualsRunSummary,
	AppSettings,
	AuditEntry,
	ControlStatusSnapshot,
	HardwareInventory,
	MonitorInfo,
	NetworkDiagnosticReport,
	ShowControlConfig,
	ShowPlan,
	SyncConfig,
	SyncStatus,
	TimerSnapshot,
} from './types'

type ActiveTab = 'rundown' | 'inputs' | 'outputs' | 'diagnostics' | 'settings'

function downloadTextFile(filename: string, content: string, mime = 'text/plain;charset=utf-8') {
	const blob = new Blob([content], { type: mime })
	const url = URL.createObjectURL(blob)
	const a = document.createElement('a')
	a.href = url
	a.download = filename
	a.click()
	URL.revokeObjectURL(url)
}

export const App: React.FC = () => {
	const [isStageRoute, setIsStageRoute] = useState(
		() => window.location.hash.startsWith('#stage') || window.location.pathname.startsWith('/stage'),
	)
	const [tab, setTab] = useState<ActiveTab>('rundown')
	const [snapshot, setSnapshot] = useState<TimerSnapshot | null>(null)
	const [show, setShow] = useState<ShowPlan | null>(null)
	const [shows, setShows] = useState<ShowPlan[]>([])
	const [settings, setSettings] = useState<AppSettings | null>(null)
	const [controlConfig, setControlConfig] = useState<ShowControlConfig | null>(null)
	const [controlStatus, setControlStatus] = useState<ControlStatusSnapshot | null>(null)
	const [syncConfig, setSyncConfig] = useState<SyncConfig | null>(null)
	const [syncStatus, setSyncStatus] = useState<SyncStatus | null>(null)
	const [inventory, setInventory] = useState<HardwareInventory | null>(null)
	const [monitors, setMonitors] = useState<MonitorInfo[]>([])
	const [selectedMonitor, setSelectedMonitor] = useState<number | null>(null)
	const [diagnostics, setDiagnostics] = useState<NetworkDiagnosticReport | null>(null)
	const [auditEntries, setAuditEntries] = useState<AuditEntry[]>([])
	const [actualsRuns, setActualsRuns] = useState<ActualsRunSummary[]>([])
	const [manualEditLock, setManualEditLock] = useState(false)
	const [stageMsgDraft, setStageMsgDraft] = useState('')
	const [stageMsgUrgent, setStageMsgUrgent] = useState(false)
	const [bannerNotice, setBannerNotice] = useState<string | null>(null)
	const [nowMs, setNowMs] = useState(Date.now())

	useEffect(() => {
		const onHash = () =>
			setIsStageRoute(
				window.location.hash.startsWith('#stage') || window.location.pathname.startsWith('/stage'),
			)
		window.addEventListener('hashchange', onHash)
		return () => window.removeEventListener('hashchange', onHash)
	}, [])

	useEffect(() => {
		const id = window.setInterval(() => setNowMs(Date.now()), 500)
		return () => window.clearInterval(id)
	}, [])

	// Initial bootstrap
	useEffect(() => {
		let active = true
		void (async () => {
			try {
				const [snap, curShow, setts] = await Promise.all([
					bridge.getSnapshot(),
					bridge.getShow(),
					bridge.getSettings(),
				])
				if (!active) return
				setSnapshot(snap)
				setShow(curShow)
				setSettings(setts)

				// Desktop-only rich metadata (gracefully ignored in standalone browser Stage Display)
				const [allShows, ctrlCfg, ctrlSt, sCfg, sSt, hw, mons, audit, actuals] =
					await Promise.allSettled([
						bridge.listShows(),
						bridge.getControlConfig(),
						bridge.getControlStatus(),
						bridge.getSyncConfig(),
						bridge.getSyncStatus(),
						bridge.listHardwareInventory(),
						bridge.listMonitors(),
						bridge.getRecentAudit(120),
						bridge.getActualsRuns(true),
					])
				if (!active) return
				if (allShows.status === 'fulfilled') setShows(allShows.value)
				if (ctrlCfg.status === 'fulfilled') setControlConfig(ctrlCfg.value)
				if (ctrlSt.status === 'fulfilled') setControlStatus(ctrlSt.value)
				if (sCfg.status === 'fulfilled') setSyncConfig(sCfg.value)
				if (sSt.status === 'fulfilled') setSyncStatus(sSt.value)
				if (hw.status === 'fulfilled') setInventory(hw.value)
				if (mons.status === 'fulfilled') {
					setMonitors(mons.value)
					const secondary = mons.value.find((m) => !m.is_primary)
					if (secondary) setSelectedMonitor(secondary.index)
				}
				if (audit.status === 'fulfilled') setAuditEntries(audit.value)
				if (actuals.status === 'fulfilled') setActualsRuns(actuals.value)
			} catch (err) {
				setBannerNotice(`Connecting to ShowTimer core… (${String(err)})`)
			}
		})()

		const unsub = bridge.subscribeLive(
			(snap) => setSnapshot(snap),
			(alert) => setBannerNotice(`Cue Alert: ${alert.label}`),
			(st) => setControlStatus(st),
		)
		return () => {
			active = false
			unsub()
		}
	}, [])

	// Apply Accessibility CSS custom properties & color-safe mode
	useEffect(() => {
		if (!settings) return
		document.documentElement.style.setProperty('--ui-scale', String(settings.ui_text_scale))
		document.documentElement.style.setProperty('--stage-scale', String(settings.stage_text_scale))
		document.documentElement.dataset.colorMode = settings.color_safe_mode
	}, [settings])

	// Operator Keyboard Shortcuts (ignored while typing inside inputs)
	useEffect(() => {
		if (isStageRoute) return
		const onKey = (e: KeyboardEvent) => {
			const tag = (e.target as HTMLElement | null)?.tagName
			if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return
			if (e.code === 'Space' && !e.repeat) {
				e.preventDefault()
				void bridge.sendCommand({ command: 'toggle_start_pause' })
			} else if (e.key === 'n' || e.key === 'N') {
				void bridge.sendCommand({ command: 'next_segment' })
			} else if (e.key === 'p' || e.key === 'P') {
				void bridge.sendCommand({ command: 'previous_segment' })
			} else if (e.key === '=' || e.key === '+') {
				void bridge.sendCommand({ command: 'adjust_current_duration', delta_ms: 60_000 })
			} else if (e.key === '-') {
				void bridge.sendCommand({ command: 'adjust_current_duration', delta_ms: -60_000 })
			}
		}
		window.addEventListener('keydown', onKey)
		return () => window.removeEventListener('keydown', onKey)
	}, [isStageRoute])

	const projectionMap = useMemo(() => {
		const map = new Map<string, TimerSnapshot['projection']['entries'][number]>()
		for (const entry of snapshot?.projection.entries ?? []) {
			map.set(entry.segment_id, entry)
		}
		return map
	}, [snapshot])

	if (isStageRoute) {
		return (
			<StageDisplay
				snapshot={snapshot}
				settings={
					settings ?? {
						ui_text_scale: 1,
						stage_text_scale: 1,
						color_safe_mode: 'standard',
						clock_format: 'twenty_four_hour',
						sound_enabled: true,
						audio_device_name: null,
						master_volume: 0.75,
						vibration_enabled: true,
						notifications_enabled: true,
						edit_lock_when_live: true,
						hold_to_confirm_reset_ms: 600,
						hold_to_confirm_jump_ms: 0,
						start_outputs_disarmed: true,
						default_stage_layout: 'presenter',
						preferred_stage_monitor: null,
					}
				}
				onExitStage={() => {
					window.location.hash = ''
					setIsStageRoute(false)
				}}
			/>
		)
	}

	const isRunning = snapshot?.run_state === 'running'
	const isEditLocked = manualEditLock || (Boolean(settings?.edit_lock_when_live) && isRunning)
	const visual = snapshot?.visual_state ?? 'on_track'
	const visualMeta = visualStateMeta(visual)
	const variance = formatVariance(snapshot?.schedule_variance_ms ?? 0)
	const outputsArmed = controlStatus?.outputs_armed ?? false
	const clockFormat = settings?.clock_format ?? 'twenty_four_hour'

	return (
		<div className="app-shell">
			<a href="#main-operator" className="skip-link">
				Skip to Operator Console
			</a>

			{/* Top Live Status Strip */}
			<header className="top-bar">
				<div className="brand-group">
					<h1 className="brand-title">ShowTimer</h1>
					<span style={{ color: 'var(--fg-muted)' }}>{snapshot?.show_title ?? 'Loading…'}</span>
					{snapshot?.rehearsal_mode && (
						<span className="pill rehearsal">REHEARSAL {snapshot.rehearsal_speed}x</span>
					)}
					<span className={`pill ${variance.kind}`}>{variance.label}</span>
				</div>

				<div style={{ display: 'flex', flexWrap: 'wrap', alignItems: 'center', gap: '0.55rem' }}>
					<span className="tabular" style={{ fontWeight: 700 }}>
						{formatWallClock(nowMs, clockFormat)}
					</span>

					<button
						type="button"
						className={manualEditLock ? 'warn' : ''}
						aria-pressed={isEditLocked}
						onClick={() => setManualEditLock((v) => !v)}
					>
						{isEditLocked ? '🔒 Edits Locked' : '🔓 Edits Unlocked'}
					</button>

					<button
						type="button"
						className={snapshot?.rehearsal_mode ? 'warn' : ''}
						onClick={() =>
							bridge.sendCommand({
								command: 'set_rehearsal_mode',
								enabled: !snapshot?.rehearsal_mode,
								speed_multiplier: 1.0,
							})
						}
					>
						{snapshot?.rehearsal_mode ? 'Exit Rehearsal' : 'Rehearsal Mode'}
					</button>

					<button
						type="button"
						className={outputsArmed ? 'danger' : ''}
						aria-pressed={outputsArmed}
						onClick={async () => {
							const st = await bridge.setOutputsArmed(!outputsArmed)
							setControlStatus(st)
						}}
					>
						{outputsArmed ? '● OUTPUTS ARMED' : '○ Outputs Disarmed'}
					</button>

					{monitors.length > 0 && (
						<select
							aria-label="Target Stage Display Monitor"
							value={selectedMonitor ?? ''}
							onChange={(e) =>
								setSelectedMonitor(e.target.value === '' ? null : Number(e.target.value))
							}
						>
							<option value="">Windowed Stage Display</option>
							{monitors.map((m) => (
								<option key={m.index} value={m.index}>
									Monitor {m.index + 1}: {m.name} ({m.width}×{m.height})
								</option>
							))}
						</select>
					)}

					<button
						type="button"
						className="primary"
						onClick={() => bridge.openStageDisplay(selectedMonitor, selectedMonitor !== null)}
					>
						Launch Stage Display
					</button>
				</div>
			</header>

			{/* Primary Navigation Tabs — Remote Inputs and Cue Outputs cleanly separated */}
			<nav className="nav-tabs" aria-label="ShowTimer Views" role="tablist">
				{(
					[
						['rundown', 'Run of Show & Live'],
						['inputs', 'Remote Control Inputs'],
						['outputs', 'Cue & Data Outputs'],
						['diagnostics', 'Network & Diagnostics'],
						['settings', 'Sync, Library & Accessibility'],
					] as Array<[ActiveTab, string]>
				).map(([id, label]) => (
					<button
						key={id}
						type="button"
						role="tab"
						className="nav-tab"
						aria-selected={tab === id}
						onClick={() => {
							setTab(id)
							if (id === 'diagnostics') {
								void bridge.getRecentAudit(150).then(setAuditEntries)
								void bridge.runDiagnostics(false).then(setDiagnostics)
							}
							if (id === 'settings') {
								void bridge.getActualsRuns(true).then(setActualsRuns)
								void bridge.getSyncStatus().then(setSyncStatus)
							}
						}}
					>
						{label}
					</button>
				))}
			</nav>

			<main id="main-operator" tabIndex={-1} className="main-content">
				{bannerNotice && (
					<div role="status" aria-live="polite" className="diagnostic-box warning" style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
						<span>{bannerNotice}</span>
						<button type="button" onClick={() => setBannerNotice(null)}>
							Dismiss
						</button>
					</div>
				)}

				{/* Always-Visible Live Countdown Hero + Quick Controls */}
				<div className="hero-grid">
					<section className="card timer-hero" data-state={visual} aria-label="Live Countdown">
						<div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: '0.5rem' }}>
							<span className="pill">
								<span aria-hidden="true">{visualMeta.symbol}</span> {visualMeta.label}
							</span>
							<span className="tabular" style={{ color: 'var(--fg-muted)', fontSize: '0.9rem' }}>
								Cue {snapshot?.active_cue_id ?? '—'} · Planned {formatHMS(snapshot?.segment_planned_ms ?? 0)}
								{snapshot && snapshot.segment_adjustment_ms !== 0 && (
									<>
										{' '}
										(Adj {snapshot.segment_adjustment_ms > 0 ? '+' : '-'}
										{formatHMS(Math.abs(snapshot.segment_adjustment_ms))})
									</>
								)}
							</span>
						</div>

						<div className="countdown-readout tabular">
							{snapshot
								? formatCountdown(snapshot.segment_remaining_ms, snapshot.segment_overtime_ms)
								: '00:00'}
						</div>

						<div style={{ fontSize: '1.25rem', fontWeight: 700 }}>
							{snapshot?.active_segment_title ?? 'No Segment Selected'}
						</div>
						{snapshot?.active_segment_speaker && (
							<div style={{ color: 'var(--fg-muted)' }}>{snapshot.active_segment_speaker}</div>
						)}

						<div style={{ color: 'var(--fg-muted)', fontSize: '0.92rem' }}>
							Show remaining {formatHMS(snapshot?.show_remaining_ms ?? 0)}
							{' · '}
							Next:{' '}
							{snapshot?.next_segment_title
								? `[${snapshot.next_cue_id ?? ''}] ${snapshot.next_segment_title}`
								: 'End of Show'}
						</div>

						<div
							className="progress-track"
							role="progressbar"
							aria-label="Segment progress"
							aria-valuenow={Math.round((snapshot?.progress_ratio ?? 0) * 100)}
							aria-valuemin={0}
							aria-valuemax={100}
						>
							<div
								className="progress-fill"
								style={{ width: `${Math.round((snapshot?.progress_ratio ?? 0) * 100)}%` }}
							/>
						</div>

						<div className="controls-row">
							<button
								type="button"
								className={isRunning ? 'warn' : 'success'}
								onClick={() => bridge.sendCommand({ command: 'toggle_start_pause' })}
							>
								{isRunning ? '⏸ Pause (Space)' : snapshot?.run_state === 'paused' ? '▶ Resume (Space)' : '▶ Start Show (Space)'}
							</button>
							<button
								type="button"
								onClick={() => bridge.sendCommand({ command: 'previous_segment' })}
							>
								⏮ Prev (P)
							</button>
							<button
								type="button"
								className="primary"
								onClick={() => bridge.sendCommand({ command: 'next_segment' })}
							>
								⏭ Next (N)
							</button>
							<button
								type="button"
								onClick={() =>
									bridge.sendCommand({ command: 'adjust_current_duration', delta_ms: -60_000 })
								}
							>
								-1m
							</button>
							<button
								type="button"
								onClick={() =>
									bridge.sendCommand({ command: 'adjust_current_duration', delta_ms: -30_000 })
								}
							>
								-30s
							</button>
							<button
								type="button"
								onClick={() =>
									bridge.sendCommand({ command: 'adjust_current_duration', delta_ms: 30_000 })
								}
							>
								+30s
							</button>
							<button
								type="button"
								onClick={() =>
									bridge.sendCommand({ command: 'adjust_current_duration', delta_ms: 60_000 })
								}
							>
								+1m
							</button>
							<HoldButton
								label="Reset Seg"
								holdMs={settings?.hold_to_confirm_reset_ms ?? 600}
								onConfirm={() => void bridge.sendCommand({ command: 'reset_segment' })}
							/>
							<HoldButton
								label="Reset Show"
								holdMs={settings?.hold_to_confirm_reset_ms ?? 600}
								className="danger"
								onConfirm={() => void bridge.sendCommand({ command: 'reset_show' })}
							/>
						</div>
					</section>

					{/* Schedule Summary + Stage Flash Message Card */}
					<aside className="card" aria-label="Schedule Tracking and Stage Messenger">
						<div className="grid-2" style={{ gap: '0.6rem', marginBottom: '0.8rem' }}>
							<div>
								<div style={{ fontSize: '0.82rem', color: 'var(--fg-muted)' }}>SHOW ELAPSED</div>
								<div className="tabular" style={{ fontSize: '1.45rem', fontWeight: 800 }}>
									{formatHMS(snapshot?.show_elapsed_ms ?? 0)}
								</div>
							</div>
							<div>
								<div style={{ fontSize: '0.82rem', color: 'var(--fg-muted)' }}>EVENT REMAINING</div>
								<div className="tabular" style={{ fontSize: '1.45rem', fontWeight: 800 }}>
									{formatHMS(snapshot?.show_remaining_ms ?? 0)}
								</div>
							</div>
							<div>
								<div style={{ fontSize: '0.82rem', color: 'var(--fg-muted)' }}>PROJECTED FINISH</div>
								<div className="tabular" style={{ fontSize: '1.25rem', fontWeight: 700 }}>
									{snapshot?.projected_end_utc_ms
										? formatWallClock(snapshot.projected_end_utc_ms, clockFormat)
										: '—'}
								</div>
							</div>
							<div>
								<div style={{ fontSize: '0.82rem', color: 'var(--fg-muted)' }}>UP NEXT</div>
								<div style={{ fontWeight: 700 }}>
									{snapshot?.next_segment_title
										? `[${snapshot.next_cue_id}] ${snapshot.next_segment_title}`
										: 'End of Show'}
								</div>
							</div>
						</div>

						{snapshot?.active_segment_notes && (
							<div style={{ padding: '0.55rem 0.7rem', borderRadius: '0.5rem', background: 'var(--surface-2)', fontSize: '0.88rem', marginBottom: '0.8rem' }}>
								<strong>Active Notes:</strong> {snapshot.active_segment_notes}
							</div>
						)}

						<form
							onSubmit={(e) => {
								e.preventDefault()
								if (!stageMsgDraft.trim()) return
								void bridge.setStageMessage(stageMsgDraft.trim(), stageMsgUrgent, true)
							}}
						>
							<div className="field" style={{ marginBottom: '0.45rem' }}>
								<label htmlFor="stage-msg-input">Stage Display Flash Message</label>
								<input
									id="stage-msg-input"
									value={stageMsgDraft}
									onChange={(e) => setStageMsgDraft(e.target.value)}
									placeholder="e.g. PLEASE WRAP UP — Q&A NEXT"
								/>
							</div>
							<div style={{ display: 'flex', flexWrap: 'wrap', gap: '0.5rem', alignItems: 'center' }}>
								<label className="checkbox-row" style={{ margin: 0 }}>
									<input
										type="checkbox"
										checked={stageMsgUrgent}
										onChange={(e) => setStageMsgUrgent(e.target.checked)}
									/>
									Urgent Red
								</label>
								<button type="submit" className="primary">
									Send to Stage
								</button>
								<button
									type="button"
									onClick={() => {
										setStageMsgDraft('')
										void bridge.clearStageMessage()
									}}
								>
									Clear
								</button>
							</div>
						</form>
					</aside>
				</div>

				{/* Active Tab Panel */}
				{tab === 'rundown' && show && (
					<RunOfShowPanel
						show={show}
						activeSegmentId={snapshot?.active_segment_id ?? null}
						skippedIds={new Set(snapshot?.skipped_segment_ids ?? [])}
						completedIds={new Set(snapshot?.completed_segment_ids ?? [])}
						projectionMap={projectionMap}
						clockFormat={clockFormat}
						editLocked={isEditLocked}
						onJumpToSegment={(segment_id) =>
							void bridge.sendCommand({ command: 'jump_to_segment', segment_id })
						}
						onSkipToggle={(segment_id, skipped) =>
							void bridge.sendCommand({
								command: skipped ? 'unskip_segment' : 'skip_segment',
								segment_id,
							})
						}
						onSaveShow={async (updated) => {
							setShow(updated)
							const snap = await bridge.saveShowLive(updated)
							setSnapshot(snap)
						}}
					/>
				)}

				{(tab === 'inputs' || tab === 'outputs' || tab === 'diagnostics') && controlConfig && (
					<ShowControlPanel
						mode={tab}
						config={controlConfig}
						status={controlStatus}
						inventory={inventory}
						diagnostics={diagnostics}
						auditEntries={auditEntries}
						onApplyConfig={async (cfg) => {
							setControlConfig(cfg)
							const st = await bridge.applyControlConfig(cfg)
							setControlStatus(st)
							setBannerNotice('Show control settings applied.')
						}}
						onSetArmed={async (armed) => {
							const st = await bridge.setOutputsArmed(armed)
							setControlStatus(st)
						}}
						onSetTestMode={async (enabled) => {
							const st = await bridge.setTestMode(enabled)
							setControlStatus(st)
						}}
						onEmergencyRelease={async () => {
							const st = await bridge.emergencyReleaseAll()
							setControlStatus(st)
							setBannerNotice('EMERGENCY RELEASE executed: Outputs Disarmed & DMX Released.')
						}}
						onTestFireMapping={async (id) => {
							try {
								const msg = await bridge.testFireMapping(id)
								setBannerNotice(`Test fired: ${msg}`)
							} catch (err) {
								setBannerNotice(`Test fire error: ${String(err)}`)
							}
						}}
						onRunDiagnostics={async (scanDmx) => {
							const rep = await bridge.runDiagnostics(scanDmx)
							setDiagnostics(rep)
						}}
						onRefreshAudit={async () => {
							setAuditEntries(await bridge.getRecentAudit(150))
						}}
					/>
				)}

				{tab === 'settings' && settings && syncConfig && (
					<SettingsAndSyncPanel
						settings={settings}
						shows={shows}
						activeShowId={show?.id ?? ''}
						actualsRuns={actualsRuns}
						syncConfig={syncConfig}
						syncStatus={syncStatus}
						inventory={inventory}
						onSaveSettings={async (next) => {
							setSettings(next)
							await bridge.saveSettings(next)
						}}
						onLoadShow={async (id) => {
							const snap = await bridge.loadShow(id)
							setSnapshot(snap)
							setShow(await bridge.getShow())
						}}
						onDuplicateShow={async (id) => {
							const copy = await bridge.duplicateShow(id)
							setShows(await bridge.listShows())
							setBannerNotice(`Duplicated show as "${copy.title}"`)
						}}
						onExportBundle={async () => {
							const raw = await bridge.exportBundleJson()
							downloadTextFile(`${show?.title ?? 'show'}.showtimer`, raw, 'application/json')
						}}
						onImportBundle={async (raw) => {
							const imported = await bridge.importBundleJson(raw)
							setShow(imported)
							setShows(await bridge.listShows())
							setBannerNotice(`Imported show "${imported.title}"`)
						}}
						onExportRundownCsv={async () => {
							downloadTextFile('rundown.csv', await bridge.exportRundownCsv(), 'text/csv')
						}}
						onExportRundownMd={async () => {
							downloadTextFile('rundown.md', await bridge.exportRundownMarkdown(), 'text/markdown')
						}}
						onExportActualsCsv={async () => {
							try {
								downloadTextFile('actuals.csv', await bridge.exportActualsCsv(), 'text/csv')
							} catch (err) {
								setBannerNotice(String(err))
							}
						}}
						onConfigureSync={async (cfg) => {
							setSyncConfig(cfg)
							const st = await bridge.configureSync(cfg)
							setSyncStatus(st)
							setBannerNotice(`Sync configured (${cfg.role})`)
						}}
					/>
				)}
			</main>
		</div>
	)
}
