import React from 'react'

/* ============================================================================
   HARDWARE SILKSCREEN PROTOCOL LOGOS
   Flat, high-contrast monochrome/etched marks — like chassis silkscreening on
   pro broadcast & lighting consoles (zero glowing web stickers).
   ============================================================================ */

export const ArtNetLogo: React.FC<{ height?: number }> = ({ height = 20 }) => (
	<span className="protocol-badge" title="Art-Net™ Designed by and Copyright Artistic Licence Engineering Ltd.">
		<svg height={height} viewBox="0 0 98 24" fill="none" role="img" aria-label="Art-Net 4">
			<rect x="0.5" y="0.5" width="97" height="23" rx="1.5" fill="var(--surface-2)" stroke="var(--border-strong)" />
			<path d="M8 12H16M12 8V16" stroke="var(--lumos-cyan)" strokeWidth="1.6" />
			<rect x="6.5" y="6.5" width="11" height="11" stroke="var(--fg-muted)" strokeWidth="1" />
			<text x="23" y="15.8" fill="var(--fg)" fontFamily="system-ui, -apple-system, sans-serif" fontWeight="800" fontSize="11.5" letterSpacing="-0.02em">
				Art-Net
			</text>
			<text x="67" y="11" fill="var(--fg-muted)" fontFamily="system-ui, sans-serif" fontWeight="700" fontSize="5.5">
				TM
			</text>
			<rect x="78" y="4.5" width="15" height="15" rx="1" fill="var(--surface-raised)" />
			<text x="85.5" y="15.2" textAnchor="middle" fill="var(--lumos-cyan)" fontFamily="ui-monospace, monospace" fontWeight="800" fontSize="9.5">
				4
			</text>
		</svg>
	</span>
)

export const SacnLogo: React.FC<{ height?: number }> = ({ height = 20 }) => (
	<span className="protocol-badge" title="sACN — ANSI E1.31 Streaming ACN (ESTA Standard)">
		<svg height={height} viewBox="0 0 102 24" fill="none" role="img" aria-label="sACN E1.31">
			<rect x="0.5" y="0.5" width="101" height="23" rx="1.5" fill="var(--surface-2)" stroke="var(--border-strong)" />
			<circle cx="9.5" cy="12" r="2" fill="var(--on-track)" />
			<path d="M13 8.8A4.6 4.6 0 0 1 13 15.2" stroke="var(--on-track)" strokeWidth="1.4" />
			<path d="M15.8 6.5A7.8 7.8 0 0 1 15.8 17.5" stroke="var(--fg-muted)" strokeWidth="1.2" />
			<text x="22" y="15.8" fill="var(--fg)" fontFamily="system-ui, -apple-system, sans-serif" fontWeight="800" fontSize="11.5">
				sACN
			</text>
			<rect x="59" y="4.5" width="38" height="15" rx="1" fill="var(--surface-raised)" />
			<text x="78" y="15" textAnchor="middle" fill="var(--fg)" fontFamily="ui-monospace, monospace" fontWeight="700" fontSize="8.5">
				E1.31
			</text>
		</svg>
	</span>
)

/**
 * Bitfocus Companion mark following Bitfocus press guidelines:
 * Warm Gray 50 (#F5F0F1) on Warm Gray 950 (#1A1718).
 */
export const CompanionLogo: React.FC<{ height?: number }> = ({ height = 20 }) => (
	<span className="protocol-badge" title="Bitfocus Companion — Official Bidirectional Integration">
		<svg height={height} viewBox="0 0 124 24" fill="none" role="img" aria-label="Bitfocus Companion">
			<rect x="0.5" y="0.5" width="123" height="23" rx="1.5" fill="#1A1718" stroke="#3F3A3C" />
			{[0, 1, 2].map((r) =>
				[0, 1, 2].map((c) => (
					<rect
						key={`${r}-${c}`}
						x={6 + c * 4.4}
						y={5.4 + r * 4.4}
						width="3.2"
						height="3.2"
						rx="0.5"
						fill={r === 1 && c === 1 ? '#D97706' : '#F5F0F1'}
					/>
				)),
			)}
			<text x="24" y="10.8" fill="#F5F0F1" fillOpacity="0.65" fontFamily="system-ui, sans-serif" fontWeight="700" fontSize="6" letterSpacing="0.14em">
				BITFOCUS
			</text>
			<text x="24" y="18.6" fill="#F5F0F1" fontFamily="system-ui, sans-serif" fontWeight="800" fontSize="9.8" letterSpacing="0.06em">
				COMPANION
			</text>
		</svg>
	</span>
)

