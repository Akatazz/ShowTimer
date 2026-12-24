import React from 'react'

interface LumosMarkProps {
	size?: number
	compact?: boolean
}

/**
 * Machined silkscreen lockup: LUMOS parent optical torus mark + SHOWTIMER product nameplate
 * with a crisp flat architectural checkered-flag band.
 */
export const LumosMark: React.FC<LumosMarkProps> = ({ size = 22, compact = false }) => (
	<span className="lumos-nameplate" aria-label="Lumos ShowTimer">
		<svg
			width={size}
			height={size}
			viewBox="0 0 36 36"
			fill="none"
			aria-hidden="true"
			className="lumos-mark-svg"
		>
			<ellipse cx="18" cy="10" rx="13" ry="4.2" stroke="var(--lumos-cyan)" strokeWidth="2" />
			<ellipse cx="18" cy="26" rx="13" ry="4.2" stroke="var(--lumos-cyan)" strokeWidth="2" />
			<circle cx="18" cy="18" r="3.4" fill="var(--lumos-cyan)" />
		</svg>
		{!compact && (
			<span className="lumos-nameplate-text">
				<span className="lumos-parent">LUMOS</span>
				<span className="lumos-sep" aria-hidden="true">/</span>
				<span className="lumos-product">SHOWTIMER</span>
				<span className="checker-micro" aria-hidden="true" />
			</span>
		)}
	</span>
)
