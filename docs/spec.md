# Switchyard

A developer picks a destination, records the skills they bring, and gets an ordered path with a concrete exercise and time estimate for each gap. A coach can tailor the next exercise to their experience.

## Acceptance criteria

1. Select a role, project, or stack from curated destinations. Save known graph skills at levels 1–3 (familiar, working, confident) and experience in years. Reload to recover the profile.
2. Each destination has explicit target skills at working level. Expand relevant graph ancestors in order. Deduplicate shared ancestors. An experienced learner can skip a skill at or above its required level. Experience alone never waives a requirement.
3. Add or exclude a graph skill, then rebuild. Show ordered steps, skill names, practice tasks and estimated minutes. A learner can see why each skill appears.
4. Mark a step done. Show the next unfinished step. Replanning preserves completion by skill ID, even if the skill temporarily leaves the path. Stale edits return a conflict and never overwrite a newer version.
5. On request, send the current next step and profile context to a local Ollama model. Display an exercise and a check for success. An unreachable model, invalid output or timeout yields a clearly labeled built-in exercise. The coach cannot write progress.

## HTTP contract

External credentials match the skill IDs in the current practice steps, including completed stations. Each recommendation names the overlapping skills and links to the issuer's credential page. Matches for destination targets and skills the learner explicitly added appear ahead of prerequisite-only matches. Changing starting ratings in a public preview or rebuilding a saved route recalculates the list. An empty route or a route without a reviewed match explains why there are no recommendations. Personal credentials and progress on other tracks stay accessible to their owner separately. The existing credential API adds a `skill_ids` array to each track and keeps its IDs, milestones and previous response fields.

The browser sends JSON requests and remembers the last selected profile ID locally. The account edition authorizes requests with an HttpOnly session cookie and owner-scoped queries. The offline edition uses a trusted loopback roster. See the [account and map contract](hosted-journeys.md).

Signing in through **Switch developer** uses the existing login endpoint and rotates the current browser session after authentication succeeds. Signed-in browser writes identify the account shown on screen so a stale tab cannot save changes under a replacement session. The session cookie establishes ownership. The offline preview exposes its optional account-edition link through `GET /api/account-site` as `{url}`, with null when the operator has configured no destination.

- `GET /api/catalog` returns `{skills:[{id,name,parent_id}],goals:[{id,name}]}`.
- `POST /api/profiles` takes a profile and returns a snapshot. `GET /api/profiles/{id}` returns that snapshot.
- `PUT /api/profiles/{id}` takes `{version,profile}`. `PUT /api/profiles/{id}/progress` takes `{version,skill_id,done}`. Both return the updated snapshot.
- `POST /api/profiles/{id}/coach` returns `{source,exercise,check}`. Source is `model` or `fallback`. A completed path returns 409.
- A profile has `{goal_id,experience_years,skills:[{id,level}],added:[id],excluded:[id]}`. A snapshot has `{id,version,profile,steps,next_id}`. Steps have `{id,name,reason,exercise,minutes,done}`. Errors have `{error}`.

### Returning developer contract

The journal includes `rank` with `tier`, `points`, `practice_points`, `skill_points`, `next_tier`, `next_at`, `peer_count` and `ahead_percent`. Award four practice points per distinct completed skill across all goals and one skill point per recorded proficiency level (1–3 per skill). Thresholds are Common 0, Uncommon 6, Rare 15, Epic 30, Legendary 50 and Mythic 75. At Mythic, both next fields are null. Route XP keeps its existing meaning.

In account mode, compare against other profiles belonging to this account. In the offline edition, use the local roster. Exclude the current profile in both cases. At five or more peers, return the whole percentage rounded down of peers scoring strictly lower. Tied peers count in the denominator only. Below five peers return a null percentage. Read the learner and peer scores from a consistent database snapshot. The interface names the cohort and score explicitly. Counts describe profiles, since the local edition has no verified accounts.

