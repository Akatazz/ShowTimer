import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type {
	ActualsRunSummary,
	AppSettings,
	AuditEntry,
	ClockFormat,
	ControlStatusSnapshot,
	HardwareInventory,
	MonitorInfo,
	NetworkDiagnosticReport,
	ShowControlConfig,
	ShowPlan,
	StageMessage,
	SyncConfig,
	SyncStatus,
	TimerSnapshot,
	VisualState,
} from './types'

export function isTauriRuntime(): boolean {
	return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
}

export function formatHMS(ms: number): string {
	const totalSecs = Math.floor(Math.abs(ms) / 1000)
	const h = Math.floor(totalSecs / 3600)
	const m = Math.floor((totalSecs % 3600) / 60)
	const s = totalSecs % 60
	const p = (n: number) => String(n).padStart(2, '0')
	return h > 0 ? `${p(h)}:${p(m)}:${p(s)}` : `${p(m)}:${p(s)}`
}

export function formatCountdown(remainingMs: number, overtimeMs: number): string {
	if (overtimeMs > 0) {
		return `+${formatHMS(overtimeMs)}`
	}
	return formatHMS(Math.max(0, remainingMs))
}

export function formatVariance(varianceMs: number): { label: string; kind: 'on' | 'ahead' | 'behind' } {
	if (Math.abs(varianceMs) < 1000) {
		return { label: 'On Schedule', kind: 'on' }
	}
	if (varianceMs > 0) {
		return { label: `Behind +${formatHMS(varianceMs)}`, kind: 'behind' }
	}
	return { label: `Ahead -${formatHMS(-varianceMs)}`, kind: 'ahead' }
}

export function formatWallClock(utcMs: number, format: ClockFormat): string {
	const d = new Date(utcMs)
	return d.toLocaleTimeString([], {
		hour: '2-digit',
		minute: '2-digit',
		second: '2-digit',
		hour12: format === 'twelve_hour',
	})
}

export function visualStateMeta(state: VisualState): { label: string; symbol: string } {
	switch (state) {
		case 'on_track':
			return { label: 'ON TRACK', symbol: '●' }
		case 'near_end':
			return { label: 'NEAR END', symbol: '▲' }
		case 'wrap':
			return { label: 'WRAP', symbol: '◆' }
		case 'overtime':
			return { label: 'OVERTIME', symbol: '✕' }
	}
}

export function raceFlagMeta(
	state: VisualState,
	rehearsal = false,
	paused = false,
): { flagLabel: string; shortLabel: string; symbol: string; tone: string } {
	if (rehearsal) {
		return { flagLabel: 'PURPLE SECTOR · REHEARSAL', shortLabel: 'REHEARSAL', symbol: '◈', tone: 'rehearsal' }
	}
	if (paused) {
		return { flagLabel: 'SAFETY CAR · HOLD', shortLabel: 'PAUSED', symbol: '⏸', tone: 'paused' }
	}
	switch (state) {
		case 'on_track':
			return { flagLabel: 'GREEN FLAG · ON TRACK', shortLabel: 'GREEN FLAG', symbol: '▶', tone: 'on_track' }
		case 'near_end':
			return { flagLabel: 'YELLOW FLAG · NEAR END', shortLabel: 'CAUTION', symbol: '▲', tone: 'near_end' }
		case 'wrap':
			return { flagLabel: 'FINAL LAP · WRAP NOW', shortLabel: 'FINAL LAP', symbol: '⚑', tone: 'wrap' }
		case 'overtime':
			return { flagLabel: 'RED FLAG · OVERTIME', shortLabel: 'RED FLAG', symbol: '✕', tone: 'overtime' }
	}
}

export interface AlertNotificationPayload {
	alert_id: string
	label: string
	visual_state: VisualState
	vibrate: boolean
	notify: boolean
}

