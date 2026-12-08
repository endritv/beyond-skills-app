# Switchyard

Switchyard builds a learning path from the skills you already have and the work you want to do. If you know Python and want to build an inventory API, your route skips the Python exercise and takes you to API fundamentals. Each station tells you what to practise, how long to budget and how to check your work.

Switchyard is built in **Rust** for the Proxify challenge. One executable serves the Axum API and the HTML, CSS and JavaScript interface. Tokio runs the service, SQLx connects it to PostgreSQL, and an optional local Ollama model coaches the learner. Docker Compose starts the account edition. Node.js is used for browser tests.

![Switchyard’s night train above the learning-map directory](docs/preview.png)

[Watch the 62-second overview](https://raw.githubusercontent.com/endritv/beyond-skills-app/main/docs/demo.mp4) · [Demo walkthrough with live and offline coaching](docs/recording-script.md) · [Proxify requirements and evidence](docs/proxify-checklist.md)

## Run the account edition

From the repository root, with Docker Compose and OpenSSL installed, run

```sh
scripts/compose up --build --detach --wait
```

Open [Switchyard on port 3108](http://127.0.0.1:3108). You can browse all 23 learning maps before registering. The planner and written exercises work immediately. Ollama is optional.

1. Choose **Browse learning maps**, open **Inventory API**, then **Try starting skills**. Mark SQL as familiar. Its 30-minute station drops off the preview.
2. Choose **Use this map**, register with a name, email and password, then pick a character. Your selected skills follow you into setup. Review your experience and choose **Build route**.
3. Open a station for its exercise and learning material. On a phone, **Continue practice** opens the next unfinished exercise. After completing the work, record it and watch the next station become current.
4. Open **Edit starting point** to try another skill, add a target or exclude a station. **Preview changes** shows the effect on your remaining time and completed work. **Rebuild route** saves the edit. On a return visit, sign in and open the route from **Your saved maps**.

Compose runs PostgreSQL 18 and keeps accounts and progress in a named volume. Stop the stack with `scripts/compose down`. The helper generates the database password outside the repository on first use. For a password reset, choose **Forgot password** and open the message in the [local development inbox](http://127.0.0.1:8125). For HTTPS access from another device, SMTP settings or backups, see the [deployment guide](docs/deployment.md).

## How the planner decides

Choose a role such as Frontend Developer, a project such as Inventory API, or a stack such as Python Data Stack. The planner follows each target’s prerequisites in the supplied 100-skill Proxify graph. Prerequisites require familiarity and targets require working proficiency. Skills you already know can satisfy either requirement. The remaining stations appear in prerequisite order with a practice task and a time estimate. [Seeded destinations and exercises](seeds/catalog-v1.json)

When starting a second map, choose **Reuse my starting skills** to preview which ratings from a saved route apply. You decide which ratings to copy. The new route starts with its own practice record.

## Read your progress

| On screen | What it means |
| --- | --- |
| Starting skills | Your ratings of familiar, working or confident. Edit them as your experience changes. |
| Knowledge checks | A pass stays in your account’s skill journal, including after a route edit removes that station. |
| Current route XP | Recording practice earns one XP per estimated minute. Undoing completion reverses the award. Removing a completed station updates the route total. Adding it back restores its completion. |
| External credentials | A recommendation names the station skills it covers and links to the issuer. You can save preparation milestones and record an award you received. Saved progress remains available when the route changes. |
| Character rank | Your account uses the highest rank score among your saved routes. Completed practice and rated skills contribute. Six ranks run from Common to Mythic. At Epic your character earns a new uniform. [See the ranks](docs/character-ranks.webp) |
| Map standing | Opt in on a saved map to compare scores. Once five other accounts participate, the percentage shows the share with a lower best score on that map. Each account counts once. |

**View account** shows your portrait, rank and account details. Changing your sign-in email requires your current password. You can change character 48 hours after your last selection. On a shared browser, **Switch developer** signs into another account and opens that developer’s workspace. [Account and mobile journeys](docs/hosted-journeys.md)

## Try the local coach

Start [Ollama](https://ollama.com/download) on the host computer and download the model once.

```sh
ollama pull qwen2.5:3b
```

Compose connects to `http://host.docker.internal:11434` by default. Set `OLLAMA_HOST` or `OLLAMA_MODEL` when starting Compose if your installation uses another address or model.

Choose **Get coached exercise** on the next unfinished station. A successful response is labeled **Local model exercise**. If Ollama is offline, times out or gives an unusable answer, the station offers a **Built-in exercise**.

To try coaching on a specific mistake, give a wrong answer on a station quiz and choose **Get practice for this check**. For example, choosing the request method on the API status-code question prompts practice distinguishing what the client asked for from what happened. With Ollama offline, **Built-in practice** still addresses the answer you chose and tells you how to check your work.

## Prepare a local demo

With the account edition running on port 3108, create a fictional learner and a saved Inventory API route.

```sh
python3 scripts/seed_demo.py take-1
```

The script prints the location of a private login file outside the checkout. Reusing the same take keeps its progress. Use a new take name for a fresh rehearsal. The [recording script](docs/recording-script.md) includes the clicks, narration and two-tab setup for showing Ollama online and offline in under three minutes.

## Open a previous offline installation

With stable Rust and a C build toolchain installed, run this from the checkout. Set `SWITCHYARD_DB` to the path of your existing SQLite file if it is outside the current directory.

```sh
SWITCHYARD_MODE=local cargo run --locked
```

Open the [offline planner on port 3000](http://127.0.0.1:3000). **Saved profiles** reopens progress stored on that computer. Shared accounts and cross-device progress use the PostgreSQL edition.

## Run the checks

Install stable Rust and Node.js with npm. Set `TEST_DATABASE_URL` in your shell to a **disposable PostgreSQL database** before running the tests. The hosted tests migrate that database and create fixture accounts. The offline browser suite creates its own temporary SQLite database.

```sh
rustup component add rustfmt clippy
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo build --locked
npm ci
npx playwright install chromium
npm test
node --test tests/hosted-browser.test.mjs
```

On fresh Linux runners, use `npx playwright install --with-deps chromium`. CI also builds the Compose stack, verifies the database role and checks that progress survives a restart. The security workflow scans Git history for secrets and audits both lockfiles. [Verification workflow](.github/workflows/ci.yml) · [Security workflow](.github/workflows/security.yml)

## Review the submission

| Looking for | Where to start |
| --- | --- |
| Five required capabilities and evidence | [Proxify checklist](docs/proxify-checklist.md) · [Original brief](docs/challenge.md) |
| Architecture and acceptance criteria | [Specification](docs/spec.md) · [Build plan](docs/build-plan.md) · [User flows](docs/user-flows.md) |
| Learning material and credential sources | [Station resources and issuers](docs/learning-resources.md) |
| Decisions and trade-offs | [Engineering decision log](.worklog/README.md) |
| How the coding agents worked | [Agent instructions](AGENTS.md) · [Four project and third-party skills](.agents/skills/) · [Sanitized Codex session extracts](.worklog/sessions/) |
