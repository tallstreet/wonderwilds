# Wonderwilds — frontend

The browser client for **Wonderwilds**, built with strict TypeScript, Phaser 3, Vite, and accessible HTML UI.

## Current milestone

The default experience (`index.html`, routed in `src/main.ts`) is the **Wonderwilds Rescue Club** (`src/club/`), backed by the Rust API (`wonderwilds-api`) and PostgreSQL:

- **20 connected maps across 6 regions**, 10 recruitable companions, and 59 multi-step missions.
- **Adaptive learning activities** (`src/learning/`, `src/mission-learning/`) with hints, worked examples, read-aloud support, and optional voice answers; correctness, progression, and mastery are assessed authoritatively by the backend.
- **Household accounts and child profiles** (`src/api/auth.ts`) via WorkOS AuthKit (or anonymous play), with per-profile progress isolation.

Earlier playable milestones and standalone pages remain available:

- **The Missing Moonlight campaign** (`/?campaign=1`, `src/campaign/`): 8-beacon, 12-companion campaign with shared-device paired play (`src/paired/`).
- **Earlier story world** (`/?adventure=earlier`, `src/story/`): connected story adventure with optional generated scenes and character customization.
- **Activity review playground** (`/activity-review.html`, `src/activity-review/`): standalone learning activity inspector requiring no backend.
- **Character library** (`/characters.html`, `src/character-library.ts`): browseable friend roster and portraits.

Wonderwilds is still an active development build: educator curriculum review, child playtesting, and final content release gates remain open. See the [root README](../README.md) and [implementation status](../docs/IMPLEMENTATION_STATUS.md) for current capabilities, verification evidence, and limitations.

## Run

Requires Node.js 24 for repository tooling (minimum `engines`: Node 20.19+ or 22.12+).

```sh
cd frontend
npm ci
npm run dev
```

For the full Rescue Club experience with the Rust API, PostgreSQL 17, and local mock WorkOS AuthKit, run `sh scripts/local-dev.sh` from the repository root and open `http://127.0.0.1:5173/`.

For frontend-only pages without a backend (such as `/activity-review.html` or `/characters.html`):

```sh
npm run dev -- --host 127.0.0.1
```

Other scripts:

```sh
npm test
npm run build
npm run preview
```

## Code quality

All application code and tests use strict TypeScript. Shared wire models are generated in `../contracts/generated/contracts.ts`, and `src/types.ts` holds frontend-local contracts. Untrusted wire and stored JSON is validated before use, and user/server text rendered into HTML templates is escaped via `src/html.ts`. Vite handles bundling; every production build runs the TypeScript checker first.

```sh
npm run typecheck     # Strict checking, including tests
npm run lint          # Oxlint; warnings fail the check
npm run lint:fix      # Apply automatic lint fixes
npm run format        # Format source, styles, HTML, and documentation with Oxfmt
npm run format:check  # Verify formatting without changing files
npm run check         # Typecheck, lint, formatting, tests, and production build
```

Tool configuration lives in `tsconfig.json`, `.oxlintrc.json`, and `.oxfmtrc.json`. Generated output, dependencies, and the npm lockfile are excluded from formatting. Tests run through Node's test runner with the `tsx` loader; run `npm ci` to install the locked dependencies on a fresh checkout.

## Module layout

- `src/main.ts`: application entry point, auth/profile bootstrap, and mode routing.
- `src/club/`: default Wonderwilds Rescue Club shell, Phaser world, panels, presence, sound, and API client.
- `src/campaign/`: The Missing Moonlight campaign mode (`?campaign=1`).
- `src/story/`: earlier story world (`?adventure=earlier`).
- `src/paired/`: shared-device paired play panel and client.
- `src/learning/` & `src/mission-learning/`: accessible HTML learning activity controls, read-aloud, voice recording, and adaptive session client.
- `src/api/`: WorkOS AuthKit / anonymous auth bootstrap, child profile management, and typed HTTP/CSRF helpers.
- `src/activity-review/`: standalone learning activity playground (`/activity-review.html`).
- `src/html.ts`: shared HTML-escaping helper used across template-rendered views.
- `src/world.ts`, `src/navigation.ts`, `src/progress.ts`, `src/character-*.ts`: shared/legacy Phaser world, pathfinding, guest save validation, and character art modules.

## Validation and limits

- `npm run check` runs strict typechecking, Oxlint, Oxfmt verification, unit/API tests (`src/**/*.test.ts`), and the Vite production build.
- Vite warns that the Phaser bundle exceeds 500 kB; this is expected and not a build failure.
- Browser end-to-end tests live in `../qa/e2e/` (`npm test` against a running Vite server).
- Phaser map exploration is visual; core activity controls, dialogs, and quest navigation are exposed as accessible HTML, while full screen-reader world navigation is not implemented.
