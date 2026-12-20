/**
 * Real-time co-editing, bridged to the app's single source of truth.
 *
 * The editor already funnels every write through `updateCode`, and the backend
 * speaks the stock y-sync protocol, so this module's whole job is to keep one
 * `Y.Text` and `inputState.code` agreeing with each other without the two
 * chasing their own tails.
 *
 * Two rules make that safe:
 *
 *  - Local text is written into the CRDT as the *narrowest* edit that explains
 *    it (see `diffText`), never as replace-the-document. Two people typing in
 *    different places then touch disjoint ranges and Yjs merges them.
 *  - Every write this module makes to the document is tagged with a local
 *    origin, and the observer ignores its own origin. A remote change calls
 *    `updateCode`, which eventually re-enters the local watcher, where the diff
 *    against the CRDT is empty and the cycle stops.
 *
 * The CRDT is deliberately *not* the source of truth for the app: it is a peer
 * that `updateCode` is applied from, so every existing consumer of state —
 * validation, the URL hash, History, the canvas — keeps working untouched.
 */

import { updateCode, validatedState } from '$/util/state.svelte';
import { generateSlug } from 'random-word-slugs';
import { WebsocketProvider } from 'y-websocket';
import * as Y from 'yjs';
import { diffText } from './patch';
import { collabSocketBase, hasBackend } from './server';

/** Query parameter carrying the room, so a shared link joins the session. */
export const ROOM_PARAM = 'room';

/** Name of the shared text inside the document. Must match across clients. */
const TEXT_KEY = 'code';

/** Marks document writes as ours, so the observer can skip them. */
const LOCAL_ORIGIN = Symbol('local');

export type CollabStatus = 'off' | 'connecting' | 'connected' | 'disconnected';

export interface Peer {
  clientId: number;
  color: string;
  name: string;
}

/**
 * Distinguishable at a glance and readable on both the light and dark canvas.
 */
const PEER_COLORS = [
  '#2563eb',
  '#db2777',
  '#16a34a',
  '#ea580c',
  '#7c3aed',
  '#0891b2',
  '#ca8a04',
  '#dc2626'
] as const;

let status = $state<CollabStatus>('off');
let roomId = $state<string | undefined>();
let peers = $state.raw<Peer[]>([]);
let selfName = $state('');

let doc: Y.Doc | undefined;
let provider: WebsocketProvider | undefined;
let text: Y.Text | undefined;
/** Tears down the `$effect` watching local state; see `watchLocal`. */
let stopWatching: (() => void) | undefined;

/** Pushes local text into the CRDT as a minimal edit. */
const pushLocal = (next: string) => {
  if (!doc || !text) {
    return;
  }
  const current = text.toString();
  const { index, insert, remove } = diffText(current, next);
  if (remove === 0 && insert === '') {
    return;
  }
  doc.transact(() => {
    if (remove > 0) {
      text?.delete(index, remove);
    }
    if (insert !== '') {
      text?.insert(index, insert);
    }
  }, LOCAL_ORIGIN);
};

/**
 * Starts mirroring local edits into the document.
 *
 * Deliberately started only *after* the first sync: joining an existing room
 * has to adopt that room's diagram first, and a watcher running beforehand
 * would push the joiner's own untouched scratch diagram into the room and
 * overwrite what everyone else is looking at.
 */
const watchLocal = () => {
  stopWatching?.();
  stopWatching = $effect.root(() => {
    $effect(() => {
      pushLocal(validatedState.current.code);
    });
  });
};

const readPeers = () => {
  if (!provider) {
    peers = [];
    return;
  }
  const states = provider.awareness.getStates();
  const self = provider.awareness.clientID;
  const found: Peer[] = [];
  for (const [clientId, state] of states) {
    if (clientId === self) {
      continue;
    }
    const user = (state as { user?: { color?: string; name?: string } }).user;
    found.push({
      clientId,
      color: user?.color ?? PEER_COLORS[clientId % PEER_COLORS.length],
      name: user?.name ?? 'Guest'
    });
  }
  peers = found;
};

