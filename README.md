# Switchyard

Switchyard turns a developer's skills and goal into a playable learning map. Pick **Frontend Developer**, **Inventory API** or **Python Data Stack**. Record the skills you know and your level in each. The map explains which gaps to practice first, what to build and how long to budget. You can add a skill, skip one or change your destination without losing completed work.

Built with Rust 2024, Axum, Tokio and SQLite. The executable serves its own HTML, CSS and JavaScript. Node is only needed for browser tests.

[Watch the 52-second screen recording](https://raw.githubusercontent.com/endritv/beyond-skills-app/main/docs/demo.mp4)

![Switchyard's railway map showing completed practice, the next station and a PostgreSQL exercise](docs/preview.png)

## Run locally

Install stable Rust and a C build toolchain. On macOS, the Xcode Command Line Tools provide the C compiler. On Debian or Ubuntu, install `build-essential`. Run this command inside the repository.

```sh
cargo run --locked
```

Open [Switchyard on localhost](http://127.0.0.1:3000). Choose **Try example** to start with two years of experience, working SQL knowledge and an Inventory API goal. Switchyard saves progress in SQLite. Reloading the same browser and origin restores the profile. A different browser starts a separate profile.

## Try the local coach

Install and start [Ollama](https://ollama.com/download). If the desktop app isn't running, start `ollama serve` in another terminal. Download the model once.

```sh
ollama pull qwen2.5:3b
```

Use **Get coached exercise** on the next unfinished skill. The model receives the goal, known skills and levels, years of experience, and the next exercise. It returns a practice task and an observable check. The interface labels a successful response **Local model exercise**. With Ollama stopped, an invalid response or a 30-second timeout, **Built-in exercise** lets the learner carry on. The core planner runs without a model download or API key.

| Environment variable | Default | Purpose |
|---|---|---|
| `SWITCHYARD_PORT` | `3000` | Loopback HTTP port |
| `SWITCHYARD_DB` | `switchyard.sqlite3` | SQLite database path |
| `OLLAMA_HOST` | `http://localhost:11434` | Model server |
| `OLLAMA_MODEL` | `qwen2.5:3b` | Installed model tag |

## How the planner decides

A destination has a short list of target skills. Switchyard follows their parents in the 100-skill Proxify graph and puts foundations first. A target needs working proficiency. An ancestor needs familiarity unless it is also a target. A learner who already has working SQL can go straight to PostgreSQL on the Inventory API route. Estimates are budgets for the exercises, rather than promises about time to mastery.

Completions use stable graph IDs. Removing a skill hides it from the route. Adding it back restores its completion. Two tabs that edit the same revision cannot overwrite each other's work. The older tab offers to load the latest route.

Explore a station with a click, tap or the arrow keys. Its detail panel shows the exercise and its prerequisites. A completed station earns one route XP per estimated minute. Undo reverses the award. Changing the route recalculates its XP from the completion records that still apply.

The service is intended for local use and binds to the loopback interface. The browser saves a profile ID. Clearing site data removes that browser's link to its saved profile.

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

The browser suite starts its own server and temporary database. On a fresh Linux system use `npx playwright install --with-deps chromium`. GitHub Actions runs the same checks on pushes and pull requests.

## Review the submission

- [Acceptance criteria, API contract and architecture](docs/spec.md)
- [Spec-driven delivery plan](docs/build-plan.md)
- [Engineering decision log](.worklog/README.md)
- [Project agent instructions](AGENTS.md) and [sanitized Codex sessions](.worklog/sessions/)
- [Original challenge and submission checklist](docs/challenge.md)
