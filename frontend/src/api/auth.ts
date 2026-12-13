import { isRecord } from '../types.ts';

export type SessionBootstrap =
  | {
      status: 'authenticated';
      provider: 'workos';
      profileId: string;
      csrf: string;
      voiceInput: boolean;
      characterGeneration: boolean;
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
  if (
    body.authenticated === true &&
    typeof body.profileId === 'string' &&
    typeof body.csrf === 'string'
  ) {
    return {
      status: 'authenticated',
      provider: 'workos',
      profileId: body.profileId,
      csrf: body.csrf,
      voiceInput: false,
      characterGeneration: false,
    };
  }
  if (body.authenticated === false && body.workosEnabled === true) {
    return {
      status: 'login-required',
      loginUrl: safeLoginPath(body.loginUrl),
    };
  }
  throw new Error('Sign-in unavailable');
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
