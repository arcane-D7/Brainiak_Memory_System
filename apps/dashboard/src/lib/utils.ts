import { clsx, type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";

/** shadcn convention (S92-001): merge conditional classes with tailwind-merge. */
export function cn(...inputs: ClassValue[]) {
	return twMerge(clsx(inputs));
}