export const OscLogo: React.FC<{ height?: number }> = ({ height = 20 }) => (
	<span className="protocol-badge" title="Open Sound Control (OSC)">
		<svg height={height} viewBox="0 0 70 24" fill="none" role="img" aria-label="OSC">
			<rect x="0.5" y="0.5" width="69" height="23" rx="1.5" fill="var(--surface-2)" stroke="var(--border-strong)" />
			<path d="M6 12H10L12.5 7.5L15.5 16.5L18 10.5L20 12H23" stroke="var(--fg)" strokeWidth="1.5" />
			<text x="28" y="15.5" fill="var(--fg)" fontFamily="ui-monospace, monospace" fontWeight="800" fontSize="11" letterSpacing="0.08em">
				OSC
			</text>
		</svg>
	</span>
)

export const MidiLogo: React.FC<{ height?: number }> = ({ height = 20 }) => (
	<span className="protocol-badge" title="MIDI / MIDI Show Control (MSC)">
		<svg height={height} viewBox="0 0 82 24" fill="none" role="img" aria-label="MIDI MSC">
			<rect x="0.5" y="0.5" width="81" height="23" rx="1.5" fill="var(--surface-2)" stroke="var(--border-strong)" />
			<circle cx="12.5" cy="12" r="6" stroke="var(--fg-muted)" strokeWidth="1.2" />
			<circle cx="9.6" cy="11.5" r="0.9" fill="var(--fg)" />
			<circle cx="11" cy="9.4" r="0.9" fill="var(--fg)" />
			<circle cx="12.5" cy="8.8" r="0.9" fill="var(--fg)" />
			<circle cx="14" cy="9.4" r="0.9" fill="var(--fg)" />
			<circle cx="15.4" cy="11.5" r="0.9" fill="var(--fg)" />
			<text x="23" y="15.5" fill="var(--fg)" fontFamily="ui-monospace, monospace" fontWeight="800" fontSize="10.5">
				MIDI/MSC
			</text>
		</svg>
	</span>
)

/* ============================================================================
   CRISP TECHNICAL GLYPHS (Zero Emojis, Zero Cartoon Shapes)
   ============================================================================ */

