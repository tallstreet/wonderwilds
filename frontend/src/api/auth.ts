import { isRecord } from '../types.ts';

export type SessionBootstrap =
  | {
      status: 'authenticated';
      provider: 'workos' | 'anonymous';
      profileId: string;
      csrf: string;
      voiceInput: boolean;
      characterGeneration: boolean;
      loginUrl?: string;
    }
  | {
      status: 'login-required';
      loginUrl: string;
    };

export const LEARNER_AGES = [4, 5, 6, 7, 8, 9, 10, 11, 12] as const;

export function ageLabel(age: number): string {
  if (age <= 4) return '4 or younger';
  if (age >= 12) return '12 or older';
  return `${age} years`;
}

export function validLearnerAge(value: number): boolean {
  return Number.isInteger(value) && value >= 4 && value <= 12;
}

export function buildAuthUrl(loginUrl: string, mode: 'sign-in' | 'sign-up', age?: number): string {
  const base = safeLoginPath(loginUrl);
  const params = new URLSearchParams({ screen_hint: mode });
  if (mode === 'sign-up') {
    if (age === undefined || !validLearnerAge(age)) {
      throw new Error('Choose a player age between 4 and 12');
    }
    params.set('age', String(age));
  }
  const sep = base.includes('?') ? '&' : '?';
  return `${base}${sep}${params.toString()}`;
}

function safeLoginPath(value: unknown): string {
  if (typeof value === 'string' && value.startsWith('/api/v1/auth/')) {
    return value;
  }
  return '/api/v1/auth/login';
}

function parseAuthenticatedSession(
  body: Record<string, unknown>,
): Extract<SessionBootstrap, { status: 'authenticated' }> | null {
  if (
    body.authenticated === true &&
    typeof body.profileId === 'string' &&
    typeof body.csrf === 'string'
  ) {
    const provider = body.provider === 'anonymous' ? 'anonymous' : 'workos';
    const base: Extract<SessionBootstrap, { status: 'authenticated' }> = {
      status: 'authenticated',
      provider,
      profileId: body.profileId,
      csrf: body.csrf,
      voiceInput: false,
      characterGeneration: false,
    };
    if (provider === 'anonymous' && body.workosEnabled === true) {
      base.loginUrl = safeLoginPath(body.loginUrl);
    }
    return base;
  }
  return null;
}

export async function fetchSessionBootstrap(
  fetcher: typeof fetch = (...args) => fetch(...args),
): Promise<SessionBootstrap> {
  const authResponse = await fetcher('/api/v1/auth/session', {
    credentials: 'same-origin',
    redirect: 'error',
    headers: { Accept: 'application/json' },
    signal: AbortSignal.timeout(10000),
  });
  if (!authResponse.ok) throw new Error('Session unavailable');
  const body: unknown = await authResponse.json();
  if (!isRecord(body)) throw new Error('Invalid session');
  const authenticated = parseAuthenticatedSession(body);
  if (authenticated) return authenticated;
  if (body.authenticated === false && body.workosEnabled === true) {
    return {
      status: 'login-required',
      loginUrl: safeLoginPath(body.loginUrl),
    };
  }
  throw new Error('Sign-in unavailable');
}

export async function startAnonymousSession(
  age?: number,
  fetcher: typeof fetch = (...args) => fetch(...args),
): Promise<Extract<SessionBootstrap, { status: 'authenticated' }>> {
  if (age !== undefined && !validLearnerAge(age)) {
    throw new Error('Choose a player age between 4 and 12');
  }
  const headers: Record<string, string> = { Accept: 'application/json' };
  const init: RequestInit = {
    method: 'POST',
    credentials: 'same-origin',
    redirect: 'error',
    headers,
    signal: AbortSignal.timeout(10000),
  };
  if (age !== undefined) {
    headers['Content-Type'] = 'application/json';
    init.body = JSON.stringify({ age });
  }
  const response = await fetcher('/api/v1/auth/anonymous', init);
  if (!response.ok) throw new Error('Anonymous session unavailable');
  const body: unknown = await response.json();
  if (!isRecord(body)) throw new Error('Invalid session');
  const authenticated = parseAuthenticatedSession(body);
  if (!authenticated) throw new Error('Invalid session');
  return authenticated;
}

export interface ChildProfile {
  id: string;
  displayName?: string;
  learnerAge?: number;
  adopted: boolean;
}

export interface ProfileDirectory {
  defaultProfileId: string;
  profiles: ChildProfile[];
  maxProfiles: number;
}

export const ACTIVE_PROFILE_STORAGE_KEY = 'wonderwilds.active_profile.v1';

export function childDisplayLabel(profile: ChildProfile, index: number): string {
  const trimmed = profile.displayName?.trim();
  return trimmed && trimmed.length > 0 ? trimmed : `Player ${index + 1}`;
}

