import { useState, useEffect } from "react";

export type Breakpoint = "mobile" | "tablet" | "desktop";

const BP_TABLET = 900;
const BP_MOBILE = 640;

export function useBreakpoint(): Breakpoint {
	const [bp, setBp] = useState<Breakpoint>(() => {
		if (typeof window === "undefined") return "desktop";
		return getBp(window.innerWidth);
	});

	useEffect(() => {
		const onResize = () => setBp(getBp(window.innerWidth));
		window.addEventListener("resize", onResize);
		return () => window.removeEventListener("resize", onResize);
	}, []);

	return bp;
}

function getBp(w: number): Breakpoint {
	if (w < BP_MOBILE) return "mobile";
	if (w < BP_TABLET) return "tablet";
	return "desktop";
}