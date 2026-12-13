export const MEADOW_ROOM = 'meadow';

export interface RemoteExplorer {
  profileId: string;
  name: string;
  x: number;
  y: number;
  targetX: number;
  targetY: number;
  facing: string;
}

export type ServerPresenceMessage =
  | {
      type: 'snapshot';
      room: string;
      selfProfileId: string;
      explorers: RemoteExplorer[];
    }
  | {
      type: 'joined';
      room: string;
      explorer: RemoteExplorer;
    }
  | {
      type: 'moved';
      room: string;
      explorer: RemoteExplorer;
    }
  | {
      type: 'left';
      room: string;
      profileId: string;
      name: string;
    }
  | {
      type: 'pong';
    };

export interface PresenceSocketLike {
  readonly readyState: number;
  send(data: string): void;
  close(code?: number, reason?: string): void;
  addEventListener(type: string, listener: (event: unknown) => void): void;
  removeEventListener(type: string, listener: (event: unknown) => void): void;
}

export interface MeadowPresenceOptions {
  profileId: string;
  room?: string;
  getPosition?: () => { x: number; y: number } | null;
  onSnapshot: (explorers: RemoteExplorer[]) => void;
  onJoined: (explorer: RemoteExplorer) => void;
  onMoved: (explorer: RemoteExplorer) => void;
  onLeft: (profileId: string, name: string) => void;
  createSocket?: (url: string) => PresenceSocketLike;
  baseUrl?: string;
  reconnectBaseMs?: number;
  pingIntervalMs?: number;
}

const SOCKET_OPEN = 1;
const MAX_RECONNECT_MS = 4000;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null;
}

function parseExplorer(raw: unknown): RemoteExplorer | null {
  if (!isRecord(raw)) return null;
  if (
    typeof raw.profileId !== 'string' ||
    raw.profileId.length === 0 ||
    typeof raw.name !== 'string' ||
    raw.name.trim().length === 0 ||
    typeof raw.x !== 'number' ||
    !Number.isFinite(raw.x) ||
    typeof raw.y !== 'number' ||
    !Number.isFinite(raw.y) ||
    typeof raw.targetX !== 'number' ||
    !Number.isFinite(raw.targetX) ||
    typeof raw.targetY !== 'number' ||
    !Number.isFinite(raw.targetY)
  ) {
    return null;
  }
  const facing =
    raw.facing === 'up' || raw.facing === 'down' || raw.facing === 'left' || raw.facing === 'right'
      ? raw.facing
      : 'down';
  return {
    profileId: raw.profileId,
    name: raw.name.trim(),
    x: raw.x,
    y: raw.y,
    targetX: raw.targetX,
    targetY: raw.targetY,
    facing,
  };
}

export function parseServerPresenceMessage(raw: string): ServerPresenceMessage | null {
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return null;
  }
  if (!isRecord(parsed) || typeof parsed.type !== 'string') return null;
  switch (parsed.type) {
    case 'snapshot': {
      if (
        typeof parsed.room !== 'string' ||
        typeof parsed.selfProfileId !== 'string' ||
        !Array.isArray(parsed.explorers)
      ) {
        return null;
      }
      const explorers = parsed.explorers
        .map(parseExplorer)
        .filter((item): item is RemoteExplorer => item !== null);
      return {
        type: 'snapshot',
        room: parsed.room,
        selfProfileId: parsed.selfProfileId,
        explorers,
      };
    }
    case 'joined': {
      const explorer = parseExplorer(parsed.explorer);
      if (typeof parsed.room !== 'string' || !explorer) return null;
      return { type: 'joined', room: parsed.room, explorer };
    }
    case 'moved': {
      const explorer = parseExplorer(parsed.explorer);
      if (typeof parsed.room !== 'string' || !explorer) return null;
      return { type: 'moved', room: parsed.room, explorer };
    }
    case 'left': {
      if (
        typeof parsed.room !== 'string' ||
        typeof parsed.profileId !== 'string' ||
        typeof parsed.name !== 'string'
      ) {
        return null;
      }
      return {
        type: 'left',
        room: parsed.room,
        profileId: parsed.profileId,
        name: parsed.name,
      };
    }
    case 'pong':
      return { type: 'pong' };
    default:
      return null;
  }
}

export function buildPresenceUrl(
  profileId: string,
  room: string,
  position: { x: number; y: number } | null,
  baseUrl?: string,
): string {
  const origin =
    baseUrl ??
    (typeof window !== 'undefined'
      ? `${window.location.protocol === 'https:' ? 'wss:' : 'ws:'}//${window.location.host}`
      : 'ws://127.0.0.1:5173');
  const params = new URLSearchParams({ profileId, room });
  if (position && Number.isFinite(position.x) && Number.isFinite(position.y)) {
    params.set('x', String(Math.round(position.x)));
    params.set('y', String(Math.round(position.y)));
  }
  return `${origin.replace(/\/$/, '')}/api/v1/club/presence?${params.toString()}`;
}