The profile accepts an optional `name` (1–60 trimmed characters when set). Older clients may omit it. The local roster at `GET /api/profiles` returns `{profiles:[{id,name,goal_id}]}` with a display label for every saved developer. The catalog adds `category` (Role, Project or Stack), `description` and `targets` (skill IDs) to each goal.

`GET /api/profiles/{id}/journal` returns `{version,completed_ids:[id],activity:[{at,kind,skill_id?,from_level?,to_level?,from_goal?,to_goal?}]}`. The latest 30 events appear newest first. Event kinds are `completed`, `reopened`, `level_changed` and `goal_changed`. Levels may be absent on either side of a change. The browser checks the journal revision against the loaded profile before showing its contents. Each successful write commits its events and state together. Earlier releases supply a completion baseline without historical dates. See the [user flows](user-flows.md).

## Build boundaries

One Rust 2024 binary serves Axum routes and embedded HTML, CSS and JavaScript. A pure planner handles graph traversal and exercises. PostgreSQL stores private accounts, profiles, completed skill IDs, journals, catalog rows, learning evidence and credential progress. SQLite preserves the trusted offline edition. HTTP handlers own validation, version conflicts and response codes. A separate Ollama adapter owns the bounded network call and parses its result. CI exercises the real router with PostgreSQL and SQLite, Chromium, and a controlled model endpoint. The demo uses a real local model for the success case.

## Architecture decisions

The starter contains a taxonomy. Its parent edges group skills, so interpreting a parent as introductory practice is a curriculum decision. Each destination names a small set of working-level targets. The planner visits the ancestors of each included target first, asks for familiar level on those ancestors, then drops exclusions and skills the learner already knows. It validates identifiers and cycles at startup. Adding ten years of experience changes the coach's context without silently awarding proficiency.

Hosted writes lock the owned PostgreSQL profile row, check its revision and commit the state and journal together. The offline edition updates version and completion in the same SQLite transaction. Acquiring the write transaction before the version check makes a second writer observe the committed version and receive HTTP 409. SQLite work runs on Tokio's blocking pool. PostgreSQL uses an async SQLx pool. The coach reads a snapshot, releases the database and only then calls the model. [SQLite transactions](https://www.sqlite.org/lang_transaction.html)

The route handlers use Axum's typed extractors and shared state. The domain stays independent of HTTP and persistence. The router integration tests can therefore run the production routes against a temporary database and a controlled model endpoint. [Axum](https://docs.rs/axum/latest/axum/)

