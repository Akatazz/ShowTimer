import React, { useRef, useState } from 'react'
import { formatHMS, formatWallClock } from '../bridge'
import type { ClockFormat, ProjectedSegmentEntry, Segment, SegmentGroup, ShowPlan, TimingMode } from '../types'

interface RunOfShowPanelProps {
	show: ShowPlan
	activeSegmentId: string | null
	skippedIds: Set<string>
	completedIds: Set<string>
	projectionMap: Map<string, ProjectedSegmentEntry>
	clockFormat: ClockFormat
	editLocked: boolean
	onJumpToSegment: (segmentId: string) => void
	onSkipToggle: (segmentId: string, currentlySkipped: boolean) => void
	onSaveShow: (updated: ShowPlan) => void
}

export const RunOfShowPanel: React.FC<RunOfShowPanelProps> = ({
	show,
	activeSegmentId,
	skippedIds,
	completedIds,
	projectionMap,
	clockFormat,
	editLocked,
	onJumpToSegment,
	onSkipToggle,
	onSaveShow,
}) => {
	const dialogRef = useRef<HTMLDialogElement | null>(null)
	const [editingSeg, setEditingSeg] = useState<Segment | null>(null)
	const [dragId, setDragId] = useState<string | null>(null)
	const [newGroupName, setNewGroupName] = useState('')

	const openEditor = (seg: Segment) => {
		setEditingSeg({ ...seg })
		dialogRef.current?.showModal()
	}

	const addSegment = () => {
		if (editLocked) return
		const nextNum = String(show.segments.length + 1)
		const newSeg: Segment = {
			id: crypto.randomUUID(),
			cue_id: nextNum,
			group_id: show.groups[0]?.id ?? null,
			title: `Segment ${nextNum}`,
			speaker: '',
			notes: '',
			timing_mode: 'duration',
			planned_duration_ms: 300_000,
			fixed_start_time: null,
			hard_out: false,
			absorb_overrun: false,
			min_break_duration_ms: 0,
			auto_advance: false,
			skippable: true,
			alert_overrides: null,
		}
		onSaveShow({ ...show, segments: [...show.segments, newSeg] })
		openEditor(newSeg)
	}

	const addGroup = () => {
		if (editLocked || !newGroupName.trim()) return
		const g: SegmentGroup = {
			id: crypto.randomUUID(),
			title: newGroupName.trim(),
			color_token: 'blue',
			collapsed: false,
			order_index: show.groups.length,
		}
		setNewGroupName('')
		onSaveShow({ ...show, groups: [...show.groups, g] })
	}

	const moveSegment = (index: number, delta: number) => {
		if (editLocked) return
		const target = index + delta
		if (target < 0 || target >= show.segments.length) return
		const copy = [...show.segments]
		const [item] = copy.splice(index, 1)
		copy.splice(target, 0, item)
		onSaveShow({ ...show, segments: copy })
	}

	const handleDropOn = (targetId: string) => {
		if (editLocked || !dragId || dragId === targetId) return
		const fromIdx = show.segments.findIndex((s) => s.id === dragId)
		const toIdx = show.segments.findIndex((s) => s.id === targetId)
		if (fromIdx < 0 || toIdx < 0) return
		const copy = [...show.segments]
		const [item] = copy.splice(fromIdx, 1)
		copy.splice(toIdx, 0, item)
		setDragId(null)
		onSaveShow({ ...show, segments: copy })
	}

	const deleteSegment = (segId: string) => {
		if (editLocked) return
		onSaveShow({ ...show, segments: show.segments.filter((s) => s.id !== segId) })
	}

	const commitEdit = (e: React.FormEvent) => {
		e.preventDefault()
		if (!editingSeg) return
		const updatedSegments = show.segments.map((s) => (s.id === editingSeg.id ? editingSeg : s))
		onSaveShow({ ...show, segments: updatedSegments })
		dialogRef.current?.close()
	}

	const groupNameMap = new Map(show.groups.map((g) => [g.id, g.title]))

	return (
		<section className="card" aria-labelledby="ros-heading">
			<div style={{ display: 'flex', flexWrap: 'wrap', justifyContent: 'space-between', alignItems: 'center', gap: '0.75rem', marginBottom: '0.85rem' }}>
				<div>
					<h2 id="ros-heading" style={{ margin: 0 }}>Run of Show</h2>
					<p style={{ margin: '0.2rem 0 0', color: 'var(--fg-muted)', fontSize: '0.9rem' }}>
						{editLocked
							? 'Live Edit Lock is ON — reorder and delete are protected against accidental taps.'
							: 'Drag rows or use arrow buttons to reorder cues. Click any cue to jump or edit.'}
					</p>
				</div>
				<div style={{ display: 'flex', flexWrap: 'wrap', gap: '0.5rem', alignItems: 'center' }}>
					<input
						type="text"
						value={newGroupName}
						disabled={editLocked}
						onChange={(e) => setNewGroupName(e.target.value)}
						placeholder="New group name…"
						aria-label="New segment group title"
					/>
					<button type="button" disabled={editLocked || !newGroupName.trim()} onClick={addGroup}>
						+ Group
					</button>
					<button type="button" className="primary" disabled={editLocked} onClick={addSegment}>
						+ Add Segment
					</button>
				</div>
			</div>

			<div className="table-wrap">
				<table className="data-table">
					<caption>Show rundown segments, timing modes, projected times, and live controls</caption>
					<thead>
						<tr>
							<th scope="col">Cue</th>
							<th scope="col">Group</th>
							<th scope="col">Segment &amp; Notes</th>
							<th scope="col">Mode</th>
							<th scope="col">Planned</th>
							<th scope="col">Projected Window</th>
							<th scope="col">Actions</th>
						</tr>
					</thead>
					<tbody>
						{show.segments.map((seg, idx) => {
							const isActive = seg.id === activeSegmentId
							const isSkipped = skippedIds.has(seg.id)
							const isDone = completedIds.has(seg.id)
							const proj = projectionMap.get(seg.id)
							return (
								<tr
									key={seg.id}
									draggable={!editLocked}
									onDragStart={() => setDragId(seg.id)}
									onDragOver={(e) => {
										if (!editLocked) e.preventDefault()
									}}
									onDrop={() => handleDropOn(seg.id)}
									className={`${isActive ? 'active-row' : ''} ${isSkipped ? 'skipped-row' : ''}`}
								>
									<td className="tabular" style={{ fontWeight: 700 }}>
										{isActive && <span aria-label="Active">▶ </span>}
										{isDone && !isActive && <span aria-label="Completed">✓ </span>}
										{seg.cue_id}
									</td>
									<td>{seg.group_id ? groupNameMap.get(seg.group_id) ?? '—' : '—'}</td>
									<td>
										<div style={{ fontWeight: 700 }}>{seg.title}</div>
										{seg.speaker && (
											<div style={{ fontSize: '0.84rem', color: 'var(--fg-muted)' }}>
												{seg.speaker}
											</div>
										)}
										{seg.notes && (
											<div style={{ fontSize: '0.82rem', color: 'var(--fg-muted)', marginTop: '0.15rem' }}>
												{seg.notes}
											</div>
										)}
										{proj && proj.absorbed_overrun_ms > 0 && (
											<div style={{ fontSize: '0.8rem', color: 'var(--on-track)', fontWeight: 600 }}>
												Absorbing {formatHMS(proj.absorbed_overrun_ms)} overrun
											</div>
										)}
										{proj && proj.fixed_time_conflict && (
											<div style={{ fontSize: '0.8rem', color: 'var(--overtime)', fontWeight: 700 }}>
												⚠ Fixed-start conflict
											</div>
										)}
									</td>
									<td>
										<span className="pill">{seg.timing_mode.replace('_', ' ')}</span>
										{seg.fixed_start_time && (
											<div className="tabular" style={{ fontSize: '0.8rem', color: 'var(--fg-muted)', marginTop: '0.2rem' }}>
												@ {seg.fixed_start_time}
											</div>
										)}
									</td>
									<td className="tabular">{formatHMS(seg.planned_duration_ms)}</td>
									<td className="tabular" style={{ fontSize: '0.86rem', color: 'var(--fg-muted)' }}>
										{proj
											? `${formatWallClock(proj.projected_start_utc_ms, clockFormat)} – ${formatWallClock(proj.projected_end_utc_ms, clockFormat)}`
											: '—'}
									</td>
									<td>
										<div style={{ display: 'flex', flexWrap: 'wrap', gap: '0.35rem' }}>
											<button
												type="button"
												aria-label={`Jump to cue ${seg.cue_id} ${seg.title}`}
												onClick={() => onJumpToSegment(seg.id)}
											>
												Go
											</button>
											<button
												type="button"
												aria-label={`${isSkipped ? 'Unskip' : 'Skip'} cue ${seg.cue_id}`}
												onClick={() => onSkipToggle(seg.id, isSkipped)}
											>
												{isSkipped ? 'Restore' : 'Skip'}
											</button>
											<button
												type="button"
												disabled={editLocked}
												aria-label={`Edit cue ${seg.cue_id}`}
												onClick={() => openEditor(seg)}
											>
												Edit
											</button>
											<button
												type="button"
												disabled={editLocked || idx === 0}
												aria-label={`Move cue ${seg.cue_id} up`}
												onClick={() => moveSegment(idx, -1)}
											>
												↑
											</button>
											<button
												type="button"
												disabled={editLocked || idx === show.segments.length - 1}
												aria-label={`Move cue ${seg.cue_id} down`}
												onClick={() => moveSegment(idx, 1)}
											>
												↓
											</button>
											<button
												type="button"
												className="danger"
												disabled={editLocked || isActive}
												aria-label={`Delete cue ${seg.cue_id}`}
												onClick={() => deleteSegment(seg.id)}
											>
												✕
											</button>
										</div>
									</td>
								</tr>
							)
						})}
					</tbody>
				</table>
			</div>

			{/* Native <dialog> Segment Editor per Modern Web Guidance */}
			<dialog ref={dialogRef} aria-labelledby="seg-dialog-title">
				{editingSeg && (
					<form onSubmit={commitEdit}>
						<h1 id="seg-dialog-title" style={{ marginTop: 0, fontSize: '1.35rem' }}>
							Edit Segment — Cue {editingSeg.cue_id}
						</h1>
						<div className="grid-2">
							<div className="field">
								<label htmlFor="seg-cue">Cue ID</label>
								<input
									id="seg-cue"
									required
									value={editingSeg.cue_id}
									onChange={(e) => setEditingSeg({ ...editingSeg, cue_id: e.target.value })}
								/>
							</div>
							<div className="field">
								<label htmlFor="seg-group">Group</label>
								<select
									id="seg-group"
									value={editingSeg.group_id ?? ''}
									onChange={(e) =>
										setEditingSeg({ ...editingSeg, group_id: e.target.value || null })
									}
								>
									<option value="">Ungrouped</option>
									{show.groups.map((g) => (
										<option key={g.id} value={g.id}>
											{g.title}
										</option>
									))}
								</select>
							</div>
						</div>
						<div className="field">
							<label htmlFor="seg-title">Segment Title</label>
							<input
								id="seg-title"
								required
								autoFocus
								value={editingSeg.title}
								onChange={(e) => setEditingSeg({ ...editingSeg, title: e.target.value })}
							/>
						</div>
						<div className="grid-2">
							<div className="field">
								<label htmlFor="seg-speaker">Speaker / Crew Owner</label>
								<input
									id="seg-speaker"
									value={editingSeg.speaker}
									onChange={(e) => setEditingSeg({ ...editingSeg, speaker: e.target.value })}
								/>
							</div>
							<div className="field">
								<label htmlFor="seg-dur">Planned Duration (seconds)</label>
								<input
									id="seg-dur"
									type="number"
									min={0}
									step={5}
									value={Math.round(editingSeg.planned_duration_ms / 1000)}
									onChange={(e) =>
										setEditingSeg({
											...editingSeg,
											planned_duration_ms: Math.max(0, Number(e.target.value) || 0) * 1000,
										})
									}
								/>
							</div>
						</div>
						<div className="grid-2">
							<div className="field">
								<label htmlFor="seg-mode">Timing Mode</label>
								<select
									id="seg-mode"
									value={editingSeg.timing_mode}
									onChange={(e) =>
										setEditingSeg({ ...editingSeg, timing_mode: e.target.value as TimingMode })
									}
								>
									<option value="duration">Duration-Based</option>
									<option value="fixed_start">Fixed Start Time</option>
									<option value="break">Break / Buffer</option>
									<option value="optional">Optional / Skippable</option>
								</select>
							</div>
							<div className="field">
								<label htmlFor="seg-fixed">Fixed Start (HH:MM:SS)</label>
								<input
									id="seg-fixed"
									placeholder="14:00:00"
									value={editingSeg.fixed_start_time ?? ''}
									onChange={(e) =>
										setEditingSeg({
											...editingSeg,
											fixed_start_time: e.target.value.trim() || null,
										})
									}
								/>
							</div>
						</div>
						<div className="checkbox-row">
							<input
								id="seg-auto"
								type="checkbox"
								checked={editingSeg.auto_advance}
								onChange={(e) => setEditingSeg({ ...editingSeg, auto_advance: e.target.checked })}
							/>
							<label htmlFor="seg-auto">Auto-advance to next segment at 00:00</label>
						</div>
						{editingSeg.timing_mode === 'break' && (
							<div className="grid-2">
								<div className="checkbox-row">
									<input
										id="seg-absorb"
										type="checkbox"
										checked={editingSeg.absorb_overrun}
										onChange={(e) =>
											setEditingSeg({ ...editingSeg, absorb_overrun: e.target.checked })
										}
									/>
									<label htmlFor="seg-absorb">Absorb prior overrun automatically</label>
								</div>
								<div className="field">
									<label htmlFor="seg-minbreak">Minimum Break (seconds)</label>
									<input
										id="seg-minbreak"
										type="number"
										min={0}
										value={Math.round(editingSeg.min_break_duration_ms / 1000)}
										onChange={(e) =>
											setEditingSeg({
												...editingSeg,
												min_break_duration_ms: Math.max(0, Number(e.target.value) || 0) * 1000,
											})
										}
									/>
								</div>
							</div>
						)}
						<div className="field">
							<label htmlFor="seg-notes">Cue &amp; Stage Notes</label>
							<textarea
								id="seg-notes"
								rows={3}
								value={editingSeg.notes}
								onChange={(e) => setEditingSeg({ ...editingSeg, notes: e.target.value })}
							/>
						</div>
						<div style={{ display: 'flex', justifyContent: 'flex-end', gap: '0.5rem', marginTop: '1rem' }}>
							<button type="button" onClick={() => dialogRef.current?.close()}>
								Cancel
							</button>
							<button type="submit" className="primary">
								Save Segment
							</button>
						</div>
					</form>
				)}
			</dialog>
		</section>
	)
}