export const RaceFlagGlyph: React.FC<{ tone: string; size?: number }> = ({ tone, size = 14 }) => {
	switch (tone) {
		case 'on_track':
			return (
				<svg width={size} height={size} viewBox="0 0 16 16" fill="none" aria-hidden="true">
					<path d="M3 2V14" stroke="currentColor" strokeWidth="1.8" />
					<path d="M4 2.5L13.5 6L4 9.8V2.5Z" fill="currentColor" />
				</svg>
			)
		case 'near_end':
			return (
				<svg width={size} height={size} viewBox="0 0 16 16" fill="none" aria-hidden="true">
					<path d="M8 2L14.5 13.5H1.5L8 2Z" stroke="currentColor" strokeWidth="1.6" />
					<path d="M8 6.5V9.5M8 11.2V12" stroke="currentColor" strokeWidth="1.6" />
				</svg>
			)
		case 'wrap':
			return (
				<svg width={size} height={size} viewBox="0 0 16 16" fill="none" aria-hidden="true">
					<rect x="2" y="3" width="12" height="10" stroke="currentColor" strokeWidth="1.4" />
					<rect x="2.5" y="3.5" width="3.5" height="3" fill="currentColor" />
					<rect x="9.5" y="3.5" width="3.5" height="3" fill="currentColor" />
					<rect x="6" y="6.5" width="3.5" height="3" fill="currentColor" />
					<rect x="2.5" y="9.5" width="3.5" height="3" fill="currentColor" />
					<rect x="9.5" y="9.5" width="3.5" height="3" fill="currentColor" />
				</svg>
			)
		case 'overtime':
			return (
				<svg width={size} height={size} viewBox="0 0 16 16" fill="none" aria-hidden="true">
					<rect x="2" y="2" width="12" height="12" stroke="currentColor" strokeWidth="1.6" />
					<path d="M5 5L11 11M11 5L5 11" stroke="currentColor" strokeWidth="1.8" />
				</svg>
			)
		case 'rehearsal':
			return (
				<svg width={size} height={size} viewBox="0 0 16 16" fill="none" aria-hidden="true">
					<polygon points="8,1.5 14.5,8 8,14.5 1.5,8" stroke="currentColor" strokeWidth="1.6" />
					<circle cx="8" cy="8" r="2" fill="currentColor" />
				</svg>
			)
		default:
			return (
				<svg width={size} height={size} viewBox="0 0 16 16" fill="none" aria-hidden="true">
					<rect x="3.5" y="3" width="3" height="10" fill="currentColor" />
					<rect x="9.5" y="3" width="3" height="10" fill="currentColor" />
				</svg>
			)
	}
}

export const NavGlyph: React.FC<{
	kind: 'rundown' | 'inputs' | 'outputs' | 'diagnostics' | 'settings'
	size?: number
}> = ({ kind, size = 16 }) => {
	switch (kind) {
		case 'rundown':
			return (
				<svg width={size} height={size} viewBox="0 0 18 18" fill="none" aria-hidden="true">
					<rect x="2" y="2.5" width="3.5" height="13" fill="currentColor" />
					<rect x="7.5" y="2.5" width="8.5" height="3" stroke="currentColor" strokeWidth="1.4" />
					<rect x="7.5" y="7.5" width="8.5" height="3" stroke="currentColor" strokeWidth="1.4" />
					<rect x="7.5" y="12.5" width="6" height="3" stroke="currentColor" strokeWidth="1.4" />
				</svg>
			)
		case 'inputs':
			return (
				<svg width={size} height={size} viewBox="0 0 18 18" fill="none" aria-hidden="true">
					<path d="M2.5 9H12M12 9L8.8 5.8M12 9L8.8 12.2" stroke="currentColor" strokeWidth="1.6" />
					<path d="M15 3V15" stroke="currentColor" strokeWidth="1.8" />
				</svg>
			)
		case 'outputs':
			return (
				<svg width={size} height={size} viewBox="0 0 18 18" fill="none" aria-hidden="true">
					<path d="M10 2L4 10H9L8 16L14 8H9L10 2Z" stroke="currentColor" strokeWidth="1.5" strokeLinejoin="miter" />
				</svg>
			)
		case 'diagnostics':
			return (
				<svg width={size} height={size} viewBox="0 0 18 18" fill="none" aria-hidden="true">
					<rect x="2" y="3" width="14" height="12" stroke="currentColor" strokeWidth="1.4" />
					<path d="M4 9H6.8L8.2 5.8L10 12.2L11.5 9H14" stroke="currentColor" strokeWidth="1.5" />
				</svg>
			)
		case 'settings':
			return (
				<svg width={size} height={size} viewBox="0 0 18 18" fill="none" aria-hidden="true">
					<path d="M3 5H15M3 9H15M3 13H15" stroke="currentColor" strokeWidth="1.4" />
					<rect x="5" y="3.5" width="2.5" height="3" fill="currentColor" />
					<rect x="10.5" y="7.5" width="2.5" height="3" fill="currentColor" />
					<rect x="6.5" y="11.5" width="2.5" height="3" fill="currentColor" />
				</svg>
			)
	}
}