Ollama receives the next skill, goal, experience, existing skills and practice budget. A JSON Schema asks for two fields. The adapter checks both fields and caps the response size and elapsed time before returning model advice. The browser renders both fields as text. [Ollama generate API](https://docs.ollama.com/api/generate)

## Verification

The datastore and HTTP contract for opting into a map comparison are documented in the [account journeys](hosted-journeys.md). The hosted rank badge uses that aggregate for peer standing. Its tier and points still come from the learner’s saved journal.

The planner tests cover all 23 destination orders, shared prerequisites, exclusions, levels and returning completions. Router tests cover concurrent writers, process reopen, profile isolation and model failure. A Chromium test drives the same controls as a learner, including two tabs and a phone-sized viewport. GitHub Actions runs these on pushes and pull requests. [GitHub's Rust CI guide](https://docs.github.com/en/actions/tutorials/build-and-test-code/rust)

## Account characters

A signed-in client reads `GET /api/character` returning `{choices:[{id,archetype,variant,portrait,veteran_portrait}],selected_id,rank}`. Each portrait URL points to a bundled WebP. The eight seeded choices span four archetypes and two variants (`Male` and `Female`). The picker, account portrait and route marker use the catalog display name. The four names are Stack Tracer, Bug Wrangler, Pager Tamer and Git Archaeologist. IDs and portrait paths stay stable across display-name changes. On upgrade, a signed-in learner sees the new name with the same saved character and unlock time. A null selection opens onboarding. `PUT /api/character` accepts `{character_id}` and returns the same representation. An unknown choice is a 400 and a stale account assertion is a 409. Both routes use the current session. Rank contains `{tier,points,next_tier,next_at}` from the existing scoring rules applied to the highest-scoring route owned by this account. No routes means zero points. A change of portrait preserves rank.

At Epic, the same character puts on a veteran uniform. Epic, Legendary and Mythic use the veteran portrait, each with its own rank insignia. Earlier ranks use the starting uniform. The account response includes the currently earned uniform as `rank.veteran_uniform`.

All six ranks reuse the character’s starting face and hair. At Epic the clothing and equipment can change. Each rank has a distinct illustrated backdrop and frame silhouette, visible in the header, picker and rank summary. The named rank and insignia remain visible on small screens and with reduced motion.

A signed-in developer previews the selected character and current account rank before the first save. Confirmation applies that choice and resumes the pending map or saved route. The picker names the pending map. A failed load offers Retry. A failed save keeps the candidate and pending map. A later character edit can be cancelled. Saving a portrait refreshes other open tabs of the same account while preserving their route edits. An untouched first-choice tab continues with that saved character. A tab with a candidate can keep it or continue with the saved character. Undoing practice below a rank threshold restores the prior uniform, backdrop and frame when no other owned route sustains the rank.

## Public landing and account forms

Activating **Browse learning maps** or **Learning maps** brings the directory heading to the top of the viewport and shows map cards on desktop and phone. A visitor can open a card and see its ordered practice route before signing in. The directory link also works when opened directly.

A signed-out visitor can browse maps without an account, or sign in from the header. Saving a map carries its destination through registration and character selection. Registration checks the display name, email, password and confirmation before sending a request. Show a field-specific message and focus the first invalid input on submission. Send the name, email, password and password confirmation to the registration endpoint. The Rust handler continues to validate the submitted fields. Sign-in and developer switching require email and password. Closing the form clears password entries.

The landing page includes a local pixel-art illustration and self-hosted icons. Ambient movement respects reduced-motion settings and can be paused. At phone widths, the page fits without horizontal scrolling and the next exercise on a saved route stays within reach.

With motion enabled, a visitor can see cinders rise above the engine and loose pixels drift in the black space around the directory. The background still moves after the hero scrolls away. Compare two frames one second apart in an exposed gutter. Pause freezes the field, and a reduced-motion preference shows a still scene from the first paint.

## Returning to practice

### Practice the latest misconception

On an unresolved knowledge check, **Get practice for this check** uses the signed-in learner’s latest wrong choice for that skill. Each of the 48 seeded wrong choices has a distinct exercise and observable success check. Supply that exercise and check to the model and serve them directly when the model is unavailable. Keep answer keys, other choices and account identifiers out of the prompt. An older miss without choice evidence still gets station practice. A pass ends eligibility. The existing coach HTTP contract and source labels apply. Asking for practice must preserve attempts, XP and route version. On a phone, miss Inventory API’s API check with “The request method”, ask for practice, then repeat with “The response Content-Type header” and compare the two tasks with Ollama offline.

### Preview an edit to a saved route

In the starting-point editor, **Preview changes** shows which stations enter or leave, which completed work remains or returns, and the remaining minutes before and after. The saved route stays visible until **Rebuild route** succeeds. Both editions expose read-only `POST /api/profiles/{id}/preview` with the same `{version,profile}` body and proposed snapshot shape as a successful profile update, retaining the saved version. Use the same Rust planner and stored completed skills as save. Invalid drafts return 400, a stale version returns 409, and unavailable or unowned routes return 404. Hosted access requires a session. Previewing creates no activity, XP or revision. Editing the draft invalidates any previous preview, including an in-flight response. Cancel, failed preview and failed save leave stored progress intact. On a phone, finish API, rate SQL Familiar, preview and cancel, then repeat and save. Verify PostgreSQL and the completed API station remain, SQL drops out, and the saved route matches the preview.

The last deliberate navigation wins. A delayed saved-route read may change the screen or remembered route only while its account and navigation are current. On a phone, a saved route offers **Continue practice** in the first viewport. It opens and focuses the first unfinished exercise even if the learner inspected a later station. A finished route offers review.

After a missed knowledge check, the hosted client can request `POST /api/profiles/{id}/coach?skill_id={station}`. The signed-in owner must have that station on the route and an unresolved miss for its check. An unavailable route or station returns 404. A check without an unresolved miss returns 409. Success returns the existing exercise, check and source fields. Model failure returns a lesson-based exercise. Asking for help leaves attempts, self-ratings, practice and XP unchanged. Omitting the query keeps the next-station coach.

The hosted starting-point editor lists owned routes. A read-only preview at `POST /api/profiles/{id}/starting-skills` accepts the draft's `goal_id`, `added` and `excluded`. It returns source ratings as `{skills:[{id,level,coverage}]}`. Coverage is `met`, `needs_practice` or `outside_route`, using the Rust planner's target and prerequisite rules. Unknown destinations and invalid overrides return 400, signed-out requests 401, and unavailable source routes 404. The learner selects skills and applies them to the draft. Existing draft ratings take precedence. Saving the new route uses the usual create request. The source stays independently editable. Practice, XP, experience, route overrides and account credentials do not transfer.

## From the first search to a completed exercise

After a successful rebuild, Route changes names previously completed stations that left the route and points to their saved practice in the skill journal. It names returning stations that are already complete and shows current-route XP before and after when the total changes. Exclude a completed API station from Inventory API, reload, then include it again. The route should go from 25 to 0 to 25 XP with one recorded completion. Removing an unfinished station creates no claim of saved practice. A failed or stale save must not show a new change summary.

| Step | Learner flow | Acceptance |
|---|---|---|
| Discover a map | Search for “React developer” and open Frontend Developer. Share the preview or go Back. | All words must match somewhere across the searchable map details and skills, in any order and case. Category still applies. The public URL uses `map` for the goal ID and may include `q` and `category`. A fresh visit opens the preview without authentication. Back restores the filters and the opener's keyboard focus. Forward reopens it. Unknown map IDs leave a usable directory. |
| Understand a missed check | Try each wrong choice on the API question. Read the hint and try again or ask the coach. | Each wrong choice on all 24 seeded checks has its own explanation. The existing attempt response returns only the selected choice's feedback. The lesson and a failed attempt do not reveal the answer key. Incorrect attempts cannot complete a station or earn XP. |
| Finish practice | Pass a check, finish the exercise, then mark its station done from beside the result. | The result explains what earns XP. The completion control uses the existing versioned write and step eligibility. A passed check alone leaves route progress unchanged. A repeat visit or repeated action cannot award the practice twice. |
| Revisit evidence | Open the journal after a replan removes a passed station. | The hosted journal includes `passed_checks: [{skill_id, attempts, passed_at}]` across the signed-in account, most recent pass first. The existing owner check and status codes apply. The route's displayed XP is labeled as current-route XP. Earlier passed checks and retained practice remain findable. Offline journals can omit the field. |
| Understand comparison | Open the comparison for a saved map before or after joining. | Explain who counts, how each developer's best eligible route is scored, what survives replanning, how ties count and when a comparison appears. Keep individual peers private. |

## Try a route, take your place and recover an account

1. **Try a route before signup.** Open a public map to see its ordered stops and total practice minutes. Toggle a starting skill and see both update from the Rust planner. `POST /api/maps/{id}/preview` takes `{skills:[{id,level}]}` and returns `{steps,total_minutes}`. Unknown maps return 404 and invalid ratings return 400. Previewing writes no profile or XP. On Inventory API, knowing SQL at Familiar removes that prerequisite and leaves PostgreSQL. Reversing the choice restores the original route. Saving carries the chosen ratings through registration or sign-in, character selection and the starting-point editor. Keep draft skills out of shared URLs and clear them when switching accounts.
2. **Read the railway map.** Target stations have a larger station sign and say “Target”. Supporting stops say “Prerequisite”. Derive these roles from the selected goal, including explicit learner additions. The current stop has a labeled amber signal. On a phone the track reads top to bottom and Continue practice stays within reach. Keyboard users can inspect each stop.
3. **See what completion changes.** The selected character marks the next unfinished station. Passing a check stamps the check in place. A confirmed practice save stamps the completed station and moves the character to the next stop, or shows arrival on a finished route. Reopening, undoing and replanning show the server's current position. Failed writes keep the old position. Reduced motion gives the same final state immediately.
4. **Submit an account form.** Registration requires display name, valid unique email, password and `password_confirmation`. Use 8–128 Unicode characters for a new password, allow passphrases, keep the existing 60-character name and 254-byte email bounds. Check every field on submission. Show field messages together and focus the first invalid input. A pristine form shows no password-length hints. Require a valid email and nonempty password for sign-in. Field validation returns HTTP 422 with `{error,errors:{field:[message]}}`. Wrong sign-in credentials produce one generic 401. Confirmation is required by the server for registration and reset.
5. **Recover an account.** A signed-out learner follows Forgot password, enters their email, receives a single-use link and chooses a new confirmed password. `POST /api/auth/forgot-password` takes `{email}` and returns the same accepted message for registered and unregistered addresses. `POST /api/auth/reset-password` takes `{token,password,password_confirmation}`. Links use the configured application origin and a `#reset-password=<token>` fragment. The browser removes it from the address bar. Store only token digests with a one-hour expiry. A successful reset consumes the token, revokes existing sessions and returns the learner to sign-in. Replaced, reused or expired links offer a fresh request. Test the delivered message in a local development mailbox and document how to configure authenticated SMTP for deployment.

## Find the first practice session

A first-time visitor can tell what a map contains, try a starting skill and identify when the route will be saved. The preview puts the practice route before optional credentials. A learner who registers from a map sees the destination through character selection and can build a route with the selected skills or start with none. A returning learner can find their saved route and its next exercise. The exercise explains when to record practice and where a quiz result goes.

All eight railway characters are adults aged 20–25 in both uniforms. The same account choice appears in the picker, header and on the track. Promotions change the uniform, setting and frame while preserving the character’s face and hair. At a 320-pixel phone width the confirmation button stays visible while the learner browses the portraits. Verify every portrait pair, keyboard operation, and the full journey on a phone.

Each map description names a concrete outcome from its exercises, and catalog updates preserve operator-edited descriptions.

## View and edit your account

Account progress includes a count of saved routes and the number of distinct skills with recorded practice across those routes. Practicing the same skill on two routes counts once. A new account shows zero for both. The authenticated character response carries these as `progress: {saved_routes, practiced_skills}` alongside the rank.

Open **View account** from the signed-in header to see your name, email, saved portrait, account rank, points and next rank. Return to your previous screen with your route or draft intact. Edit your display name and sign-in email. Changing email requires your current password. The signed-in `PATCH /api/auth/me` accepts `{name,email,current_password?}`, returns `{user}`, and uses the existing 422 field errors for invalid details, an unavailable address or an incorrect password. Session ownership and origin checks apply. Changing email invalidates pending password resets.

Your first character choice is available immediately. Each successful change of character, including the first selection, starts a 48-hour wait. Existing selections with no recorded change time can change once immediately. Reading or confirming the same character leaves the deadline alone. `GET` and `PUT /api/character` return `change_available_at` as a UTC timestamp or null. During the wait a different valid choice returns 409. Show the unlock time in the learner’s local time and allow changes at the deadline. Check concurrent writes, old accounts, independent accounts, reloads and the phone account journey.
