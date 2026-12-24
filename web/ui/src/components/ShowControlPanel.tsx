import React, { useState } from 'react'
import { HoldButton } from './HoldButton'
import { ArtNetLogo, CompanionLogo, MidiLogo, OscLogo, SacnLogo } from './ShowTimerSymbols'
import type {
	AuditEntry,
	ControlStatusSnapshot,
	CueMapping,
	HardwareInventory,
	NetworkDiagnosticReport,
	ShowControlConfig,
} from '../types'

interface ShowControlPanelProps {
	mode: 'inputs' | 'outputs' | 'diagnostics'
	config: ShowControlConfig
	status: ControlStatusSnapshot | null
	inventory: HardwareInventory | null
	diagnostics: NetworkDiagnosticReport | null
	auditEntries: AuditEntry[]
	onApplyConfig: (cfg: ShowControlConfig) => Promise<void>
	onSetArmed: (armed: boolean) => Promise<void>
	onSetTestMode: (enabled: boolean) => Promise<void>
	onEmergencyRelease: () => Promise<void>
	onTestFireMapping: (mappingId: string) => Promise<void>
	onRunDiagnostics: (scanDmx: boolean) => Promise<void>
	onRefreshAudit: () => Promise<void>
}

export const ShowControlPanel: React.FC<ShowControlPanelProps> = ({
	mode,
	config,
	status,
	inventory,
	diagnostics,
	auditEntries,
	onApplyConfig,
	onSetArmed,
	onSetTestMode,
	onEmergencyRelease,
	onTestFireMapping,
	onRunDiagnostics,
	onRefreshAudit,
}) => {
	const [draft, setDraft] = useState<ShowControlConfig>(config)
	const [saving, setSaving] = useState(false)
	const [auditFilter, setAuditFilter] = useState<'all' | 'inbound' | 'outbound' | 'error'>('all')
	const [newMappingName, setNewMappingName] = useState('Segment Start sACN Pulse')
	const [newMappingUniv, setNewMappingUniv] = useState(1)
	const [newMappingCh, setNewMappingCh] = useState(1)

	React.useEffect(() => {
		setDraft(config)
	}, [config])

	const save = async (next: ShowControlConfig) => {
		setSaving(true)
		try {
			await onApplyConfig(next)
		} finally {
			setSaving(false)
		}
	}

	const interfaces = inventory?.network_interfaces ?? []

	const renderInterfaceSelect = (
		id: string,
		label: string,
		value: string,
		onChange: (ip: string) => void,
	) => (
		<div className="field">
			<label htmlFor={id}>{label}</label>
			<select id={id} value={value} onChange={(e) => onChange(e.target.value)}>
				<option value="0.0.0.0">All Interfaces (0.0.0.0)</option>
				<option value="127.0.0.1">Localhost Only (127.0.0.1)</option>
				{interfaces.map((nic) => (
					<option key={`${nic.name}-${nic.ipv4}`} value={nic.ipv4}>
						{nic.name} ({nic.ipv4})
					</option>
				))}
			</select>
		</div>
	)

	// =========================================================================
	// TAB 1: REMOTE CONTROL INPUTS (Controls ShowTimer)
	// =========================================================================
	if (mode === 'inputs') {
		return (
			<section aria-labelledby="inputs-heading" style={{ display: 'flex', flexDirection: 'column', gap: '1rem' }}>
				<div className="card" style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: '0.75rem' }}>
					<div>
						<h2 id="inputs-heading" style={{ margin: 0 }}>Remote Control Inputs</h2>
						<p style={{ margin: '0.2rem 0 0', color: 'var(--fg-muted)' }}>
							Inbound commands from OSC, Bitfocus Companion, MIDI/MSC, TCP/UDP, and GPI that drive ShowTimer. Kept strictly separate from Cue &amp; Data Outputs.
						</p>
					</div>
					<button type="button" className="primary" disabled={saving} onClick={() => save(draft)}>
						{saving ? 'Applying…' : 'Apply Input Settings'}
					</button>
				</div>

				<div className="grid-2">
					{/* OSC Input */}
					<div className="card">
						<div className="protocol-card-header">
							<h3 style={{ margin: 0 }}>OSC Server (UDP Input &amp; Feedback)</h3>
							<OscLogo height={22} />
						</div>
						<div className="checkbox-row">
							<input
								id="osc-in-en"
								type="checkbox"
								checked={draft.inputs.osc_in.enabled}
								onChange={(e) =>
									setDraft({
										...draft,
										inputs: { ...draft.inputs, osc_in: { ...draft.inputs.osc_in, enabled: e.target.checked } },
									})
								}
							/>
							<label htmlFor="osc-in-en">Enable OSC Remote Control Input</label>
						</div>
						{renderInterfaceSelect('osc-in-nic', 'Bind Network Interface', draft.inputs.osc_in.bind_interface, (ip) =>
							setDraft({
								...draft,
								inputs: { ...draft.inputs, osc_in: { ...draft.inputs.osc_in, bind_interface: ip } },
							}),
						)}
						<div className="field">
							<label htmlFor="osc-in-port">Listen UDP Port</label>
							<input
								id="osc-in-port"
								type="number"
								value={draft.inputs.osc_in.port}
								onChange={(e) =>
									setDraft({
										...draft,
										inputs: { ...draft.inputs, osc_in: { ...draft.inputs.osc_in, port: Number(e.target.value) || 8000 } },
									})
								}
							/>
						</div>
						<div className="checkbox-row">
							<input
								id="osc-fb-en"
								type="checkbox"
								checked={draft.inputs.osc_in.feedback_enabled}
								onChange={(e) =>
									setDraft({
										...draft,
										inputs: {
											...draft.inputs,
											osc_in: { ...draft.inputs.osc_in, feedback_enabled: e.target.checked },
										},
									})
								}
							/>
							<label htmlFor="osc-fb-en">Send Two-Way OSC Status Feedback</label>
						</div>
						{draft.inputs.osc_in.feedback_enabled && (
							<div className="grid-2">
								<div className="field">
									<label htmlFor="osc-fb-host">Feedback Host</label>
									<input
										id="osc-fb-host"
										value={draft.inputs.osc_in.feedback_target_host}
										onChange={(e) =>
											setDraft({
												...draft,
												inputs: {
													...draft.inputs,
													osc_in: { ...draft.inputs.osc_in, feedback_target_host: e.target.value },
												},
											})
										}
									/>
								</div>
								<div className="field">
									<label htmlFor="osc-fb-port">Feedback Port</label>
									<input
										id="osc-fb-port"
										type="number"
										value={draft.inputs.osc_in.feedback_target_port}
										onChange={(e) =>
											setDraft({
												...draft,
												inputs: {
													...draft.inputs,
													osc_in: { ...draft.inputs.osc_in, feedback_target_port: Number(e.target.value) || 9000 },
												},
											})
										}
									/>
								</div>
							</div>
						)}
						<p style={{ fontSize: '0.82rem', color: 'var(--fg-muted)', marginBottom: 0 }}>
							Addresses: <code>/showtimer/start</code>, <code>/pause</code>, <code>/toggle</code>, <code>/next</code>, <code>/prev</code>, <code>/reset</code>, <code>/jump/cue &lt;id&gt;</code>, <code>/adjust &lt;sec&gt;</code>, <code>/message &lt;text&gt;</code>
						</p>
					</div>

					{/* Bitfocus Companion */}
					<div className="card">
						<div className="protocol-card-header">
							<h3 style={{ margin: 0 }}>Bitfocus Companion Integration</h3>
							<CompanionLogo height={22} />
						</div>
						<div className="checkbox-row">
							<input
								id="comp-en"
								type="checkbox"
								checked={draft.inputs.companion.enabled}
								onChange={(e) =>
									setDraft({
										...draft,
										inputs: { ...draft.inputs, companion: { ...draft.inputs.companion, enabled: e.target.checked } },
									})
								}
							/>
							<label htmlFor="comp-en">Enable Companion Bidirectional WS/HTTP API</label>
						</div>
						{renderInterfaceSelect('comp-nic', 'Bind Network Interface', draft.inputs.companion.bind_interface, (ip) =>
							setDraft({
								...draft,
								inputs: { ...draft.inputs, companion: { ...draft.inputs.companion, bind_interface: ip } },
							}),
						)}
						<div className="field">
							<label htmlFor="comp-port">Companion Port</label>
							<input
								id="comp-port"
								type="number"
								value={draft.inputs.companion.port}
								onChange={(e) =>
									setDraft({
										...draft,
										inputs: { ...draft.inputs, companion: { ...draft.inputs.companion, port: Number(e.target.value) || 8089 } },
									})
								}
							/>
						</div>
						<div className="field">
							<label htmlFor="comp-token">Optional Bearer Auth Token</label>
							<input
								id="comp-token"
								value={draft.inputs.companion.auth_token ?? ''}
								placeholder="Leave empty for open LAN access"
								onChange={(e) =>
									setDraft({
										...draft,
										inputs: {
											...draft.inputs,
											companion: { ...draft.inputs.companion, auth_token: e.target.value.trim() || null },
										},
									})
								}
							/>
						</div>
						<p style={{ fontSize: '0.82rem', color: 'var(--fg-muted)', marginBottom: 0 }}>
							Use the bundled <code>companion-module-showtimer</code> module pointing to{' '}
							<code>ws://&lt;this-ip&gt;:{draft.inputs.companion.port}/ws/companion</code> for instant Stream Deck variables &amp; feedbacks.
						</p>
					</div>

					{/* MIDI / MSC Input */}
					<div className="card">
						<div className="protocol-card-header">
							<h3 style={{ margin: 0 }}>MIDI &amp; MIDI Show Control (MSC)</h3>
							<MidiLogo height={22} />
						</div>
						<div className="checkbox-row">
							<input
								id="midi-in-en"
								type="checkbox"
								checked={draft.inputs.midi_in.enabled}
								onChange={(e) =>
									setDraft({
										...draft,
										inputs: { ...draft.inputs, midi_in: { ...draft.inputs.midi_in, enabled: e.target.checked } },
									})
								}
							/>
							<label htmlFor="midi-in-en">Enable MIDI / MSC Remote Input</label>
						</div>
						<div className="field">
							<label htmlFor="midi-in-port">MIDI Input Device</label>
							<select
								id="midi-in-port"
								value={draft.inputs.midi_in.port_name ?? ''}
								onChange={(e) =>
									setDraft({
										...draft,
										inputs: { ...draft.inputs, midi_in: { ...draft.inputs.midi_in, port_name: e.target.value || null } },
									})
								}
							>
								<option value="">First Available MIDI Device</option>
								{(inventory?.midi_devices.inputs ?? []).map((p) => (
									<option key={p} value={p}>{p}</option>
								))}
							</select>
						</div>
						<div className="checkbox-row">
							<input
								id="midi-msc-en"
								type="checkbox"
								checked={draft.inputs.midi_in.accept_msc}
								onChange={(e) =>
									setDraft({
										...draft,
										inputs: { ...draft.inputs, midi_in: { ...draft.inputs.midi_in, accept_msc: e.target.checked } },
									})
								}
							/>
							<label htmlFor="midi-msc-en">Accept MSC Go / Stop / Resume / Reset SysEx (Device ID {draft.inputs.midi_in.msc_device_id})</label>
						</div>
					</div>

					{/* TCP / UDP & GPI Input */}
					<div className="card">
						<h3 style={{ marginTop: 0 }}>Raw TCP / UDP &amp; Serial GPI Inputs</h3>
						<div className="checkbox-row">
							<input
								id="net-in-en"
								type="checkbox"
								checked={draft.inputs.net_in.enabled}
								onChange={(e) =>
									setDraft({
										...draft,
										inputs: { ...draft.inputs, net_in: { ...draft.inputs.net_in, enabled: e.target.checked } },
									})
								}
							/>
							<label htmlFor="net-in-en">Enable Raw TCP/UDP Trigger Listener</label>
						</div>
						<div className="grid-2">
							<div className="field">
								<label htmlFor="net-in-proto">Transport</label>
								<select
									id="net-in-proto"
									value={draft.inputs.net_in.transport}
									onChange={(e) =>
										setDraft({
											...draft,
											inputs: {
												...draft.inputs,
												net_in: { ...draft.inputs.net_in, transport: e.target.value as 'tcp' | 'udp' },
											},
										})
									}
								>
									<option value="udp">UDP</option>
									<option value="tcp">TCP</option>
								</select>
							</div>
							<div className="field">
								<label htmlFor="net-in-port">Port</label>
								<input
									id="net-in-port"
									type="number"
									value={draft.inputs.net_in.port}
									onChange={(e) =>
										setDraft({
											...draft,
											inputs: { ...draft.inputs, net_in: { ...draft.inputs.net_in, port: Number(e.target.value) || 9100 } },
										})
									}
								/>
							</div>
						</div>
						<hr style={{ borderColor: 'var(--border)', margin: '0.8rem 0' }} />
						<div className="checkbox-row">
							<input
								id="gpi-in-en"
								type="checkbox"
								checked={draft.inputs.gpi_in.enabled}
								onChange={(e) =>
									setDraft({
										...draft,
										inputs: { ...draft.inputs, gpi_in: { ...draft.inputs.gpi_in, enabled: e.target.checked } },
									})
								}
							/>
							<label htmlFor="gpi-in-en">Enable Serial Contact-Closure GPI Input</label>
						</div>
						<div className="field">
							<label htmlFor="gpi-port">Serial Port</label>
							<select
								id="gpi-port"
								value={draft.inputs.gpi_in.serial_port ?? ''}
								onChange={(e) =>
									setDraft({
										...draft,
										inputs: { ...draft.inputs, gpi_in: { ...draft.inputs.gpi_in, serial_port: e.target.value || null } },
									})
								}
							>
								<option value="">None Selected</option>
								{(inventory?.serial_ports ?? []).map((sp) => (
									<option key={sp.name} value={sp.name}>
										{sp.name} — {sp.description}
									</option>
								))}
							</select>
						</div>
					</div>
				</div>
			</section>
		)
	}

	// =========================================================================
	// TAB 2: CUE & DATA OUTPUTS (Lighting Art-Net/sACN, OSC, MIDI, Relay, Cue Mapper)
	// =========================================================================
	if (mode === 'outputs') {
		const armed = status?.outputs_armed ?? false
		const testMode = status?.test_mode ?? false

		const addQuickDmxMapping = () => {
			const m: CueMapping = {
				id: crypto.randomUUID(),
				name: newMappingName.trim() || 'DMX Trigger',
				enabled: true,
				trigger: { event: 'segment_started', cue_id_filter: null },
				action: {
					kind: 'dmx',
					protocol: 'both',
					universe: newMappingUniv,
					channel: newMappingCh,
					behavior: { mode: 'pulse', value: 255, baseline: 0, duration_ms: 300 },
				},
				cooldown_ms: 250,
				notes: 'Created from Cue Mapper',
			}
			const next = { ...draft, global_mappings: [...draft.global_mappings, m] }
			setDraft(next)
			void save(next)
		}

		const applyPreset = (presetId: string) => {
			const preset = draft.presets.find((p) => p.id === presetId)
			if (!preset) return
			const cloned = preset.mappings.map((m) => ({ ...m, id: crypto.randomUUID() }))
			const next = { ...draft, global_mappings: [...draft.global_mappings, ...cloned] }
			setDraft(next)
			void save(next)
		}

		return (
			<section aria-labelledby="outputs-heading" style={{ display: 'flex', flexDirection: 'column', gap: '1rem' }}>
				{/* Safety Master Gate Banner */}
				<div className="card" style={{ borderColor: armed ? 'var(--lumos-cyan)' : 'var(--border)', borderWidth: 2 }}>
					<div style={{ display: 'flex', flexWrap: 'wrap', justifyContent: 'space-between', alignItems: 'center', gap: '0.85rem' }}>
						<div>
							<h2 id="outputs-heading" style={{ margin: 0 }}>
								Cue &amp; Data Outputs — Bus Safety Gate
							</h2>
							<p style={{ margin: '0.2rem 0 0', color: 'var(--fg-muted)' }}>
								Outbound lighting (Art-Net / sACN), OSC, MIDI/MSC, Webhooks, TCP/UDP, and Relays reacting to timer events.
							</p>
						</div>
						<div style={{ display: 'flex', flexWrap: 'wrap', gap: '0.5rem' }}>
							<button
								type="button"
								className={armed ? 'armed-btn' : 'success'}
								onClick={() => onSetArmed(!armed)}
							>
								{armed ? '⚡ BUS ARMED (Click to Disarm)' : '○ Bus Disarmed (Click to Arm)'}
							</button>
							<button
								type="button"
								className={testMode ? 'warn' : ''}
								onClick={() => onSetTestMode(!testMode)}
							>
								{testMode ? 'Test Mode: ON (sACN Preview)' : 'Test Mode: OFF'}
							</button>
							<HoldButton
								label="PANIC / Release DMX"
								holdMs={400}
								className="danger"
								onConfirm={() => void onEmergencyRelease()}
							/>
							<button type="button" className="primary" disabled={saving} onClick={() => save(draft)}>
								{saving ? 'Applying…' : 'Apply Output Settings'}
							</button>
						</div>
					</div>
				</div>

				<div className="grid-2">
					{/* Art-Net 4 */}
					<div className="card">
						<div className="protocol-card-header">
							<h3 style={{ margin: 0 }}>Art-Net™ 4 Lighting Output</h3>
							<ArtNetLogo height={24} />
						</div>
						<p style={{ margin: '0 0 0.65rem', fontSize: '0.74rem', color: 'var(--fg-muted)' }}>
							Art-Net™ Designed by and Copyright Artistic Licence Engineering Ltd.
						</p>
						<div className="checkbox-row">
							<input
								id="artnet-en"
								type="checkbox"
								checked={draft.outputs.artnet.enabled}
								onChange={(e) =>
									setDraft({
										...draft,
										outputs: { ...draft.outputs, artnet: { ...draft.outputs.artnet, enabled: e.target.checked } },
									})
								}
							/>
							<label htmlFor="artnet-en">Enable Art-Net 4 Output (UDP 6454)</label>
						</div>
						{renderInterfaceSelect('artnet-nic', 'Bind Network Interface', draft.outputs.artnet.bind_interface, (ip) =>
							setDraft({
								...draft,
								outputs: { ...draft.outputs, artnet: { ...draft.outputs.artnet, bind_interface: ip } },
							}),
						)}
						<div className="grid-2">
							<div className="field">
								<label htmlFor="artnet-ip">Target Node / Broadcast IP</label>
								<input
									id="artnet-ip"
									value={draft.outputs.artnet.target_ip}
									onChange={(e) =>
										setDraft({
											...draft,
											outputs: { ...draft.outputs, artnet: { ...draft.outputs.artnet, target_ip: e.target.value } },
										})
									}
								/>
							</div>
							<div className="field">
								<label htmlFor="artnet-merge">Merge Behavior</label>
								<select
									id="artnet-merge"
									value={draft.outputs.artnet.merge_mode}
									onChange={(e) =>
										setDraft({
											...draft,
											outputs: {
												...draft.outputs,
												artnet: { ...draft.outputs.artnet, merge_mode: e.target.value as 'htp' | 'ltp' },
											},
										})
									}
								>
									<option value="ltp">LTP (Latest Takes Precedence)</option>
									<option value="htp">HTP (Highest Takes Precedence)</option>
								</select>
							</div>
						</div>
						<div className="grid-2">
							<div className="field">
								<label htmlFor="artnet-net">Net (0–127) / Sub-Net (0–15)</label>
								<div style={{ display: 'flex', gap: '0.4rem' }}>
									<input
										id="artnet-net"
										type="number"
										min={0}
										max={127}
										value={draft.outputs.artnet.net}
										onChange={(e) =>
											setDraft({
												...draft,
												outputs: { ...draft.outputs, artnet: { ...draft.outputs.artnet, net: Number(e.target.value) || 0 } },
											})
										}
									/>
									<input
										aria-label="Art-Net Sub-Net"
										type="number"
										min={0}
										max={15}
										value={draft.outputs.artnet.subnet}
										onChange={(e) =>
											setDraft({
												...draft,
												outputs: { ...draft.outputs, artnet: { ...draft.outputs.artnet, subnet: Number(e.target.value) || 0 } },
											})
										}
									/>
								</div>
							</div>
							<div className="field">
								<label htmlFor="artnet-hz">Refresh Rate (Hz)</label>
								<input
									id="artnet-hz"
									type="number"
									min={1}
									max={44}
									value={draft.outputs.artnet.refresh_hz}
									onChange={(e) =>
										setDraft({
											...draft,
											outputs: { ...draft.outputs, artnet: { ...draft.outputs.artnet, refresh_hz: Number(e.target.value) || 40 } },
										})
									}
								/>
							</div>
						</div>
					</div>

					{/* sACN / ANSI E1.31 */}
					<div className="card">
						<div className="protocol-card-header">
							<h3 style={{ margin: 0 }}>sACN (ANSI E1.31) Lighting Output</h3>
							<SacnLogo height={24} />
						</div>
						<div className="checkbox-row">
							<input
								id="sacn-en"
								type="checkbox"
								checked={draft.outputs.sacn.enabled}
								onChange={(e) =>
									setDraft({
										...draft,
										outputs: { ...draft.outputs, sacn: { ...draft.outputs.sacn, enabled: e.target.checked } },
									})
								}
							/>
							<label htmlFor="sacn-en">Enable sACN E1.31 Output (UDP 5568)</label>
						</div>
						{renderInterfaceSelect('sacn-nic', 'Bind Network Interface (Multicast IF)', draft.outputs.sacn.bind_interface, (ip) =>
							setDraft({
								...draft,
								outputs: { ...draft.outputs, sacn: { ...draft.outputs.sacn, bind_interface: ip } },
							}),
						)}
						<div className="grid-2">
							<div className="field">
								<label htmlFor="sacn-prio">Priority (0–200, default 100)</label>
								<input
									id="sacn-prio"
									type="number"
									min={0}
									max={200}
									value={draft.outputs.sacn.priority}
									onChange={(e) =>
										setDraft({
											...draft,
											outputs: { ...draft.outputs, sacn: { ...draft.outputs.sacn, priority: Number(e.target.value) || 100 } },
										})
									}
								/>
							</div>
							<div className="field">
								<label htmlFor="sacn-src">Source Name</label>
								<input
									id="sacn-src"
									value={draft.outputs.sacn.source_name}
									onChange={(e) =>
										setDraft({
											...draft,
											outputs: { ...draft.outputs, sacn: { ...draft.outputs.sacn, source_name: e.target.value } },
										})
									}
								/>
							</div>
						</div>
						<div className="checkbox-row">
							<input
								id="sacn-mcast"
								type="checkbox"
								checked={draft.outputs.sacn.use_multicast}
								onChange={(e) =>
									setDraft({
										...draft,
										outputs: { ...draft.outputs, sacn: { ...draft.outputs.sacn, use_multicast: e.target.checked } },
									})
								}
							/>
							<label htmlFor="sacn-mcast">Multicast (239.255.x.x) · Sends 3× Stream_Terminated on Disarm</label>
						</div>
						<div className="checkbox-row">
							<input
								id="sacn-preview"
								type="checkbox"
								checked={draft.outputs.sacn.preview_flag_in_test_mode}
								onChange={(e) =>
									setDraft({
										...draft,
										outputs: {
											...draft.outputs,
											sacn: { ...draft.outputs.sacn, preview_flag_in_test_mode: e.target.checked },
										},
									})
								}
							/>
							<label htmlFor="sacn-preview">Set E1.31 Preview_Data Bit in Test Mode</label>
						</div>
					</div>
				</div>

				{/* Cue Mappings & Presets */}
				<div className="card">
					<div style={{ display: 'flex', flexWrap: 'wrap', justifyContent: 'space-between', alignItems: 'center', gap: '0.75rem', marginBottom: '0.8rem' }}>
						<div>
							<h3 style={{ margin: 0 }}>Cue Mappings &amp; Reusable Presets</h3>
							<p style={{ margin: '0.15rem 0 0', color: 'var(--fg-muted)', fontSize: '0.88rem' }}>
								Map ShowTimer lifecycle events to DMX channels, OSC addresses, MIDI/MSC cues, Webhooks, TCP/UDP, or Relays.
							</p>
						</div>
						<div style={{ display: 'flex', flexWrap: 'wrap', gap: '0.45rem' }}>
							{draft.presets.map((p) => (
								<button key={p.id} type="button" onClick={() => applyPreset(p.id)}>
									+ Preset: {p.category}
								</button>
							))}
						</div>
					</div>

					<div style={{ display: 'flex', flexWrap: 'wrap', gap: '0.5rem', alignItems: 'end', marginBottom: '0.9rem' }}>
						<div className="field" style={{ marginBottom: 0 }}>
							<label htmlFor="map-name">Quick Add DMX Cue Name</label>
							<input id="map-name" value={newMappingName} onChange={(e) => setNewMappingName(e.target.value)} />
						</div>
						<div className="field" style={{ marginBottom: 0 }}>
							<label htmlFor="map-univ">Universe</label>
							<input id="map-univ" type="number" min={0} max={63999} value={newMappingUniv} onChange={(e) => setNewMappingUniv(Number(e.target.value) || 1)} style={{ width: '6rem' }} />
						</div>
						<div className="field" style={{ marginBottom: 0 }}>
							<label htmlFor="map-ch">Channel (1–512)</label>
							<input id="map-ch" type="number" min={1} max={512} value={newMappingCh} onChange={(e) => setNewMappingCh(Number(e.target.value) || 1)} style={{ width: '6rem' }} />
						</div>
						<button type="button" className="primary" onClick={addQuickDmxMapping}>
							+ Add Cue Mapping
						</button>
					</div>

					<div className="table-wrap">
						<table className="data-table">
							<caption>Configured outbound cue mappings</caption>
							<thead>
								<tr>
									<th scope="col">On</th>
									<th scope="col">Name</th>
									<th scope="col">Trigger Event</th>
									<th scope="col">Protocol Action</th>
									<th scope="col">Manual Test / Remove</th>
								</tr>
							</thead>
							<tbody>
								{draft.global_mappings.length === 0 ? (
									<tr>
										<td colSpan={5} style={{ color: 'var(--fg-muted)' }}>
											No cue mappings configured yet — load a preset above or add a custom cue.
										</td>
									</tr>
								) : (
									draft.global_mappings.map((m) => (
										<tr key={m.id}>
											<td>
												<input
													type="checkbox"
													aria-label={`Enable ${m.name}`}
													checked={m.enabled}
													onChange={(e) => {
														const next = {
															...draft,
															global_mappings: draft.global_mappings.map((x) =>
																x.id === m.id ? { ...x, enabled: e.target.checked } : x,
															),
														}
														setDraft(next)
														void save(next)
													}}
												/>
											</td>
											<td style={{ fontWeight: 600 }}>{m.name}</td>
											<td><code>{JSON.stringify(m.trigger)}</code></td>
											<td><code>{JSON.stringify(m.action)}</code></td>
											<td>
												<div style={{ display: 'flex', gap: '0.4rem' }}>
													<button type="button" onClick={() => onTestFireMapping(m.id)}>
														Test Fire
													</button>
													<button
														type="button"
														className="danger"
														aria-label={`Remove ${m.name}`}
														onClick={() => {
															const next = {
																...draft,
																global_mappings: draft.global_mappings.filter((x) => x.id !== m.id),
															}
															setDraft(next)
															void save(next)
														}}
													>
														✕
													</button>
												</div>
											</td>
										</tr>
									))
								)}
							</tbody>
						</table>
					</div>
				</div>
			</section>
		)
	}

	// =========================================================================
	// TAB 3: NETWORK SETUP, TWO-WAY TELEMETRY, DIAGNOSTICS & AUDIT LOG
	// =========================================================================
	const filteredAudit = auditEntries.filter((e) => {
		if (auditFilter === 'all') return true
		if (auditFilter === 'error') return e.severity === 'error' || e.severity === 'blocked'
		return e.direction === auditFilter
	})

	return (
		<section aria-labelledby="diag-heading" style={{ display: 'flex', flexDirection: 'column', gap: '1rem' }}>
			<div className="card" style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: '0.75rem' }}>
				<div>
					<h2 id="diag-heading" style={{ margin: 0 }}>Network Setup, Two-Way Status &amp; Diagnostics</h2>
					<p style={{ margin: '0.2rem 0 0', color: 'var(--fg-muted)' }}>
						Inspect NIC bindings, catch port collisions &amp; DMX address overlaps, scan Art-Net/sACN networks, and review command telemetry.
					</p>
				</div>
				<div style={{ display: 'flex', gap: '0.5rem', flexWrap: 'wrap' }}>
					<button type="button" onClick={() => onRunDiagnostics(false)}>
						Check Conflicts
					</button>
					<button type="button" className="primary" onClick={() => onRunDiagnostics(true)}>
						Scan Art-Net &amp; sACN Network
					</button>
					<button type="button" onClick={() => onRefreshAudit()}>
						Refresh Log
					</button>
				</div>
			</div>

			{/* Pre-flight Issues */}
			{diagnostics && (
				<div className="card">
					<h3 style={{ marginTop: 0 }}>Pre-Flight Validation &amp; Conflict Guard</h3>
					{diagnostics.issues.map((issue) => (
						<div key={`${issue.code}-${issue.title}`} className={`diagnostic-box ${issue.level}`}>
							<div style={{ fontWeight: 700 }}>
								[{issue.level.toUpperCase()}] {issue.title}
							</div>
							<div style={{ fontSize: '0.9rem', marginTop: '0.2rem' }}>{issue.detail}</div>
							<div style={{ fontSize: '0.85rem', color: 'var(--fg-muted)', marginTop: '0.25rem' }}>
								Guidance: {issue.remediation}
							</div>
						</div>
					))}
					{diagnostics.artnet_nodes.length > 0 && (
						<div style={{ marginTop: '0.75rem' }}>
							<strong>Discovered Art-Net Nodes:</strong>{' '}
							{diagnostics.artnet_nodes.map((n) => `${n.short_name || n.ip} (${n.ip})`).join(', ')}
						</div>
					)}
					{diagnostics.sacn_sources.length > 0 && (
						<div style={{ marginTop: '0.5rem' }}>
							<strong>Observed sACN Sources:</strong>{' '}
							{diagnostics.sacn_sources
								.map((s) => `${s.source_name} U${s.universe} Prio ${s.priority} (${s.ip})`)
								.join(', ')}
						</div>
					)}
				</div>
			)}

			{/* Two-way Adapter Health */}
			<div className="card">
				<h3 style={{ marginTop: 0 }}>Two-Way Connection Status</h3>
				<div className="table-wrap">
					<table className="data-table">
						<caption>Active show-control adapters and packet counters</caption>
						<thead>
							<tr>
								<th scope="col">Adapter</th>
								<th scope="col">Direction</th>
								<th scope="col">Health</th>
								<th scope="col">Endpoint</th>
								<th scope="col">In / Out</th>
								<th scope="col">Last Activity / Error</th>
							</tr>
						</thead>
						<tbody>
							{(status?.adapters ?? []).length === 0 ? (
								<tr>
									<td colSpan={6} style={{ color: 'var(--fg-muted)' }}>
										No active control adapters enabled yet.
									</td>
								</tr>
							) : (
								(status?.adapters ?? []).map((ad) => (
									<tr key={ad.id}>
										<td style={{ fontWeight: 700 }}>{ad.name}</td>
										<td>{ad.direction}</td>
										<td>
											<span className="pill">{ad.health}</span>
										</td>
										<td><code>{ad.endpoint ?? '—'}</code></td>
										<td className="tabular">{ad.packets_in} / {ad.packets_out}</td>
										<td style={{ color: ad.last_error ? 'var(--overtime)' : 'var(--fg-muted)' }}>
											{ad.last_error ?? ad.last_message ?? 'Idle'}
										</td>
									</tr>
								))
							)}
						</tbody>
					</table>
				</div>
			</div>

			{/* Command & Cue Audit Log */}
			<div className="card">
				<div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: '0.5rem', marginBottom: '0.75rem' }}>
					<h3 style={{ margin: 0 }}>Command &amp; Cue Audit Log</h3>
					<div style={{ display: 'flex', gap: '0.35rem' }}>
						{(['all', 'inbound', 'outbound', 'error'] as const).map((f) => (
							<button
								key={f}
								type="button"
								className={auditFilter === f ? 'primary' : ''}
								onClick={() => setAuditFilter(f)}
							>
								{f}
							</button>
						))}
					</div>
				</div>
				<div className="audit-log">
					{filteredAudit.length === 0 ? (
						<p style={{ color: 'var(--fg-muted)' }}>No log events recorded yet.</p>
					) : (
						filteredAudit.map((entry) => (
							<div key={entry.id} style={{ padding: '0.3rem 0', borderBottom: '1px solid var(--border)' }}>
								<span style={{ color: 'var(--fg-muted)' }}>
									{new Date(entry.timestamp_utc_ms).toLocaleTimeString()}
								</span>{' '}
								<strong>[{entry.direction.toUpperCase()}/{entry.protocol}]</strong>{' '}
								<span style={{ color: entry.severity === 'error' || entry.severity === 'blocked' ? 'var(--overtime)' : 'inherit' }}>
									({entry.severity}) {entry.summary}
								</span>
							</div>
						))
					)}
				</div>
			</div>
		</section>
	)
}