export function resolveActiveProfileId(
  requested: string | null,
  stored: string | null,
  defaultProfileId: string,
  profiles: ChildProfile[],
): string {
  const validIds = new Set(profiles.map((p) => p.id));
  if (requested && validIds.has(requested)) return requested;
  if (stored && validIds.has(stored)) return stored;
  return defaultProfileId;
}

function parseChildProfile(raw: unknown): ChildProfile | null {
  if (!raw || typeof raw !== 'object') return null;
  const record = raw as Record<string, unknown>;
  if (typeof record.id !== 'string' || record.id.length !== 36) return null;
  const displayName =
    typeof record.displayName === 'string' && record.displayName.trim().length > 0
      ? record.displayName.trim()
      : undefined;
  const learnerAge =
    typeof record.learnerAge === 'number' && validLearnerAge(record.learnerAge)
      ? record.learnerAge
      : undefined;
  return {
    id: record.id,
    displayName,
    learnerAge,
    adopted: Boolean(record.adopted),
  };
}

export async function fetchChildProfiles(
  fetcher: typeof fetch = (...args) => fetch(...args),
): Promise<ProfileDirectory> {
  const response = await fetcher('/api/v1/auth/profiles', {
    credentials: 'same-origin',
    cache: 'no-store',
    headers: { Accept: 'application/json' },
    signal: AbortSignal.timeout(10000),
  });
  if (!response.ok) {
    throw new Error(`Could not load player profiles (${response.status})`);
  }
  const body = (await response.json()) as Record<string, unknown>;
  const profiles = Array.isArray(body.profiles)
    ? body.profiles.map(parseChildProfile).filter((p): p is ChildProfile => p !== null)
    : [];
  const defaultProfileId =
    typeof body.defaultProfileId === 'string' && body.defaultProfileId.length === 36
      ? body.defaultProfileId
      : (profiles[0]?.id ?? '');
  const maxProfiles =
    typeof body.maxProfiles === 'number' && Number.isInteger(body.maxProfiles)
      ? body.maxProfiles
      : 12;
  return { defaultProfileId, profiles, maxProfiles };
}

export async function createChildProfile(
  csrf: string,
  displayName: string,
  age: number,
  fetcher: typeof fetch = (...args) => fetch(...args),
): Promise<{ profile: ChildProfile; profiles: ChildProfile[] }> {
  const cleanName = displayName.trim();
  if (!cleanName || cleanName.length > 40) {
    throw new Error('Enter a name between 1 and 40 characters');
  }
  if (!validLearnerAge(age)) {
    throw new Error('Choose a player age between 4 and 12');
  }
  const response = await fetcher('/api/v1/auth/profiles', {
    method: 'POST',
    credentials: 'same-origin',
    redirect: 'error',
    headers: {
      Accept: 'application/json',
      'Content-Type': 'application/json',
      'X-CSRF-Token': csrf,
    },
    body: JSON.stringify({ displayName: cleanName, age }),
    signal: AbortSignal.timeout(10000),
  });
  if (!response.ok) {
    throw new Error(`Could not add player (${response.status})`);
  }
  const body = (await response.json()) as Record<string, unknown>;
  const profile = parseChildProfile(body.profile);
  if (!profile) {
    throw new Error('Invalid player profile response');
  }
  const profiles = Array.isArray(body.profiles)
    ? body.profiles.map(parseChildProfile).filter((p): p is ChildProfile => p !== null)
    : [profile];
  return { profile, profiles };
}

export async function renameChildProfile(
  csrf: string,
  profileId: string,
  displayName: string,
  fetcher: typeof fetch = (...args) => fetch(...args),
): Promise<ChildProfile[]> {
  const cleanName = displayName.trim();
  if (!cleanName || cleanName.length > 40) {
    throw new Error('Enter a name between 1 and 40 characters');
  }
  const response = await fetcher(`/api/v1/auth/profiles/${encodeURIComponent(profileId)}`, {
    method: 'PATCH',
    credentials: 'same-origin',
    redirect: 'error',
    headers: {
      Accept: 'application/json',
      'Content-Type': 'application/json',
      'X-CSRF-Token': csrf,
    },
    body: JSON.stringify({ displayName: cleanName }),
    signal: AbortSignal.timeout(10000),
  });
  if (!response.ok) {
    throw new Error(`Could not rename player (${response.status})`);
  }
  const body = (await response.json()) as Record<string, unknown>;
  return Array.isArray(body.profiles)
    ? body.profiles.map(parseChildProfile).filter((p): p is ChildProfile => p !== null)
    : [];
}

export async function logoutSession(
  csrf: string,
  fetcher: typeof fetch = (...args) => fetch(...args),
): Promise<void> {
  const response = await fetcher('/api/v1/auth/logout', {
    method: 'POST',
    credentials: 'same-origin',
    redirect: 'error',
    headers: {
      Accept: 'application/json',
      'X-CSRF-Token': csrf,
    },
    signal: AbortSignal.timeout(10000),
  });
  if (!response.ok) throw new Error('Could not sign out');
}
