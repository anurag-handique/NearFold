/** Whether the person asked the system for less motion. Then nothing waits or types itself. */
export const stillness = (): boolean => window.matchMedia("(prefers-reduced-motion: reduce)").matches;
