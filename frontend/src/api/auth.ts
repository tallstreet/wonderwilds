import { isRecord } from '../types.ts';

export type SessionBootstrap =
  | {
      status: 'authenticated';
      provider: 'workos' | 'demo';
      profileId: string;
      csrf: string;
      voiceInput: boolean;
      characterGeneration: boolean;
    }
  | {
      status: 'login-required';
      loginUrl: string;
    };

function safeLoginPath(value: unknown): string {
  if (typeof value === 'string' && value.startsWith('/api/v1/auth/')) {
    return value;
  }
  return '/api/v1/auth/login';
}

export async function fetchSessionBootstrap(
  fetcher: typeof fetch = (...args) => fetch(...args),
): Promise<SessionBootstrap> {
  try {
    const authResponse = await fetcher('/api/v1/auth/session', {
      credentials: 'same-origin',
      redirect: 'error',
      headers: { Accept: 'application/json' },
      signal: AbortSignal.timeout(10000),
    });
    if (authResponse.ok) {
      const body: unknown = await authResponse.json();
      if (isRecord(body)) {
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
      }
    }
  } catch {
    // Fall through to local synthetic demo bootstrap when the auth endpoint is not proxied.
  }

  const demoResponse = await fetcher('/__demo/bootstrap', {
    redirect: 'error',
    signal: AbortSignal.timeout(10000),
  });
  if (!demoResponse.ok) throw new Error('Session unavailable');
  const bootstrap: unknown = await demoResponse.json();
  if (
    !isRecord(bootstrap) ||
    typeof bootstrap.profileId !== 'string' ||
    typeof bootstrap.csrf !== 'string'
  ) {
    throw new Error('Invalid session');
  }
  return {
    status: 'authenticated',
    provider: 'demo',
    profileId: bootstrap.profileId,
    csrf: bootstrap.csrf,
    voiceInput: bootstrap.voiceInput === true,
    characterGeneration: bootstrap.characterGeneration === true,
  };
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
