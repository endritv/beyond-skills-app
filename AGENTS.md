# Working on Switchyard

Read `docs/spec.md` before changing behavior. Pick an acceptance criterion and describe the case that proves it. A change across the HTTP boundary starts with agreement on the request, response, and error in that spec.

The manager owns integration, test results, publication and the decision log. Up to four workers may handle planning, persistence and HTTP, the browser interface, and coaching. Workers own separate files and surface contract changes to the manager. Use GPT‑6.2 Astra for the manager and GPT‑6.2 Sol with low reasoning for workers when available.

Reproduce a failure before editing. Keep rules in the Rust planner, writes in the store, and model calls in the coach. Prefer an existing type or an ordinary function when it expresses the requirement. Check stale writes, retries and provider failures at their public entry points.

Use Lean Context for repository reads and searches when available.

Run formatting, Clippy, tests and the browser journey before publication. Stage explicit files. Record decisions in `.worklog/README.md` ahead of implementation or in the same commit, then tag related commits with a `Decision: Dn` trailer. Keep the original commits. Make changes to a protected branch through a pull request.

For account, catalog or learning changes, read the [hosted journeys](docs/hosted-journeys.md). Use a disposable PostgreSQL database for tests and run the hosted Chromium journey as well as the offline suite. Exercise ownership with two accounts. Put curriculum changes in versioned seeds or a new migration. Existing installations must retain saved progress and edits. Keep database credentials in environment or mounted secrets and use the redacted history scan before publication.

Use the starter graph and synthetic examples. Review public session excerpts and exclude credentials, account identifiers, personal paths and unrelated work. Keep local databases and raw agent sessions outside version control.

## Skills and references

| Skill or reference | How we use it on Switchyard |
| --- | --- |
| [Product Engineering](.agents/skills/product-engineering/SKILL.md) | We maintain this skill in the repo. Use it to trace a learner's journey and turn a confusing moment into an acceptance test. See the [route progress review](docs/product-review.md). |
| [CTO Advisor](.agents/skills/cto-advisor/SKILL.md) | Its framework informed the choice to keep the existing map controls when we added accounts. [Decision D8](.worklog/README.md#d8-put-saved-maps-behind-accounts) · [Upstream snapshot](https://github.com/alirezarezvani/claude-skills/tree/40b19f35dbeb989f87fae219f700cbc7af635a61/c-level-advisor/skills/cto-advisor) |
| [Humanizer](.agents/skills/humanizer/SKILL.md) | Use it to edit the README, decision notes, interface copy and demo instructions. [blader/humanizer](https://github.com/blader/humanizer), version 4.0.0. |
| [Frontend Design](.agents/skills/frontend-design/SKILL.md) | Use it when reviewing interface design and accessibility. Included from Anthropic’s frontend-design plugin, version 1.1.1. |

The app runs without these skills. The [public session excerpts](.worklog/sessions/README.md) show how the manager and workers approached the build.
