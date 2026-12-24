import React, { useEffect, useRef, useState } from 'react'

interface HoldButtonProps {
	label: string
	holdMs: number
	className?: string
	disabled?: boolean
	ariaLabel?: string
	onConfirm: () => void
}

/**
 * Operator safety button: when `holdMs > 0`, requires pressing and holding (pointer or Space/Enter)
 * to prevent accidental live-show resets, jumps, or panic triggers.
 */
export const HoldButton: React.FC<HoldButtonProps> = ({
	label,
	holdMs,
	className = '',
	disabled = false,
	ariaLabel,
	onConfirm,
}) => {
	const [progress, setProgress] = useState(0)
	const startRef = useRef<number | null>(null)
	const rafRef = useRef<number | null>(null)
	const firedRef = useRef(false)

	const cancelHold = () => {
		startRef.current = null
		firedRef.current = false
		if (rafRef.current !== null) {
			cancelAnimationFrame(rafRef.current)
			rafRef.current = null
		}
		setProgress(0)
	}

	useEffect(() => cancelHold, [])

	const beginHold = () => {
		if (disabled) return
		if (holdMs <= 0) {
			onConfirm()
			return
		}
		firedRef.current = false
		startRef.current = performance.now()
		const step = (now: number) => {
			if (startRef.current === null) return
			const elapsed = now - startRef.current
			const pct = Math.min(1, elapsed / holdMs)
			setProgress(pct)
			if (pct >= 1 && !firedRef.current) {
				firedRef.current = true
				cancelHold()
				onConfirm()
				return
			}
			rafRef.current = requestAnimationFrame(step)
		}
		rafRef.current = requestAnimationFrame(step)
	}

	return (
		<button
			type="button"
			disabled={disabled}
			className={`hold-btn ${className}`}
			aria-label={ariaLabel ?? (holdMs > 0 ? `${label} (hold to confirm)` : label)}
			onPointerDown={beginHold}
			onPointerUp={cancelHold}
			onPointerLeave={cancelHold}
			onPointerCancel={cancelHold}
			onKeyDown={(e) => {
				if ((e.key === ' ' || e.key === 'Enter') && !e.repeat) {
					e.preventDefault()
					beginHold()
				}
			}}
			onKeyUp={(e) => {
				if (e.key === ' ' || e.key === 'Enter') {
					cancelHold()
				}
			}}
		>
			{progress > 0 && <span className="hold-btn-fill" style={{ width: `${Math.round(progress * 100)}%` }} />}
			<span>{holdMs > 0 && progress > 0 ? 'Hold…' : label}</span>
		</button>
	)
}
