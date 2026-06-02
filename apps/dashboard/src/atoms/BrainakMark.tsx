import { memo } from "react";

export const BrainakMark = memo(function BrainakMark() {
	return (
		<svg
			width="22"
			height="22"
			viewBox="0 0 24 24"
			fill="none"
			stroke="currentColor"
			strokeWidth="1.3"
			strokeLinejoin="round"
			strokeLinecap="round"
			style={{ color: "var(--accent)", flexShrink: 0 }}
			role="img"
			aria-label="Brainiak logo"
		>
			<title>Brainiak logo</title>
			<circle cx="12" cy="12" r="9.5" strokeOpacity="0.3" />
			<path d="M12 4.5L18.2 8.25V15.75L12 19.5L5.8 15.75V8.25L12 4.5Z" />
			<line x1="12" y1="7" x2="12" y2="17" strokeOpacity="0.5" />
			<line x1="7.5" y1="9.7" x2="16.5" y2="14.3" strokeOpacity="0.5" />
			<line x1="7.5" y1="14.3" x2="16.5" y2="9.7" strokeOpacity="0.5" />
			<circle cx="12" cy="12" r="1.6" fill="currentColor" stroke="none" />
		</svg>
	);
});