/** Reflects the room in the URL without disturbing the state hash. */
const writeRoomToUrl = (room: string | undefined) => {
  const url = new URL(globalThis.location.href);
  if (room === undefined) {
    url.searchParams.delete(ROOM_PARAM);
  } else {
    url.searchParams.set(ROOM_PARAM, room);
  }
  globalThis.history.replaceState(globalThis.history.state, '', url);
};

/**
 * The room in the current URL, if a shared link was opened.
 *
 * Read once, at startup, to decide which room to join — deliberately not
 * reactive, so `SvelteURLSearchParams` would be the wrong tool: the room is
 * owned by this module and written back to the URL by `writeRoomToUrl`, and
 * re-reading it on every URL change would fight that.
 */
export const roomFromUrl = (): string | undefined =>
  // eslint-disable-next-line svelte/prefer-svelte-reactivity
  new URLSearchParams(globalThis.location.search).get(ROOM_PARAM) ?? undefined;

/** A room name that is pronounceable, so it can be read out loud to someone. */
const newRoomId = (): string => generateSlug(3, { format: 'kebab' });

/**
 * Joins a room, creating it if it does not exist.
 *
 * Resolves once the first sync completes, so a caller can tell the difference
 * between "connected" and "still negotiating".
 */
export const join = async (room: string = newRoomId()): Promise<void> => {
  if (roomId === room && status !== 'disconnected') {
    return;
  }
  leave({ keepUrl: true });

  if (!(await hasBackend())) {
    status = 'off';
    return;
  }

  status = 'connecting';
  roomId = room;
  writeRoomToUrl(room);

  doc = new Y.Doc();
  text = doc.getText(TEXT_KEY);
  provider = new WebsocketProvider(collabSocketBase(), room, doc, { connect: true });

  selfName = generateSlug(2, { format: 'title' });
  provider.awareness.setLocalStateField('user', {
    color: PEER_COLORS[provider.awareness.clientID % PEER_COLORS.length],
    name: selfName
  });
  provider.awareness.on('change', readPeers);
  readPeers();

  provider.on('status', (event: { status: string }) => {
    // Keep `connecting` until the first sync lands; a socket that is open but
    // has not exchanged documents yet is not something to call connected.
    if (event.status === 'disconnected') {
      status = 'disconnected';
    }
  });

  // Remote edits reach the app the same way a user's would.
  text.observe((_event, transaction) => {
    if (transaction.origin === LOCAL_ORIGIN) {
      return;
    }
    const incoming = text?.toString() ?? '';
    if (incoming !== validatedState.current.code) {
      updateCode(incoming, { updateDiagram: true });
    }
  });

  await new Promise<void>((resolve) => {
    const settle = (isSynced: boolean) => {
      if (!isSynced) {
        return;
      }
      provider?.off('sync', settle);
      // An empty room adopts the diagram of whoever opened it; a room with
      // content wins, because the joiner is coming to look at that content.
      if ((text?.length ?? 0) === 0) {
        pushLocal(validatedState.current.code);
      } else {
        updateCode(text?.toString() ?? '', { updateDiagram: true });
      }
      status = 'connected';
      watchLocal();
      resolve();
    };
    provider?.on('sync', settle);
  });
};

/** Leaves the room and stops mirroring. */
export const leave = ({ keepUrl = false }: { keepUrl?: boolean } = {}): void => {
  stopWatching?.();
  stopWatching = undefined;
  provider?.awareness.off('change', readPeers);
  provider?.destroy();
  provider = undefined;
  doc?.destroy();
  doc = undefined;
  text = undefined;
  peers = [];
  status = 'off';
  roomId = undefined;
  if (!keepUrl) {
    writeRoomToUrl(undefined);
  }
};

/** A link that drops someone straight into this session with this diagram. */
export const sessionLink = (): string => globalThis.location.href;

/**
 * Rejoins the room named in the URL, if any. Called once at startup so a
 * shared link works on open rather than needing the button pressed.
 */
export const joinFromUrl = async (): Promise<void> => {
  const room = roomFromUrl();
  if (room !== undefined) {
    await join(room);
  }
};

export const collab = {
  get isLive() {
    return status === 'connected';
  },
  get peers() {
    return peers;
  },
  get room() {
    return roomId;
  },
  get selfName() {
    return selfName;
  },
  get status() {
    return status;
  }
};
