/**
 * Locating the backend, and deciding whether there is one at all.
 *
 * The same build is deployed two ways: as a static site (GitHub Pages), where
 * no server exists and co-editing cannot work, and behind the Rust server,
 * where it can. Rather than ship two builds or make the operator remember a
 * flag, the app asks: it probes the health endpoint once and enables the
 * server-backed features only if something answers. A static deployment then
 * degrades to exactly what it is today instead of offering a Share button that
 * fails when pressed.
 */

import { env } from '$/util/env';

/** Trailing slashes would double up when joined with a path. */
const base = env.serverUrl.replace(/\/+$/, '');

/** Absolute URL for a REST endpoint, e.g. `/api/diagrams`. */
export const apiUrl = (path: string): string =>
  `${base}${path.startsWith('/') ? path : `/${path}`}`;

/**
 * WebSocket origin for the collab endpoint.
 *
 * `y-websocket` appends `/<room>` itself, so this stops at `/collab`.
 */
export const collabSocketBase = (): string => {
  const origin = base === '' ? globalThis.location.origin : base;
  return `${origin.replace(/^http/, 'ws')}/collab`;
};

let probe: Promise<boolean> | undefined;

/**
 * Whether a backend is reachable. Probed once per page load and cached —
 * including a negative result, so a static deployment does not re-request the
 * endpoint every time a component asks.
 */
export const hasBackend = (): Promise<boolean> => {
  probe ??= (async () => {
    try {
      const response = await fetch(apiUrl('/api/health'), {
        headers: { accept: 'application/json' },
        signal: AbortSignal.timeout(4000)
      });
      return response.ok;
    } catch {
      return false;
    }
  })();
  return probe;
};
