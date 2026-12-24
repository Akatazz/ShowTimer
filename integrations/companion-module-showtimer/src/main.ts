import {
	InstanceBase,
	InstanceStatus,
	Regex,
	runEntrypoint,
	type SomeCompanionConfigField,
} from '@companion-module/base'
import WebSocket from 'ws'
import { buildActionDefinitions } from './actions.js'
import { buildFeedbackDefinitions } from './feedbacks.js'
import { buildPresets } from './presets.js'
import {
	DEFAULT_FEEDBACK_FLAGS,
	formatActionMessage,
	type CompanionFeedbackFlags,
	type CompanionStatePayload,
	type ShowTimerModuleConfig,
} from './types.js'
import { VARIABLE_DEFINITIONS } from './variables.js'

export class ShowTimerInstance extends InstanceBase<ShowTimerModuleConfig> {
	private config: ShowTimerModuleConfig = { host: '127.0.0.1', port: 8089 }
	private ws: WebSocket | null = null
	private reconnectTimer: NodeJS.Timeout | null = null
	private flags: CompanionFeedbackFlags = { ...DEFAULT_FEEDBACK_FLAGS }

	async init(config: ShowTimerModuleConfig): Promise<void> {
		this.config = config
		this.setVariableDefinitions(VARIABLE_DEFINITIONS)
		this.setActionDefinitions(buildActionDefinitions((action, arg) => this.sendAction(action, arg)))
		this.setFeedbackDefinitions(buildFeedbackDefinitions(() => this.flags))
		this.setPresetDefinitions(buildPresets())
		this.connectWs()
	}

	async configUpdated(config: ShowTimerModuleConfig): Promise<void> {
		this.config = config
		this.cleanupWs()
		this.connectWs()
	}

	async destroy(): Promise<void> {
		this.cleanupWs()
	}

	getConfigFields(): SomeCompanionConfigField[] {
		return [
			{
				type: 'textinput',
				id: 'host',
				label: 'ShowTimer Host / IP',
				width: 8,
				default: '127.0.0.1',
				regex: Regex.HOSTNAME,
			},
			{
				type: 'number',
				id: 'port',
				label: 'Companion WS Port (8089 standalone or 8088 shared Sync)',
				width: 4,
				default: 8089,
				min: 1,
				max: 65535,
			},
			{
				type: 'textinput',
				id: 'token',
				label: 'Optional Auth Token',
				width: 12,
				default: '',
			},
		]
	}

	private cleanupWs(): void {
		if (this.reconnectTimer) {
			clearTimeout(this.reconnectTimer)
			this.reconnectTimer = null
		}
		if (this.ws) {
			this.ws.removeAllListeners()
			try {
				this.ws.close()
			} catch {
				// ignore
			}
			this.ws = null
		}
	}

	private connectWs(): void {
		const url = `ws://${this.config.host}:${this.config.port}/ws/companion`
		this.updateStatus(InstanceStatus.Connecting)

		const headers: Record<string, string> = {}
		if (this.config.token && this.config.token.trim().length > 0) {
			headers.Authorization = `Bearer ${this.config.token.trim()}`
		}

		const ws = new WebSocket(url, { headers })
		this.ws = ws

		ws.on('open', () => {
			this.updateStatus(InstanceStatus.Ok)
			this.log('info', `Connected to ShowTimer at ${url}`)
		})

		ws.on('message', (data) => {
			try {
				const parsed = JSON.parse(data.toString()) as CompanionStatePayload
				if (parsed.type === 'companion_state') {
					this.flags = parsed.feedbacks
					this.setVariableValues(parsed.variables)
					this.checkFeedbacks()
				}
			} catch (err) {
				this.log('warn', `Failed to parse ShowTimer message: ${String(err)}`)
			}
		})

		ws.on('error', (err) => {
			this.log('error', `ShowTimer WS error: ${err.message}`)
			this.updateStatus(InstanceStatus.ConnectionFailure)
		})

		ws.on('close', () => {
			this.updateStatus(InstanceStatus.Disconnected)
			this.reconnectTimer = setTimeout(() => this.connectWs(), 2000)
		})
	}

	private sendAction(action: string, argument?: string): void {
		if (!this.ws || this.ws.readyState !== WebSocket.OPEN) {
			this.log('warn', `Cannot send '${action}': not connected to ShowTimer`)
			return
		}
		this.ws.send(formatActionMessage(action, argument))
	}
}

runEntrypoint(ShowTimerInstance, [])
