import React, { useState } from 'react'
import { formatHMS } from '../bridge'
import type {
	ActualsRunSummary,
	AppSettings,
	ClockFormat,
	ColorSafeMode,
	HardwareInventory,
	ShowPlan,
	SyncConfig,
	SyncStatus,
} from '../types'

interface SettingsAndSyncPanelProps {
	settings: AppSettings
	shows: ShowPlan[]
	activeShowId: string
	actualsRuns: ActualsRunSummary[]
	syncConfig: SyncConfig
	syncStatus: SyncStatus | null
	inventory: HardwareInventory | null
	onSaveSettings: (s: AppSettings) => Promise<void>
	onLoadShow: (id: string) => Promise<void>
	onDuplicateShow: (id: string) => Promise<void>
	onExportBundle: () => Promise<void>
	onImportBundle: (raw: string) => Promise<void>
	onExportRundownCsv: () => Promise<void>
	onExportRundownMd: () => Promise<void>
	onExportActualsCsv: () => Promise<void>
	onConfigureSync: (cfg: SyncConfig) => Promise<void>
}

export const SettingsAndSyncPanel: React.FC<SettingsAndSyncPanelProps> = ({
	settings,
	shows,
	activeShowId,
	actualsRuns,
	syncConfig,
	syncStatus,
	inventory,
	onSaveSettings,
	onLoadShow,
	onDuplicateShow,
	onExportBundle,
	onImportBundle,
	onExportRundownCsv,
	onExportRundownMd,
	onExportActualsCsv,
	onConfigureSync,
}) => {
	const [syncDraft, setSyncDraft] = useState<SyncConfig>(syncConfig)
	const [importText, setImportText] = useState('')
	const [copiedStageUrl, setCopiedStageUrl] = useState(false)

	const localStageUrl = (() => {
		const raw = syncStatus?.stage_display_url
		if (!raw) return null
		try {
			const parsed = new URL(raw)
			if (parsed.hostname === '127.0.0.1' || parsed.hostname === 'localhost') return null
			parsed.hostname = '127.0.0.1'
			return parsed.toString()
		} catch {
			return null
		}
	})()

	React.useEffect(() => setSyncDraft(syncConfig), [syncConfig])

	return (
		<section style={{ display: 'flex', flexDirection: 'column', gap: '1rem' }} aria-label="Settings, Sync and Show Library">
			<div className="grid-2">
				{/* Accessibility & Display Preferences */}
				<div className="card">
					<h2 style={{ marginTop: 0 }}>Accessibility, Display &amp; Alerts</h2>
					<div className="field">
						<label htmlFor="set-ui-scale">Operator UI Text Scale ({Math.round(settings.ui_text_scale * 100)}%)</label>
						<input
							id="set-ui-scale"
							type="range"
							min={0.85}
							max={1.6}
							step={0.05}
							value={settings.ui_text_scale}
							onChange={(e) => onSaveSettings({ ...settings, ui_text_scale: Number(e.target.value) })}
						/>
					</div>
					<div className="field">
						<label htmlFor="set-stage-scale">Stage Display Text Scale ({Math.round(settings.stage_text_scale * 100)}%)</label>
						<input
							id="set-stage-scale"
							type="range"
							min={0.75}
							max={1.5}
							step={0.05}
							value={settings.stage_text_scale}
							onChange={(e) => onSaveSettings({ ...settings, stage_text_scale: Number(e.target.value) })}
						/>
					</div>
					<div className="grid-2">
						<div className="field">
							<label htmlFor="set-color-mode">Color-Safe Status Indicators</label>
							<select
								id="set-color-mode"
								value={settings.color_safe_mode}
								onChange={(e) =>
									onSaveSettings({ ...settings, color_safe_mode: e.target.value as ColorSafeMode })
								}
							>
								<option value="standard">Standard Broadcast</option>
								<option value="high_contrast">High Contrast (WCAG AAA)</option>
								<option value="deuteranopia_safe">Deuteranopia Safe (Okabe-Ito)</option>
								<option value="protanopia_safe">Protanopia Safe (Okabe-Ito)</option>
								<option value="tritanopia_safe">Tritanopia Safe</option>
							</select>
						</div>
						<div className="field">
							<label htmlFor="set-clock-fmt">Clock Format</label>
							<select
								id="set-clock-fmt"
								value={settings.clock_format}
								onChange={(e) =>
									onSaveSettings({ ...settings, clock_format: e.target.value as ClockFormat })
								}
							>
								<option value="twenty_four_hour">24-Hour (14:30:00)</option>
								<option value="twelve_hour">12-Hour (2:30:00 PM)</option>
							</select>
						</div>
					</div>
					<div className="field">
						<label htmlFor="set-audio-dev">Cue Audio Output Device</label>
						<select
							id="set-audio-dev"
							value={settings.audio_device_name ?? ''}
							onChange={(e) =>
								onSaveSettings({ ...settings, audio_device_name: e.target.value || null })
							}
						>
							<option value="">System Default Audio Device</option>
							{(inventory?.audio_outputs ?? []).map((d) => (
								<option key={d} value={d}>{d}</option>
							))}
						</select>
					</div>
					<div className="checkbox-row">
						<input
							id="set-sound"
							type="checkbox"
							checked={settings.sound_enabled}
							onChange={(e) => onSaveSettings({ ...settings, sound_enabled: e.target.checked })}
						/>
						<label htmlFor="set-sound">Enable Audio Cue Chimes</label>
					</div>
					<div className="checkbox-row">
						<input
							id="set-vib"
							type="checkbox"
							checked={settings.vibration_enabled}
							onChange={(e) => onSaveSettings({ ...settings, vibration_enabled: e.target.checked })}
						/>
						<label htmlFor="set-vib">Enable Discreet Vibration / Haptic Alerts</label>
					</div>
					<div className="checkbox-row">
						<input
							id="set-lock"
							type="checkbox"
							checked={settings.edit_lock_when_live}
							onChange={(e) => onSaveSettings({ ...settings, edit_lock_when_live: e.target.checked })}
						/>
						<label htmlFor="set-lock">Auto-Lock Rundown Edits While Timer is Live</label>
					</div>
					<div className="field">
						<label htmlFor="set-hold">Hold-to-Confirm Reset Delay ({settings.hold_to_confirm_reset_ms}ms)</label>
						<input
							id="set-hold"
							type="number"
							min={0}
							max={2000}
							step={100}
							value={settings.hold_to_confirm_reset_ms}
							onChange={(e) =>
								onSaveSettings({
									...settings,
									hold_to_confirm_reset_ms: Math.max(0, Number(e.target.value) || 0),
								})
							}
						/>
					</div>
				</div>

				{/* Multi-Device LAN Sync & Web Stage Display */}
				<div className="card">
					<h2 style={{ marginTop: 0 }}>Multi-Device Sync &amp; Web Stage Display</h2>
					{syncStatus?.stage_display_url && (
						<div className="diagnostic-box ok">
							<div style={{ display: 'flex', flexWrap: 'wrap', alignItems: 'center', gap: '0.5rem' }}>
								<strong>LAN Stage Display URL:</strong>{' '}
								<code>{syncStatus.stage_display_url}</code>
								<button
									type="button"
									onClick={() => {
										void navigator.clipboard.writeText(syncStatus.stage_display_url ?? '').then(() => {
											setCopiedStageUrl(true)
											window.setTimeout(() => setCopiedStageUrl(false), 1600)
										})
									}}
								>
									{copiedStageUrl ? 'Copied' : 'Copy URL'}
								</button>
							</div>
							{localStageUrl && (
								<div style={{ fontSize: '0.84rem', marginTop: '0.25rem' }}>
									This PC: <code>{localStageUrl}</code>
								</div>
							)}
							<div style={{ fontSize: '0.84rem', color: 'var(--fg-muted)', marginTop: '0.2rem' }}>
								Open on any stage iPad, DSM monitor, or browser · Connected clients: {syncStatus.connected_clients}
								{syncStatus.leader_connected && ` · Leader Offset: ${syncStatus.clock_offset_ms}ms (RTT ${syncStatus.rtt_ms}ms)`}
							</div>
						</div>
					)}
					<div className="grid-2">
						<div className="field">
							<label htmlFor="sync-role">Device Sync Role</label>
							<select
								id="sync-role"
								value={syncDraft.role}
								onChange={(e) =>
									setSyncDraft({ ...syncDraft, role: e.target.value as SyncConfig['role'] })
								}
							>
								<option value="leader">Leader (Host Sync + Stage Display)</option>
								<option value="follower">Follower (Sync to Leader)</option>
								<option value="hot_standby">Hot Standby (Redundant Backup)</option>
								<option value="standalone">Standalone (Local Stage Display Only)</option>
							</select>
						</div>
						<div className="field">
							<label htmlFor="sync-port">Sync / Stage HTTP Port</label>
							<input
								id="sync-port"
								type="number"
								value={syncDraft.port}
								onChange={(e) => setSyncDraft({ ...syncDraft, port: Number(e.target.value) || 8088 })}
							/>
						</div>
					</div>
					{(syncDraft.role === 'follower' || syncDraft.role === 'hot_standby') && (
						<div className="field">
							<label htmlFor="sync-leader-url">Leader WebSocket URL</label>
							<input
								id="sync-leader-url"
								placeholder="ws://192.168.1.50:8088/ws/sync"
								value={syncDraft.leader_url ?? ''}
								onChange={(e) => setSyncDraft({ ...syncDraft, leader_url: e.target.value.trim() || null })}
							/>
						</div>
					)}
					<button type="button" className="primary" onClick={() => onConfigureSync(syncDraft)}>
						Apply Sync Settings
					</button>

					{(syncStatus?.discovered_peers ?? []).length > 0 && (
						<div style={{ marginTop: '1rem' }}>
							<h3 style={{ margin: '0 0 0.4rem' }}>Discovered ShowTimer Consoles (mDNS)</h3>
							{syncStatus?.discovered_peers.map((peer) => (
								<div key={peer.instance_name} style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', padding: '0.4rem 0', borderBottom: '1px solid var(--border)' }}>
									<span>
										<strong>{peer.show_title || peer.host}</strong> ({peer.ip}:{peer.port} · {peer.role})
									</span>
									<button
										type="button"
										onClick={() =>
											onConfigureSync({
												...syncDraft,
												role: 'follower',
												leader_url: `ws://${peer.ip}:${peer.port}/ws/sync`,
											})
										}
									>
										Follow
									</button>
								</div>
							))}
						</div>
					)}
				</div>
			</div>

			{/* Save, Duplicate, Import & Export */}
			<div className="card">
				<h2 style={{ marginTop: 0 }}>Saved Shows, Export &amp; Actuals Log</h2>
				<div style={{ display: 'flex', flexWrap: 'wrap', gap: '0.5rem', marginBottom: '0.9rem' }}>
					<button type="button" onClick={() => onDuplicateShow(activeShowId)}>
						Duplicate Active Show
					</button>
					<button type="button" onClick={() => onExportBundle()}>
						Export .showtimer Bundle
					</button>
					<button type="button" onClick={() => onExportRundownCsv()}>
						Export Rundown CSV
					</button>
					<button type="button" onClick={() => onExportRundownMd()}>
						Export Markdown Cue Sheet
					</button>
					<button type="button" onClick={() => onExportActualsCsv()}>
						Export Actuals Log CSV
					</button>
				</div>

				<div className="grid-2">
					<div>
						<h3 style={{ marginTop: 0 }}>Reusable Show Plans</h3>
						{shows.map((s) => (
							<div
								key={s.id}
								style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', padding: '0.45rem 0', borderBottom: '1px solid var(--border)' }}
							>
								<div>
									<strong>{s.title}</strong> ({s.segments.length} segments)
								</div>
								<button
									type="button"
									className={s.id === activeShowId ? 'primary' : ''}
									onClick={() => onLoadShow(s.id)}
								>
									{s.id === activeShowId ? 'Active' : 'Load'}
								</button>
							</div>
						))}
					</div>

					<div>
						<h3 style={{ marginTop: 0 }}>Import .showtimer JSON</h3>
						<textarea
							rows={3}
							style={{ width: '100%' }}
							aria-label="Paste .showtimer JSON bundle"
							placeholder="Paste exported .showtimer JSON here to import across Windows / macOS…"
							value={importText}
							onChange={(e) => setImportText(e.target.value)}
						/>
						<button
							type="button"
							style={{ marginTop: '0.45rem' }}
							disabled={!importText.trim()}
							onClick={async () => {
								await onImportBundle(importText)
								setImportText('')
							}}
						>
							Import Show Bundle
						</button>
					</div>
				</div>

				{/* Actuals History Table */}
				{actualsRuns.length > 0 && (
					<div style={{ marginTop: '1.1rem' }} className="table-wrap">
						<table className="data-table">
							<caption>Latest recorded actual segment start/end times</caption>
							<thead>
								<tr>
									<th scope="col">Cue</th>
									<th scope="col">Segment</th>
									<th scope="col">Planned</th>
									<th scope="col">Actual</th>
									<th scope="col">Overtime</th>
									<th scope="col">Variance</th>
								</tr>
							</thead>
							<tbody>
								{actualsRuns[0].entries.map((entry) => (
									<tr key={entry.id}>
										<td className="tabular">{entry.cue_id}</td>
										<td>
											{entry.title}{' '}
											{entry.was_skipped && <span className="pill">SKIPPED</span>}
											{entry.rehearsal && <span className="pill rehearsal">REHEARSAL</span>}
										</td>
										<td className="tabular">{formatHMS(entry.planned_duration_ms)}</td>
										<td className="tabular">{formatHMS(entry.actual_elapsed_ms)}</td>
										<td className="tabular">{entry.overtime_ms > 0 ? `+${formatHMS(entry.overtime_ms)}` : '—'}</td>
										<td className="tabular">
											{entry.variance_ms >= 0
												? `+${formatHMS(entry.variance_ms)}`
												: `-${formatHMS(-entry.variance_ms)}`}
										</td>
									</tr>
								))}
							</tbody>
						</table>
					</div>
				)}
			</div>
		</section>
	)
}
