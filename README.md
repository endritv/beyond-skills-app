# Switchyard

Switchyard turns a developer's skills and goal into a playable learning map. Pick a role, project or stack and preview the target skills. Record what you know and your level in each skill. The map explains what to practice next, what to build and how long to budget. You can change destinations and return to earlier work.

Built with Rust 2024, Axum, Tokio and SQLite. The executable serves its own HTML, CSS and JavaScript. Node is only needed for browser tests.

[Watch the 74-second screen recording](https://raw.githubusercontent.com/endritv/beyond-skills-app/main/docs/demo.mp4)

![Avery's Uncommon badge, local rank comparison and Inventory API route with 25 XP](docs/preview.png)

## Run locally

Install stable Rust and a C build toolchain. On macOS, the Xcode Command Line Tools provide the C compiler. On Debian or Ubuntu, install `build-essential`. Run this command inside the repository.

```sh
cargo run --locked
```

Open [Switchyard on localhost](http://127.0.0.1:3000). Enter a developer name to start your own route, or choose **Try example** to try an Inventory API goal with working SQL knowledge. Switchyard saves profiles in SQLite. The browser remembers the most recently selected developer. Use **Switch developer** to return to another profile saved on this installation.

## Read your progress

- **Known skills** are your self-assessed levels. Edit your starting point to record that you have become familiar, working or confident in a skill.
- **Completed skills** are exercises you marked done. The journal includes completions from previous destinations. Undoing an exercise removes it from the current completion record.
- **Route progress** counts completed stations on the selected route. Each completed station earns one XP per estimated practice minute. Undo reverses the award. XP measures the practice on this route. It does not measure elapsed time.
- **Recent activity** shows the latest 30 recorded changes, including completions, reopened exercises, skill-level edits and goal changes. Older profiles retain their saved completions. Dates start with changes made after the journal became available.
- **Developer tier** follows you across destinations. A completed skill earns four rank points. Each skill in your profile earns one, two or three more according to its recorded level. Six points unlock Uncommon, 15 Rare, 30 Epic, 50 Legendary and 75 Mythic. Undo and skill edits update your score.
- **Local standing** shows the share of other saved profiles whose rank score is below yours, once five others exist. For example, if three of five score lower, one ties and one scores higher, your badge reads 60%. The comparison uses practice and self-assessments on this installation.

## Choose a destination

| Category | Choices |
|---|---|
| Stack | React and TypeScript, Node.js and Express, Next.js, Vue.js, Python and Django, Python Data Stack, Java and Spring Boot, PHP and Laravel, C# and .NET, Flutter and Dart, Kotlin for Android |
| Project | Inventory API, Go HTTP Service, Rust Web API |
| Role | Frontend Developer, Platform Engineer, Quality Engineer |

Each preview lists the working-level targets. The Rust Web API project includes Rust and Axum, two additions to the starter graph. The destination definitions and exercises live in the [curriculum](src/planner/curriculum.rs).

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

A destination has a short list of target skills. Switchyard starts with the 100-skill Proxify graph, follows the parents of each target, and puts foundations first. A target needs working proficiency. An ancestor needs familiarity unless it is also a target. A learner who already has working SQL can go straight to PostgreSQL on the Inventory API route. Estimates budget time for the exercises.

Completions use stable graph IDs. Removing a skill hides it from the route. Adding it back restores its completion. Two tabs that edit the same revision cannot overwrite each other's work. The older tab offers to load the latest route.

Explore a station with a click, tap or the arrow keys. Its detail panel shows the exercise and its prerequisites.

The service binds to the loopback interface. Anyone using the running installation can open its developer profiles. Clearing browser storage forgets the last selection. The local roster still contains the developers in that database. To back up the profiles and journal, stop the service and copy its SQLite database.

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
- [User flows for stack discovery and returning developers](docs/user-flows.md)
- [Spec-driven delivery plan](docs/build-plan.md)
- [Engineering decision log](.worklog/README.md)
- [Project agent instructions](AGENTS.md) and [sanitized Codex sessions](.worklog/sessions/)
- [Original challenge and submission checklist](docs/challenge.md)
