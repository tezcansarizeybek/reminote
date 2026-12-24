export type Mounted = { stop: () => void; refresh?: () => void; searchPlaceholder?: string };
export type Route = (host: HTMLElement, ctx: { query: () => string; args: string[] }) => Mounted;

/** Module screens by their hash path (#/fridge …). Filled in by each module file. */
export const routes: Record<string, Route> = {};