export const bridge = {
	async getSnapshot(): Promise<TimerSnapshot> {
		if (isTauriRuntime()) {
			return invoke<TimerSnapshot>('get_snapshot')
		}
		const res = await fetch('/api/v1/snapshot')
		return res.json()
	},

	async getShow(): Promise<ShowPlan> {
		if (isTauriRuntime()) {
			return invoke<ShowPlan>('get_current_show')
		}
		const res = await fetch('/api/v1/show')
		return res.json()
	},

	async listShows(): Promise<ShowPlan[]> {
		if (isTauriRuntime()) {
			return invoke<ShowPlan[]>('list_shows')
		}
		return [await this.getShow()]
	},

	async loadShow(showId: string): Promise<TimerSnapshot> {
		return invoke<TimerSnapshot>('load_show', { showId })
	},

	async saveShowLive(show: ShowPlan): Promise<TimerSnapshot> {
		return invoke<TimerSnapshot>('update_show_live', { show })
	},

	async duplicateShow(showId: string, newTitle?: string): Promise<ShowPlan> {
		return invoke<ShowPlan>('duplicate_show', { showId, newTitle: newTitle ?? null })
	},

	async deleteShow(showId: string): Promise<void> {
		return invoke<void>('delete_show', { showId })
	},

	async sendCommand(command: Record<string, unknown>): Promise<TimerSnapshot> {
		if (isTauriRuntime()) {
			return invoke<TimerSnapshot>('execute_command', { command })
		}
		const res = await fetch('/api/v1/command', {
			method: 'POST',
			headers: { 'Content-Type': 'application/json' },
			body: JSON.stringify(command),
		})
		return res.json()
	},

	async setStageMessage(text: string, urgent: boolean, flash: boolean, ttlMs?: number): Promise<TimerSnapshot> {
		const now = Date.now()
		const msg: StageMessage = {
			text,
			urgent,
			flash,
			issued_at_utc_ms: now,
			expires_at_utc_ms: ttlMs ? now + ttlMs : null,
		}
		return this.sendCommand({ command: 'set_stage_message', message: msg })
	},

	async clearStageMessage(): Promise<TimerSnapshot> {
		return this.sendCommand({ command: 'clear_stage_message' })
	},

	async getSettings(): Promise<AppSettings> {
		if (isTauriRuntime()) {
			return invoke<AppSettings>('get_settings')
		}
		return {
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
	},

	async saveSettings(settings: AppSettings): Promise<void> {
		if (isTauriRuntime()) {
			await invoke('save_settings', { settings })
		}
	},

	async getActualsRuns(includeRehearsal: boolean): Promise<ActualsRunSummary[]> {
		if (!isTauriRuntime()) return []
		return invoke<ActualsRunSummary[]>('list_actuals_runs', { includeRehearsal })
	},

	async exportBundleJson(): Promise<string> {
		return invoke<string>('export_show_bundle')
	},

	async importBundleJson(rawJson: string): Promise<ShowPlan> {
		return invoke<ShowPlan>('import_show_bundle', { rawJson })
	},

	async exportRundownCsv(): Promise<string> {
		return invoke<string>('export_rundown_csv_cmd')
	},

	async exportRundownMarkdown(): Promise<string> {
		return invoke<string>('export_rundown_markdown_cmd')
	},

	async exportActualsCsv(): Promise<string> {
		return invoke<string>('export_actuals_csv_cmd')
	},

	async getSyncConfig(): Promise<SyncConfig> {
		return invoke<SyncConfig>('get_sync_config')
	},

	async getSyncStatus(): Promise<SyncStatus> {
		return invoke<SyncStatus>('get_sync_status')
	},

	async configureSync(config: SyncConfig): Promise<SyncStatus> {
		return invoke<SyncStatus>('configure_sync', { config })
	},

	async getControlConfig(): Promise<ShowControlConfig> {
		return invoke<ShowControlConfig>('get_control_config')
	},

	async applyControlConfig(config: ShowControlConfig): Promise<ControlStatusSnapshot> {
		return invoke<ControlStatusSnapshot>('apply_control_config', { config })
	},

	async getControlStatus(): Promise<ControlStatusSnapshot> {
		return invoke<ControlStatusSnapshot>('get_control_status')
	},

	async setOutputsArmed(armed: boolean): Promise<ControlStatusSnapshot> {
		return invoke<ControlStatusSnapshot>('set_outputs_armed', { armed })
	},

	async setTestMode(enabled: boolean): Promise<ControlStatusSnapshot> {
		return invoke<ControlStatusSnapshot>('set_test_mode', { enabled })
	},

	async emergencyReleaseAll(): Promise<ControlStatusSnapshot> {
		return invoke<ControlStatusSnapshot>('emergency_release_all')
	},

	async testFireMapping(mappingId: string): Promise<string> {
		return invoke<string>('test_fire_mapping', { mappingId })
	},

	async getRecentAudit(limit = 150): Promise<AuditEntry[]> {
		if (!isTauriRuntime()) return []
		return invoke<AuditEntry[]>('get_recent_audit', { limit })
	},

	async runDiagnostics(scanDmx: boolean): Promise<NetworkDiagnosticReport> {
		return invoke<NetworkDiagnosticReport>('run_network_diagnostics', { scanDmx })
	},

	async listHardwareInventory(): Promise<HardwareInventory> {
		return invoke<HardwareInventory>('list_hardware_inventory')
	},

	async listMonitors(): Promise<MonitorInfo[]> {
		if (!isTauriRuntime()) return []
		return invoke<MonitorInfo[]>('list_monitors')
	},

	async openStageDisplay(monitorIndex: number | null, fullscreen: boolean): Promise<void> {
		if (isTauriRuntime()) {
			await invoke('open_stage_display_window', { monitorIndex, fullscreen })
		} else {
			window.open(`${window.location.origin}/#stage`, '_blank', 'noopener')
		}
	},

	async closeStageDisplay(): Promise<void> {
		if (isTauriRuntime()) {
			await invoke('close_stage_display_window')
		}
	},

	subscribeLive(
		onSnapshot: (snap: TimerSnapshot) => void,
		onAlert?: (alert: AlertNotificationPayload) => void,
		onControlStatus?: (status: ControlStatusSnapshot) => void,
	): () => void {
		if (isTauriRuntime()) {
			const unlisteners: UnlistenFn[] = []
			let disposed = false
			void (async () => {
				const u1 = await listen<TimerSnapshot>('timer:snapshot', (ev) => onSnapshot(ev.payload))
				if (disposed) {
					u1()
					return
				}
				unlisteners.push(u1)
				if (onAlert) {
					const u2 = await listen<AlertNotificationPayload>('timer:alert', (ev) => onAlert(ev.payload))
					unlisteners.push(u2)
				}
				if (onControlStatus) {
					const u3 = await listen<ControlStatusSnapshot>('control:status', (ev) =>
						onControlStatus(ev.payload),
					)
					unlisteners.push(u3)
				}
			})()
			return () => {
				disposed = true
				for (const fn of unlisteners) fn()
			}
		}

		// Web / LAN Stage Display WebSocket subscription with auto-reconnect
		let ws: WebSocket | null = null
		let closed = false
		let reconnectTimer: number | null = null

		const connect = () => {
			if (closed) return
			const proto = window.location.protocol === 'https:' ? 'wss:' : 'ws:'
			ws = new WebSocket(`${proto}//${window.location.host}/ws/sync`)
			ws.onmessage = (ev) => {
				try {
					const msg = JSON.parse(ev.data)
					if (msg.snapshot) {
						onSnapshot(msg.snapshot as TimerSnapshot)
					}
				} catch {
					// ignore malformed frame
				}
			}
			ws.onclose = () => {
				if (!closed) {
					reconnectTimer = window.setTimeout(connect, 1500)
				}
			}
		}
		connect()

		return () => {
			closed = true
			if (reconnectTimer !== null) window.clearTimeout(reconnectTimer)
			ws?.close()
		}
	},
}