export class MeadowPresenceClient {
  private readonly room: string;
  private readonly reconnectBaseMs: number;
  private readonly pingIntervalMs: number;
  private readonly createSocket: (url: string) => PresenceSocketLike;
  private socket: PresenceSocketLike | null = null;
  private reconnectTimer: ReturnType<typeof setTimeout> | null = null;
  private pingTimer: ReturnType<typeof setInterval> | null = null;
  private reconnectAttempts = 0;
  private active = false;

  constructor(private readonly options: MeadowPresenceOptions) {
    this.room = options.room ?? MEADOW_ROOM;
    this.reconnectBaseMs = options.reconnectBaseMs ?? 500;
    this.pingIntervalMs = options.pingIntervalMs ?? 25_000;
    this.createSocket =
      options.createSocket ??
      ((url: string) => new WebSocket(url) as unknown as PresenceSocketLike);
  }

  get connected(): boolean {
    return this.active;
  }

  connect(): void {
    if (this.active) return;
    this.active = true;
    this.reconnectAttempts = 0;
    this.openSocket();
  }

  sendMove(move: { x: number; y: number; targetX: number; targetY: number; facing: string }): void {
    if (!this.socket || this.socket.readyState !== SOCKET_OPEN) return;
    if (![move.x, move.y, move.targetX, move.targetY].every((value) => Number.isFinite(value))) {
      return;
    }
    this.socket.send(
      JSON.stringify({
        type: 'move',
        x: Math.round(move.x * 10) / 10,
        y: Math.round(move.y * 10) / 10,
        targetX: Math.round(move.targetX * 10) / 10,
        targetY: Math.round(move.targetY * 10) / 10,
        facing: move.facing,
      }),
    );
  }

  disconnect(sendLeave = true): void {
    this.active = false;
    this.clearTimers();
    const socket = this.socket;
    this.socket = null;
    if (!socket) return;
    if (sendLeave && socket.readyState === SOCKET_OPEN) {
      try {
        socket.send(JSON.stringify({ type: 'leave' }));
      } catch {
        /* ignore send errors during teardown */
      }
    }
    try {
      socket.close(1000, 'leaving-meadow');
    } catch {
      /* ignore close errors */
    }
  }

  private openSocket(): void {
    if (!this.active) return;
    const position = this.options.getPosition?.() ?? null;
    const url = buildPresenceUrl(this.options.profileId, this.room, position, this.options.baseUrl);
    let socket: PresenceSocketLike;
    try {
      socket = this.createSocket(url);
    } catch {
      this.scheduleReconnect();
      return;
    }
    this.socket = socket;

    const onOpen = () => {
      if (this.socket !== socket) return;
      this.reconnectAttempts = 0;
      this.clearPing();
      this.pingTimer = setInterval(() => {
        if (this.socket === socket && socket.readyState === SOCKET_OPEN) {
          socket.send(JSON.stringify({ type: 'ping' }));
        }
      }, this.pingIntervalMs);
    };

    const onMessage = (event: unknown) => {
      if (this.socket !== socket) return;
      const data = isRecord(event) && typeof event.data === 'string' ? event.data : null;
      if (!data) return;
      const message = parseServerPresenceMessage(data);
      if (!message) return;
      switch (message.type) {
        case 'snapshot':
          this.options.onSnapshot(message.explorers);
          break;
        case 'joined':
          this.options.onJoined(message.explorer);
          break;
        case 'moved':
          this.options.onMoved(message.explorer);
          break;
        case 'left':
          this.options.onLeft(message.profileId, message.name);
          break;
        case 'pong':
          break;
      }
    };

    const onClose = () => {
      socket.removeEventListener('open', onOpen);
      socket.removeEventListener('message', onMessage);
      socket.removeEventListener('close', onClose);
      if (this.socket !== socket) return;
      this.socket = null;
      this.clearPing();
      if (this.active) this.scheduleReconnect();
    };

    socket.addEventListener('open', onOpen);
    socket.addEventListener('message', onMessage);
    socket.addEventListener('close', onClose);
  }

  private scheduleReconnect(): void {
    if (!this.active || this.reconnectTimer !== null) return;
    const delay = Math.min(MAX_RECONNECT_MS, this.reconnectBaseMs * 2 ** this.reconnectAttempts);
    this.reconnectAttempts += 1;
    this.reconnectTimer = setTimeout(() => {
      this.reconnectTimer = null;
      this.openSocket();
    }, delay);
  }

  private clearPing(): void {
    if (this.pingTimer !== null) {
      clearInterval(this.pingTimer);
      this.pingTimer = null;
    }
  }

  private clearTimers(): void {
    this.clearPing();
    if (this.reconnectTimer !== null) {
      clearTimeout(this.reconnectTimer);
      this.reconnectTimer = null;
    }
  }
}
