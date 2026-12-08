# Proxify requirements and evidence

The five core rows each count once. A completed row has working behavior, a repeatable test and an on-screen demonstration. The submission table counts the seven items in the starter checklist separately. Percentages describe our evidence on 8 December 2026. The judge assigns the score. [Original requirements](challenge.md)

## Core capabilities

| Proxify requirement | What a learner can do | Repeatable evidence | Completion |
|---|---|---|---:|
| Skill profile | Save skills, proficiency levels, years of experience and a goal. Resume the owned route from another browser. | [Account journey](../tests/hosted-browser.test.mjs) | 100% |
| Gap analysis | Try different starting ratings on a public map, carry them through signup, add a target and exclude a skill. | [Planner tests](../src/planner.rs), [browser replan](../tests/browser.test.mjs) | 100% |
| Learning path | Follow prerequisite order. Each station shows its role, exercise and estimated practice time. Your character marks the current stop. | [Planner tests](../src/planner.rs) | 100% |
| Progress check | Mark a station done, see what comes next and preview a route edit. Compare the remaining minutes and completed stations before saving or cancelling. | [Router tests](../tests/router.rs), [mobile journeys](../tests/hosted-browser.test.mjs) | 100% |
| Agent feature | Request a tailored exercise from Ollama. After a missed quiz question, the coach uses the latest wrong choice. With Ollama offline, the learner gets a written exercise for that choice and an observable result to check. | [Coach tests](../src/coach.rs), [PostgreSQL tests](../tests/hosted.rs) | 100% |

**Core coverage: 5 of 5 (100%).** The recording demonstrates the five capabilities. Automated coverage here means the named acceptance cases passed. It is separate from line coverage.

## Submission checklist

| Required item | Evidence or outstanding action | Completion |
|---|---|---:|
| Public repository | The entry and commit history are available in the [public repository](https://github.com/endritv/beyond-skills-app). | 100% |
| README | Rust stack, Compose startup, offline mode, coach setup and verification commands. [README](../README.md) | 100% |
| Stack entered in the submission form | Rust was selected by the developer and used for the service. The private form entry and tier assignment have not been independently verified. | 0% for the form action |
| Demo video | Screen recording under three minutes. [Watch or download](https://raw.githubusercontent.com/endritv/beyond-skills-app/main/docs/demo.mp4) | 100% for the artifact |
| Decision log | Decisions and reasons in the supplied work-log format, under 200 lines. [Decision log](../.worklog/README.md) | 100% |
| Agent configuration and logs | Repository instructions and reviewed extracts with tool names and timestamps. [Configuration](../AGENTS.md) · [Session extracts](../.worklog/sessions/) | 100% |
| Original Git history | First commit `355db98` landed 7 December after kick-off on 4 December. Subsequent changes are individual commits. [History](https://github.com/endritv/beyond-skills-app/commits/main) | 100% |

**Checklist readiness: 6 of 7 (86%, rounded).** Final submission on the Proxify dashboard is still pending. The deadline is 9 December at 09:00 CET.

## Eligibility and materials

| Rule | Evidence or status |
|---|---|
| Solo entry with coding agents | One developer directed a manager and four workers. The project includes sanitized session evidence. |
| First commit after kick-off, history preserved | Kick-off was 4 December at 09:00 CET. The first project commit was 7 December at 16:02 CET. |
| Assigned stack | The developer identified Rust as the selected stack. The private dashboard is the authority for eligibility. |
| No client materials or secrets | The demo uses a synthetic account and original exercises. The Compose secret lives outside the checkout. A redacted Git-history scan runs in security CI. |
| Screen recording only, maximum three minutes | The hosted recording runs 62 seconds. It shows character selection, a promotion to Epic, a real model response and the built-in fallback. |

## Extensions and judging evidence

| Extension | What the app records or shows | Evidence |
|---|---|---|
| Public map discovery | Search by role and skill together, share a public preview and use Back to return to the filtered directory. Saved-map counts include each developer once. | [Hosted router](../tests/hosted.rs) · [Browser journeys](../tests/hosted-browser.test.mjs) |
| Accounts and mobile resume | The newest route choice survives a delayed restore. Continue opens the next unfinished exercise on a phone with keyboard or touch. | [Mobile and route-switch tests](../tests/hosted-browser.test.mjs) |
| Account characters | Eight characters across four classes, each with a starting portrait and an earned veteran uniform. Six illustrated settings and frames show the account rank. The first-choice preview carries the chosen map through retries. Changing character keeps skills and practice. | [Character API tests](../tests/hosted.rs), [browser journeys](../tests/hosted-browser.test.mjs) |
| Playable route and developer tiers | Six ranks, animated promotions, reduced motion, reversible XP and an opt-in comparison of distinct accounts on the same map. | [Rank journeys](../tests/rank.test.mjs) |
| Learning material and knowledge checks | All 51 default-map stations link to learning material. The 24 graded checks have 48 answer-specific hints and offer coached practice after a miss. Passed checks stay in the account’s journal after a replan. | [Learning tests](../tests/learning.rs) · [Journal and coach tests](../tests/hosted.rs) |
| Reuse starting skills | Preview which ratings from an owned route satisfy a second destination and choose which to copy. A new route starts with zero completed practice. | [Hosted journeys](../tests/hosted-browser.test.mjs) |
| Credential preparation | Each of the 23 default routes has a reviewed issuer match. Cards name the skills they cover, and a learner keeps saved milestones and awards when a route changes. | [Issuer pages](learning-resources.md#credential-issuers) · [Browser journeys](../tests/hosted-browser.test.mjs) |
| Seeded catalog | Roles, projects, stacks, exercises and targets come from versioned catalog data. | [Catalog seed](../seeds/catalog-v1.json), [migrations](../migrations/) |

The challenge uses extensions as a tiebreaker. Code idiomaticity and the quality of the agent experience are qualitative judging criteria. The repository supplies implementation and failure-path evidence for both.
