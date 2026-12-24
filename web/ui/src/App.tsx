import React, { useEffect, useMemo, useState } from 'react'
import {
	bridge,
	formatCountdown,
	formatHMS,
	formatVariance,
	formatWallClock,
	raceFlagMeta,
} from './bridge'
import { HoldButton } from './components/HoldButton'
import { LumosMark } from './components/LumosMark'
import { RunOfShowPanel } from './components/RunOfShowPanel'
import { SettingsAndSyncPanel } from './components/SettingsAndSyncPanel'
import { ShowControlPanel } from './components/ShowControlPanel'
import {
	ArtNetLogo,
	CompanionLogo,
	NavGlyph,
	OscLogo,
	RaceFlagGlyph,
	SacnLogo,
} from './components/ShowTimerSymbols'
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
				setBannerNotice(`Connecting to Lumos ShowTimer core… (${String(err)})`)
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

	useEffect(() => {
		if (!settings) return
		document.documentElement.style.setProperty('--ui-scale', String(settings.ui_text_scale))
		document.documentElement.style.setProperty('--stage-scale', String(settings.stage_text_scale))
		document.documentElement.dataset.colorMode = settings.color_safe_mode
	}, [settings])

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
	const isPaused = snapshot?.run_state === 'paused'
	const isRehearsal = Boolean(snapshot?.rehearsal_mode)
	const isEditLocked = manualEditLock || (Boolean(settings?.edit_lock_when_live) && isRunning)
	const visual = snapshot?.visual_state ?? 'on_track'
	const flagMeta = raceFlagMeta(visual, isRehearsal, isPaused)
	const variance = formatVariance(snapshot?.schedule_variance_ms ?? 0)
	const outputsArmed = controlStatus?.outputs_armed ?? false
	const clockFormat = settings?.clock_format ?? 'twenty_four_hour'
	const progressPct = Math.min(100, Math.max(0, Math.round((snapshot?.progress_ratio ?? 0) * 100)))
	const countdownText = snapshot
		? formatCountdown(snapshot.segment_remaining_ms, snapshot.segment_overtime_ms)
		: '00:00'

	const skippedSet = new Set(snapshot?.skipped_segment_ids ?? [])
	const completedSet = new Set(snapshot?.completed_segment_ids ?? [])

	return (
		<div className="workstation-shell">
			<a href="#main-operator" className="skip-link">
				Skip to Operator Console
			</a>

			{/* TOP 44px BROADCAST MASTER BAR */}
			<header className="master-bar">
				<div className="master-left">
					<LumosMark size={20} />
					<span className="master-divider" aria-hidden="true" />
					<h1 className="show-name-label">{snapshot?.show_title ?? 'Loading Show…'}</h1>
					<span className={`delta-block mono ${variance.kind}`}>SHOW {variance.label}</span>
				</div>

				<div className="master-right">
					<span className="master-clock tabular mono" aria-label="Master Wall Clock">
						{formatWallClock(nowMs, clockFormat)}
					</span>

					<button
						type="button"
						className={isEditLocked ? 'warn' : ''}
						aria-pressed={isEditLocked}
						onClick={() => setManualEditLock((v) => !v)}
					>
						{isEditLocked ? 'LOCKED' : 'UNLOCKED'}
					</button>

					<button
						type="button"
						className={isRehearsal ? 'rehearsal-btn' : ''}
						aria-pressed={isRehearsal}
						onClick={() =>
							bridge.sendCommand({
								command: 'set_rehearsal_mode',
								enabled: !isRehearsal,
								speed_multiplier: 1.0,
							})
						}
					>
						{isRehearsal ? 'REH ON' : 'REH'}
					</button>

					<button
						type="button"
						className={outputsArmed ? 'armed-btn' : ''}
						aria-pressed={outputsArmed}
						onClick={async () => {
							const st = await bridge.setOutputsArmed(!outputsArmed)
							setControlStatus(st)
						}}
					>
						{outputsArmed ? 'BUS ARMED' : 'BUS SAFE'}
					</button>

					{monitors.length > 0 && (
						<select
							aria-label="Target Stage Display Monitor"
							value={selectedMonitor ?? ''}
							onChange={(e) =>
								setSelectedMonitor(e.target.value === '' ? null : Number(e.target.value))
							}
						>
							<option value="">Windowed</option>
							{monitors.map((m) => (
								<option key={m.index} value={m.index}>
									M{m.index + 1}: {m.name}
								</option>
							))}
						</select>
					)}

					<button
						type="button"
						className="primary"
						onClick={() => bridge.openStageDisplay(selectedMonitor, selectedMonitor !== null)}
					>
						STAGE OUT
					</button>
				</div>
			</header>

			{/* SLIM 52px LEFT HARDWARE MODE RAIL */}
			<nav className="mode-rail" aria-label="ShowTimer Views" role="tablist">
				{(
					[
						['rundown', 'PIT'],
						['inputs', 'IN'],
						['outputs', 'OUT'],
						['diagnostics', 'NET'],
						['settings', 'SYS'],
					] as Array<[ActiveTab, string]>
				).map(([id, shortLabel]) => (
					<button
						key={id}
						type="button"
						role="tab"
						title={shortLabel}
						className="mode-rail-btn mono"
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
						<NavGlyph kind={id} size={15} />
						<span>{shortLabel}</span>
					</button>
				))}
			</nav>

			{/* EDGE-TO-EDGE RACE SECTOR SPLIT BAR */}
			<section className="sector-bar" aria-label="Show Sector Timeline">
				<span className="sector-bar-tag mono">SECTORS</span>
				<div className="sector-segments">
					{(show?.segments ?? []).map((seg) => {
						const isActive = seg.id === snapshot?.active_segment_id
						const isDone = completedSet.has(seg.id)
						const isSkipped = skippedSet.has(seg.id)
						const weight = Math.max(1, Math.round(seg.planned_duration_ms / 60_000))
						return (
							<button
								key={seg.id}
								type="button"
								style={{ flex: `${weight} 1 0` }}
								data-state={isActive ? visual : undefined}
								className={`sector-cell mono ${isActive ? 'active' : ''} ${isDone ? 'completed' : ''} ${isSkipped ? 'skipped' : ''}`}
								title={`Cue ${seg.cue_id}: ${seg.title} (${formatHMS(seg.planned_duration_ms)})`}
								onClick={() => void bridge.sendCommand({ command: 'jump_to_segment', segment_id: seg.id })}
							>
								{isActive && <span className="sector-cell-fill" style={{ width: `${progressPct}%` }} />}
								<span style={{ position: 'relative', zIndex: 1 }}>{seg.cue_id}</span>
							</button>
						)
					})}
					<div className="sector-finish-cap checker-band" title="Checkered Flag Finish" aria-hidden="true" />
				</div>
			</section>

			{/* MAIN WORKSPACE AREA */}
			<main id="main-operator" tabIndex={-1} className="workspace-area">
				{isRehearsal && (
					<div className="rehearsal-strip mono" role="status">
						<span>PURPLE SECTOR · REHEARSAL MODE ({snapshot?.rehearsal_speed}x) — LIVE OUTPUTS SUPPRESSED</span>
						<button
							type="button"
							onClick={() =>
								bridge.sendCommand({
									command: 'set_rehearsal_mode',
									enabled: false,
									speed_multiplier: 1.0,
								})
							}
						>
							EXIT REH
						</button>
					</div>
				)}

				{bannerNotice && (
					<div role="status" aria-live="polite" className="notice-strip">
						<span>{bannerNotice}</span>
						<button type="button" onClick={() => setBannerNotice(null)}>
							DISMISS
						</button>
					</div>
				)}

				{tab === 'rundown' ? (
					<div className="pitwall-split">
						{/* LEFT 62%: MASTER COUNTDOWN BAY + F1 TIMING TOWER */}
						<div className="pitwall-primary-col">
							<section className="timing-bay" data-state={visual} aria-label="Master Sector Countdown">
								<div className="timing-bay-head">
									<span className="flag-solid mono" data-tone={flagMeta.tone}>
										<RaceFlagGlyph tone={flagMeta.tone} size={13} />
										{flagMeta.flagLabel}
									</span>
									<span className="tabular mono" style={{ color: 'var(--fg-muted)', fontSize: '0.78rem' }}>
										CUE {snapshot?.active_cue_id ?? '—'} · PLAN {formatHMS(snapshot?.segment_planned_ms ?? 0)}
										{snapshot && snapshot.segment_adjustment_ms !== 0 && (
											<>
												{' '}
												({snapshot.segment_adjustment_ms > 0 ? '+' : '-'}
												{formatHMS(Math.abs(snapshot.segment_adjustment_ms))})
											</>
										)}
										{' · '}
										{progressPct}%
									</span>
								</div>

								<div className="timing-bay-body">
									<div className="countdown-row">
										<div className="countdown-digits tabular">{countdownText}</div>
										<div className="cue-identity">
											<div className="cue-title">
												{snapshot?.active_segment_title ?? 'No Segment Selected'}
											</div>
											{snapshot?.active_segment_speaker && (
												<div className="cue-speaker">{snapshot.active_segment_speaker}</div>
											)}
										</div>
									</div>
								</div>

								<div
									className="progress-strip"
									data-state={visual}
									role="progressbar"
									aria-label="Segment progress"
									aria-valuenow={progressPct}
									aria-valuemin={0}
									aria-valuemax={100}
								>
									<div className="progress-fill" style={{ width: `${progressPct}%` }} />
									<div className="progress-checker-end checker-band" aria-hidden="true" />
								</div>

								<div className="transport-strip">
									<div className="transport-group">
										<button
											type="button"
											className={isRunning ? 'pause-btn' : 'go-btn'}
											onClick={() => bridge.sendCommand({ command: 'toggle_start_pause' })}
										>
											{isRunning ? 'PAUSE [SPC]' : isPaused ? 'RESUME [SPC]' : 'GO [SPC]'}
										</button>
										<button
											type="button"
											onClick={() => bridge.sendCommand({ command: 'previous_segment' })}
										>
											PREV [P]
										</button>
										<button
											type="button"
											className="primary"
											onClick={() => bridge.sendCommand({ command: 'next_segment' })}
										>
											NEXT [N]
										</button>

										<div className="trim-group mono" aria-label="Time Trim">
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
										</div>
									</div>

									<div className="reset-guard" aria-label="Hold to Confirm Reset">
										<HoldButton
											label="HOLD: RST SEG"
											holdMs={settings?.hold_to_confirm_reset_ms ?? 600}
											onConfirm={() => void bridge.sendCommand({ command: 'reset_segment' })}
										/>
										<HoldButton
											label="HOLD: RST SHOW"
											holdMs={settings?.hold_to_confirm_reset_ms ?? 600}
											className="danger"
											onConfirm={() => void bridge.sendCommand({ command: 'reset_show' })}
										/>
									</div>
								</div>
							</section>

							{show && (
								<RunOfShowPanel
									show={show}
									activeSegmentId={snapshot?.active_segment_id ?? null}
									skippedIds={skippedSet}
									completedIds={completedSet}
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
						</div>

						{/* RIGHT 38%: 16:9 MULTIVIEWER STAGE FEED + PIT-BOARD + TELEMETRY + PROTOCOL BUS */}
						<aside className="pitwall-inspector-col" aria-label="Stage Confidence Monitor and Telemetry">
							<div className="inspector-section">
								<div className="section-kicker mono">
									<span>STAGE CONFIDENCE MULTIVIEW</span>
									<span>{syncStatus?.connected_clients ?? 0} LINK</span>
								</div>
								<div className="multiview-feed" data-state={visual}>
									<div className="multiview-osd-top mono">
										<span>DSM-1 · {flagMeta.shortLabel}</span>
										<span>{formatWallClock(nowMs, clockFormat)}</span>
									</div>
									<div className="multiview-center">
										{snapshot?.active_stage_message && (
											<div
												className={`multiview-flash ${snapshot.active_stage_message.urgent ? 'urgent' : ''}`}
											>
												{snapshot.active_stage_message.text}
											</div>
										)}
										<div className="multiview-clock tabular">{countdownText}</div>
										<div
											className="mono"
											style={{ fontSize: '0.7rem', color: 'var(--fg-muted)', textAlign: 'center' }}
										>
											{snapshot?.next_segment_title
												? `NEXT: [${snapshot.next_cue_id ?? ''}] ${snapshot.next_segment_title}`
												: 'CHECKERED FLAG — END'}
										</div>
									</div>
									<div className="multiview-osd-bottom" data-state={visual}>
										<div className="progress-fill" style={{ width: `${progressPct}%` }} />
										<div className="checker-band" style={{ inlineSize: '1.2rem', marginInlineStart: 'auto' }} />
									</div>
								</div>
							</div>

							{/* PIT-BOARD FLASH COMPOSER */}
							<div className="inspector-section">
								<div className="section-kicker mono">
									<span>PIT-BOARD FLASH MESSAGE</span>
								</div>
								<form
									onSubmit={(e) => {
										e.preventDefault()
										if (!stageMsgDraft.trim()) return
										void bridge.setStageMessage(stageMsgDraft.trim(), stageMsgUrgent, true)
									}}
								>
									<div className="field" style={{ marginBlockEnd: '0.45rem' }}>
										<input
											id="stage-msg-input"
											aria-label="Stage Display Flash Message"
											value={stageMsgDraft}
											onChange={(e) => setStageMsgDraft(e.target.value)}
											placeholder="Type message to presenter…"
										/>
									</div>
									<div style={{ display: 'flex', flexWrap: 'wrap', gap: '0.4rem', alignItems: 'center' }}>
										<label className="checkbox-row" style={{ margin: 0, fontSize: '0.78rem' }}>
											<input
												type="checkbox"
												checked={stageMsgUrgent}
												onChange={(e) => setStageMsgUrgent(e.target.checked)}
											/>
											RED FLAG
										</label>
										<button type="submit" className="primary" style={{ marginInlineStart: 'auto' }}>
											FLASH
										</button>
										<button
											type="button"
											onClick={() => {
												setStageMsgDraft('')
												void bridge.clearStageMessage()
											}}
										>
											CLEAR
										</button>
									</div>
								</form>
							</div>

							{/* TELEMETRY MATRIX + CHECKERED FINISH */}
							<div className="telemetry-matrix">
								<div className="telemetry-cell full">
									<div>
										<div className="section-kicker mono" style={{ marginBlockEnd: 0 }}>
											PROJECTED FINISH
										</div>
										<div className="telemetry-val tabular">
											{snapshot?.projected_end_utc_ms
												? formatWallClock(snapshot.projected_end_utc_ms, clockFormat)
												: '—'}
										</div>
									</div>
									<div className="finish-checker-tab checker-band" aria-hidden="true" />
								</div>
								<div className="telemetry-cell">
									<div className="section-kicker mono" style={{ marginBlockEnd: 0 }}>
										ELAPSED
									</div>
									<div className="telemetry-val tabular">
										{formatHMS(snapshot?.show_elapsed_ms ?? 0)}
									</div>
								</div>
								<div className="telemetry-cell">
									<div className="section-kicker mono" style={{ marginBlockEnd: 0 }}>
										REMAINING
									</div>
									<div className="telemetry-val tabular">
										{formatHMS(snapshot?.show_remaining_ms ?? 0)}
									</div>
								</div>
							</div>

							{snapshot?.active_segment_notes && (
								<div className="inspector-section">
									<div className="section-kicker mono">ACTIVE CUE NOTES</div>
									<div style={{ fontSize: '0.84rem', color: 'var(--fg)' }}>
										{snapshot.active_segment_notes}
									</div>
								</div>
							)}

							{/* SILKSCREEN PROTOCOL BUS STRIP */}
							<div className="inspector-section" style={{ borderBlockEnd: 'none' }}>
								<div className="section-kicker mono">
									<span>SHOW CONTROL BUS</span>
									<span>{outputsArmed ? 'ARMED' : 'SAFE'}</span>
								</div>
								<div className="protocol-matrix">
									<SacnLogo height={20} />
									<ArtNetLogo height={20} />
									<CompanionLogo height={20} />
									<OscLogo height={20} />
								</div>
							</div>
						</aside>
					</div>
				) : (
					<div className="subview-scroll">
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
					</div>
				)}
			</main>
		</div>
	)
}
