# Switchyard

A developer picks a destination, records the skills they bring, and gets an ordered path with a concrete exercise and time estimate for each gap. A coach can tailor the next exercise to their experience.

## Acceptance criteria

1. Select a role, project, or stack from curated destinations. Save known graph skills at levels 1–3 (familiar, working, confident) and experience in years. Reload to recover the profile.
2. Each destination has explicit target skills at working level. Expand relevant graph ancestors in order. Deduplicate shared ancestors. An experienced learner can skip a skill at or above its required level. Experience alone never waives a requirement.
3. Add or exclude a graph skill, then rebuild. Show ordered steps, skill names, practice tasks and estimated minutes. A learner can see why each skill appears.
4. Mark a step done. Show the next unfinished step. Replanning preserves completion by skill ID, even if the skill temporarily leaves the path. Stale edits return a conflict and never overwrite a newer version.
5. On request, send the current next step and profile context to a local Ollama model. Display an exercise and a check for success. An unreachable model, invalid output or timeout yields a clearly labeled built-in exercise. The coach cannot write progress.

## HTTP contract

All API responses are JSON. The browser saves only its generated profile ID. The service binds to loopback and supports multiple local profiles. No account system.

- `GET /api/catalog` returns `{skills:[{id,name,parent_id}],goals:[{id,name}]}`.
- `POST /api/profiles` takes a profile and returns a snapshot. `GET /api/profiles/{id}` returns that snapshot.
- `PUT /api/profiles/{id}` takes `{version,profile}`. `PUT /api/profiles/{id}/progress` takes `{version,skill_id,done}`. Both return the updated snapshot.
- `POST /api/profiles/{id}/coach` returns `{source,exercise,check}`. Source is `model` or `fallback`. A completed path returns 409.
- A profile has `{goal_id,experience_years,skills:[{id,level}],added:[id],excluded:[id]}`. A snapshot has `{id,version,profile,steps,next_id}`. Steps have `{id,name,reason,exercise,minutes,done}`. Errors have `{error}`.

## Build boundaries

One Rust 2024 binary serves Axum routes and embedded HTML, CSS and JavaScript. A pure planner handles graph traversal and exercises. SQLite stores profiles and completed skill IDs. HTTP handlers own validation, version conflicts and response codes. A separate Ollama adapter owns the bounded network call and parses its result. CI exercises the real router, SQLite and a controlled model endpoint. The demo uses a real local model for the success case.
