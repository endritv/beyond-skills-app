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
| CTO Advisor | We consulted its decision framework when choosing how to build account and map screens. [Decision D8](.worklog/README.md#d8-put-saved-maps-behind-accounts) records the trade-off and links to the source. |
| Humanizer (external skill) | Write for the person running the service. Apply Humanizer to the README, decision notes, interface copy and demo instructions. |
| frontend-design (external skill) | Use it when reviewing interface design and accessibility. |

The app runs without these skills. The [public session excerpts](.worklog/sessions/README.md) show how the manager and workers approached the build.
