# Switchyard

Switchyard turns a developer's skills and goal into a playable learning map. Pick a role, project or stack and preview the target skills. Record what you know and your level in each skill. The map explains what to practice next, what to build and how long to budget. You can change destinations and return to earlier work.

Built with Rust 2024, Axum, Tokio, SQLx and PostgreSQL. One Rust executable serves the browser interface and API. SQLite is available for earlier, offline installations. Node is needed for browser tests.

[Watch the 62-second screen recording](https://raw.githubusercontent.com/endritv/beyond-skills-app/main/docs/demo.mp4)

![Switchyard’s night train above the learning-map directory](docs/preview.png)

## Run the account edition

Install Docker with Compose and OpenSSL. From the repository root run:

~~~sh
scripts/compose up --build --detach --wait
~~~

Open [Switchyard’s map directory](http://127.0.0.1:3108). Explore a map, choose **Save this map**, then create an account with a display name, email and password. Preview a character at your account rank and confirm your choice. Your map opens so you can set your starting skills and build the route. Return to the same installation with your email and password to reopen your saved maps. On a phone, use a deployment served over HTTPS. The local Compose port listens on your computer’s loopback interface.

Choose a Cartographer, Mechanist, Signal Keeper or Archivist. Each has a male and a female portrait. Your character appears beside your name. Each rank has a different setting and frame, from a quiet rail siding at Common to a railway under the aurora at Mythic. Your highest-scoring saved route sets the rank. At Epic your character puts on a veteran uniform and keeps the same face and hair. Open **Change character** to see your points or pick a new portrait. Your skills and practice stay with your account. [Character selection and recovery](docs/hosted-journeys.md#choose-or-change-your-character) · [See one character at all six ranks](docs/character-ranks.webp) · [See the eight veteran portraits](docs/characters.webp)

Try a map before creating an account. Open **Inventory API**, choose **Try starting skills**, then mark SQL as familiar. The preview shows the practice time and stops that still apply to you. Choose **Save this map** to carry your starting skills through signup. Your character moves along the saved route as you record practice.

Lost access? Select **Forgot password** on the sign-in form. In local Compose the message arrives in [the development inbox](http://127.0.0.1:8125). [Configure reset email for a deployment](docs/deployment.md#password-reset-email).

Use **Pause scenery** on the landing page or **Pause background motion** in the footer to stop the moving pixels. Switchyard remembers that choice in this browser and also honors your device’s reduced-motion setting. The train artwork and [Pixelarticons](web/icons-LICENSE.txt) ship with the app.

On a shared browser, choose **Switch developer** and sign in with the next developer’s email and password. Their registered name appears in the header and **Saved routes** shows their maps. Cancelling or entering an incorrect password keeps your current account open.

PostgreSQL keeps your data in the named Compose volume. `scripts/compose down` stops the stack and retains that volume. The helper generates a database password on first use under `${XDG_STATE_HOME:-$HOME/.local/state}/switchyard`. Keep this directory with your protected backups. The app runs as a non-root user and reads the password from a mounted secret. [Deployment settings and account security](docs/deployment.md)

## Open a previous offline installation

Install stable Rust and a C build toolchain. Run the following from the directory containing the existing SQLite database, or set `SWITCHYARD_DB` to its path.

~~~sh
SWITCHYARD_MODE=local cargo run --locked
~~~

Open [the offline planner](http://127.0.0.1:3000). Anyone on that installation can use **Saved profiles** to return to a local profile. Set `SWITCHYARD_ACCOUNT_ORIGIN` to the account edition’s origin to offer a **Developer accounts** link in the offline header. Existing SQLite profiles remain on the original machine.

## Read your progress

On a phone, open a saved route and choose **Continue practice** to jump to the next unfinished exercise. Once every station is done, **Review practice** reopens a completed exercise.

When you start another map, open **Reuse my starting skills** and choose one of your saved routes. The preview shows which ratings meet the new route’s requirements. Pick the skills to bring over, edit their levels if needed, then choose **Build route**. Each route keeps its own completed practice and XP.

- **Known skills** are your self-assessed levels. Edit your starting point to record that you have become familiar, working or confident in a skill.
- **Completed skills** are exercises you marked done. The journal includes completions from previous destinations. Undoing an exercise removes it from the current completion record.
- **Route progress** counts completed stations on the selected route. Each completed station earns one XP per estimated practice minute. Undo reverses the award. XP measures the practice on this route. It does not measure elapsed time.
- **Recent activity** shows the latest 30 recorded changes, including completions, reopened exercises, skill-level edits and goal changes. Older profiles retain their saved completions. Dates start with changes made after the journal became available.
- **Knowledge checks** record answers on the server. A passed check stays with the account when the learner changes routes. The skill meter shows their self-rated level separately.
- **Credential preparation** lets learners visit the issuer, add a private credential, check off milestones and record an award they have already received. Completing preparation never grants an external certificate.
- **Developer tier** follows you across destinations. A completed skill earns four rank points. Each skill in your profile earns one, two or three more according to its recorded level. Six points unlock Uncommon, 15 Rare, 30 Epic, 50 Legendary and 75 Mythic. Undo and skill edits update your score.
- **Map standing** lets a signed-in learner join a comparison on a saved map. Five other participating accounts unlock the percentage. If three of five have a lower best score, one ties and one scores higher, the result is 60%. One account counts once, even with several routes. Leaving the comparison removes your score. The offline edition compares only local profiles.

## Choose a destination

| Category | Choices |
|---|---|
| Stack | React and TypeScript, Node.js and Express, Next.js, Vue.js, Python and Django, Python Data Stack, Java and Spring Boot, PHP and Laravel, C# and .NET, Flutter and Dart, Kotlin for Android |
| Project | Inventory API, Go HTTP Service, Rust Web API |
| Role | Frontend Developer, Backend Developer, Full-Stack Developer, Data Analyst, Data Engineer, Test Automation Engineer, Quality Engineer, Platform Engineer, Site Reliability Engineer |

Each preview lists the working-level targets. The Rust Web API project includes Rust and Axum, two additions to the starter graph. The versioned [catalog seed](seeds/catalog-v1.json) defines goals, targets and exercises. PostgreSQL stores the installed catalog. [Station materials and credential issuers](docs/learning-resources.md)

## Try the local coach

Install and start [Ollama](https://ollama.com/download). If the desktop app isn't running, start `ollama serve` in another terminal. Download the model once.

```sh
ollama pull qwen2.5:3b
```

Use **Get coached exercise** on the next unfinished skill. The model receives the goal, known skills and levels, years of experience, and the next exercise. It returns a practice task and an observable check. The interface labels a successful response **Local model exercise**. With Ollama stopped, an invalid response or a 30-second timeout, **Built-in exercise** lets the learner carry on. The core planner runs without a model download or API key.

In the account edition, a missed knowledge check unlocks **Get practice for this check** at that station. The coach gives you an exercise, an expected result and a link back to the lesson. Each of the 24 checks has a written exercise to use when the model is unavailable. Try the check again when you’re ready.

| Environment variable | Default | Purpose |
|---|---|---|
| `SWITCHYARD_PORT` | `3000` | Loopback HTTP port |
| `SWITCHYARD_DB` | `switchyard.sqlite3` | SQLite database path |
| `OLLAMA_HOST` | `http://localhost:11434` | Model server |
| `OLLAMA_MODEL` | `qwen2.5:3b` | Installed model tag |

## How the planner decides

A destination has a short list of target skills. Switchyard starts with the 100-skill Proxify graph, follows the parents of each target, and puts foundations first. A target needs working proficiency. An ancestor needs familiarity unless it is also a target. A learner who already has working SQL can go straight to PostgreSQL on the Inventory API route. Estimates budget time for the exercises.

Completions use stable graph IDs. Removing a skill hides it from the route. Adding it back restores its completion. Two tabs that edit the same revision cannot overwrite each other's work. The older tab offers to load the latest route.

Explore a station with a click, tap or the arrow keys. Its detail panel shows the exercise and its prerequisites.

In account mode a second device can reopen the same saved map after sign-in. The public directory shows only aggregate participation counts. In offline mode, clearing browser storage forgets the last selection and the SQLite roster keeps its saved profiles.

## Run the checks

```sh
rustup component add rustfmt clippy
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo build --locked
npm ci
npx playwright install chromium
npm test
```

Set `TEST_DATABASE_URL` to a disposable PostgreSQL database to exercise the account edition. Run `node --test tests/hosted-browser.test.mjs` after building the binary. The offline browser suite starts its own server and temporary SQLite database. On a fresh Linux system use `npx playwright install --with-deps chromium`. GitHub Actions runs the same checks on pushes and pull requests.

## Review the submission

- [Proxify requirements and completion evidence](docs/proxify-checklist.md)
- [Account journeys and delivery plan](docs/hosted-journeys.md)
- [Acceptance criteria, API contract and architecture](docs/spec.md)
- [User flows for stack discovery and returning developers](docs/user-flows.md)
- [Spec-driven delivery plan](docs/build-plan.md)
- [Engineering decision log](.worklog/README.md)
- [Project agent instructions](AGENTS.md) and [sanitized Codex sessions](.worklog/sessions/)
- [Original challenge and submission checklist](docs/challenge.md)
