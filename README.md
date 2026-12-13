# Wonderwilds

**A world children help explore, where learning moves the adventure forward.**

Play live at **[wonderwilds.tallstreet.com](https://wonderwilds.tallstreet.com)**.

Wonderwilds is an educational adventure game for young learners. Children explore a colourful world with animal companions, complete multi-step rescue missions, collect regional treats and rescue patches, and practise maths and English along the way.

![Wonderwilds Rescue Club in Cloverbrook Village, showing the player character, companion Pip, Juniper, the top navigation bar, and the active quest](docs/screenshots/world.png)

*Explore Cloverbrook Village and beyond with your companion, following trails and helping neighbours.*

## What Wonderwilds is today

The default experience is the **Wonderwilds Rescue Club**, a Phaser 3 web game backed by a Rust API and PostgreSQL database:

- **20 connected maps across 6 regions:** Travel across Clover Valley, Emerald Pinewoods, Sunstone Canyons, Breezebell Highlands, Tidewater Marshes, and Silverpeak Alpine.
- **10 recruitable companions:** Adopt **Pip** to start your rescue club, then discover and recruit Mochi, Skipper, Maple, Luma, Clover, Pebble, Breeze, Moss, and Frost. Train together, gift favourite regional treats, and level companions up through club ranks.
- **59 multi-step missions:** Help neighbours with errands, mysteries, rescues, and regional finales, earning supplies for your field satchel and rescue patches as you go.
- **Multiple child profiles per household:** Parents sign in with **WorkOS AuthKit** and can add, rename, and switch between multiple child profiles from the header, each with isolated progress, companions, and learning history.

![Region map panel showing Cloverbrook Village, Honeybell Meadow, Starfall Cove, and Sunbeam Orchard with illustrated thumbnails](docs/screenshots/region-map.png)

*Navigate 20 interconnected areas across six regions from the Region Map.*

![Your friends roster showing companions with their types and hints for where to meet them](docs/screenshots/companions.png)

*Meet and recruit ten companions across the world, each with their own home region and favourite treat.*

## Adaptive learning with a purpose

Learning activities are built directly into companion training and mission steps, backed by a connected **736-skill, 8,125-item** Foundation–Year 6 curriculum graph (see the [active curriculum pack](content/curriculum/nsw/README.md)):

- **Age-based starting point:** Grown-ups select a player's age (4–12+) when creating an account or child profile—no date of birth is ever stored—to choose a starting point in the curriculum.
- **Two-way difficulty adaptation:** The Rust backend assesses answers authoritatively and adapts scheduling in both directions, advancing after consistent independent successes and revisiting prerequisites when a learner needs reinforcement.
- **Supportive controls:** Hints, worked examples (**Show me**), and **Let's do it together** ensure learners never hit a dead end while keeping independent mastery evidence separate from supported completion.

![An adaptive maths activity asking the player to read and write a three-digit number, with Check answer, Hint, Show me, and Let's do it together controls](docs/screenshots/learning-activity.png)

*Hands-on maths and English activities woven into training and missions, with hints and support close by.*

## Current status & earlier modes

Wonderwilds is live for testing at [wonderwilds.tallstreet.com](https://wonderwilds.tallstreet.com), deployed on AWS (CloudFront + S3 frontend, ECS Fargate Rust API, and Aurora PostgreSQL). It is still an active development build: educator curriculum review, child playtesting, and final content release gates remain open. See [implementation status](docs/IMPLEMENTATION_STATUS.md) for current capabilities, verification evidence, and limitations.

Earlier playable milestones remain available in the app:

- **The Missing Moonlight campaign (`?campaign=1`):** An authored 8-beacon, 12-companion campaign with shared-device play. See [campaign delivery status](docs/CAMPAIGN_DELIVERY_STATUS.md).
- **Earlier story world (`?adventure=earlier`):** Seven connected stories with optional Modal LLM scene/mission generation and Meta Muse character customization.

## Repository layout

| Path | Responsibility |
| --- | --- |
| `frontend/` | Strict TypeScript, Phaser 3, Vite, and accessible HTML activity UI (`src/club/` is the default Rescue Club shell) |
| `backend/crates/` | Rust workspace: `domain`, `learning`, `content`, `director`, and `api` (Axum + PostgreSQL with RLS) |
| `backend/migrations/` | Numbered PostgreSQL migrations with hash-verified drift checks |
| `contracts/` | Versioned JSON Schema / OpenAPI definitions and generated Rust/TypeScript wire models |
| `content/` | Authored Rescue Club scenes/missions, NSW curriculum graph, activities, campaign, and validators |
| `infra/aws/` | Terraform stack and release scripts for AWS deployment |
| `qa/e2e/` | Playwright end-to-end browser checks |

## Local development

### Prerequisites

- **Rust** pinned by `rust-toolchain.toml`
- **Node 24** and **Python 3**
- **PostgreSQL 17** (`brew install postgresql@17` on macOS, or `sh scripts/install-postgres.sh` on Linux)

Install locked dependencies:

```sh
cargo fetch --locked
(cd contracts && npm ci)
(cd frontend && npm ci)
(cd qa/e2e && npm ci)
```

### Run the full stack locally

`scripts/local-dev.sh` starts an isolated PostgreSQL 17 cluster under `.local-dev/`, runs migrations, starts a loopback-only mock WorkOS AuthKit server (`scripts/mock-workos.py`), builds and runs `wonderwilds-api` on port `3001`, and serves the Vite frontend on port `5173`:

```sh
sh scripts/local-dev.sh
```

Open **http://127.0.0.1:5173/** (use `127.0.0.1`, not `localhost`).

Optional environment variables:

- `MOCK_WORKOS_AUTO_USER=user_local_alice` — zero-click auto-login against the local mock WorkOS server
- `WONDERWILDS_PG_BIN` — override the PostgreSQL 17 binary directory (e.g. `/usr/lib/postgresql/17/bin`)
- `WONDERWILDS_SKIP_BUILD=1` — skip rebuilding `wonderwilds-api` on restart

### Standalone activity UI playground

To inspect learning activity controls without starting the backend or database:

```sh
(cd frontend && npm run dev -- --host 127.0.0.1)
```

Then open [http://127.0.0.1:5173/activity-review.html](http://127.0.0.1:5173/activity-review.html) (see [activity review notes](frontend/src/activity-review/README.md)).

### Verification

```sh
# Aggregate Rust, contracts, content, and frontend checks
bash scripts/check.sh

# Real PostgreSQL migration, RLS, ownership, and rollback checks (disposable cluster)
sh scripts/check-postgres.sh

# Playwright browser checks (see qa/e2e/README.md for options)
(cd qa/e2e && npm test)
```

## Deployment

Pushes to `main` validate the Rust workspace, contracts, content, frontend, and PostgreSQL migrations, then deploy the frontend to S3/CloudFront and push the API image to ECR via [`.github/workflows/deploy.yml`](.github/workflows/deploy.yml). See the [AWS Terraform runbook](infra/aws/README.md) to provision or rebuild the stack.
