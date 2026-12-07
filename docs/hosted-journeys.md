# The account edition

## Browse, save, return

A visitor opens a public map directory on a phone or desktop. Each map names the destination, shows the target skills and counts distinct accounts with a saved route on that map. An empty map shows zero. A visitor can explore it before choosing to save.

Saving opens registration or login and keeps the chosen map. Registration asks for a display name, email and password. After sign-in the developer records their starting skills and saves the route. A returning developer can reopen their saved maps on another device. Signing out clears private data from the screen. Each account owns its profiles, journal, practice and coaching requests.

On a station, open an official learning resource, practice and try a short knowledge check where available. The skill record distinguishes a self-rating, completed practice and a passed check. A credential track links to its issuer, shows preparation milestones and lets the learner record an award themselves. The issuer decides whether to grant a certificate. Reduced motion, keyboard navigation and a 320px viewport are acceptance cases.

### Switch developer accounts

Choose **Switch developer** while signed in, then enter the other developer’s email and password. A cancelled or unsuccessful sign-in keeps the current session and route. A successful sign-in replaces this browser’s session in PostgreSQL, clears the previous workspace and opens the new developer’s saved maps. The header shows the registered display name, including when the account has no maps. Other tabs in this browser follow the change. Other devices keep their own sessions.

**Saved routes** opens routes belonging to the current account. The offline edition calls its picker **Saved profiles**. A saved route without a name uses the account owner’s display name. An unnamed offline profile appears as **Unnamed profile**. Numbered labels distinguish duplicate entries.

## Delivery through 9 December, 09:00 CET

1. **7 December, accounts and maps.** Run PostgreSQL with Docker, publish map counts, register and log in with revocable sessions, save a map and reopen it on a second device. Prove that two accounts cannot read or edit one another’s data.
2. **8 December, practice and credentials.** Link the curriculum to primary sources, check answers on the server, persist evidence and track credential preparation. Exercise the real database in CI and check the mobile flow.
3. **Before submission.** Test a clean Compose startup, a database restart and the coach fallback. Run Rust and npm dependency audits and record the account edition end to end. Review the recording and submission materials against all five challenge capabilities.

## HTTP contract

The Postgres edition preserves the profile, progress, journal and coach response shapes in the core spec. All profile routes require the session owner. New public routes are `GET /api/maps` returning `{maps:[{goal_id,developer_count}]}` and `GET /api/auth/me` returning `{user:null}` or `{user:{id,name,email}}`. Registration and login use JSON POSTs under `/api/auth/register` and `/api/auth/login` and return the signed-in user in the same envelope. Logout uses `POST /api/auth/logout`. Browser mutations send `X-Switchyard-Request: 1`. The server checks the configured browser origin and grants access from an opaque HttpOnly session cookie.

An authenticated profile has one current destination. Counts include an account once per destination even if it saves two profiles for that map. Counts update after a successful save or replan. Only aggregate counts are public.

## Bring a credential and compare progress

A learner whose certification is outside the curated tracks can add its name, issuer and HTTPS page to their own portfolio, track preparation and record an award. On a second device the same account sees it again. Another account sees only the shared issuer catalog and its own entries. User-supplied links open only after a deliberate click.

From a saved route, a learner can opt into a score comparison with other participating accounts on that destination. Participation defaults to off. The service compares each account’s highest profile score on that map, once per account, and excludes the learner’s own account. Five other participating accounts unlock the percentage. Ties count as peers. Opting out removes the account from the comparison. The public directory’s participation count continues to measure distinct accounts with a saved map.

## What to add after this release

| Idea | Useful first flow | Evidence that would justify shipping it |
|---|---|---|
| Weekly practice budget | Enter minutes available this week, split a long station into sessions and resume after a missed day. | The next session fits the budget and rescheduling preserves completed work. |
| Evidence attached to a skill | Add a link to a public example with a note about what it demonstrates. | It follows the skill across maps and is visible only to its owner until deliberately shared. |
| Account recovery | Request a one-time reset link and revoke prior sessions after setting a new password. | Delivery, expiry, links used twice and account enumeration have acceptance tests against a test mail service. |

The current release already supports reading material, graded practice checks, two curated credential tracks, personal credentials and saved milestones. These follow-ups extend those records when learners need scheduling, evidence sharing, more issuers or account recovery.

## Standing and learning endpoints

For a signed-in developer, `GET /api/maps/{goal_id}/standing` reads map comparison settings and `PUT` saves `{participating: true|false}`. The response contains participation, peer count, best personal score and the percentage of peers strictly below it. The percentage is null below the minimum cohort or while opted out. Removing the final saved route from that destination clears consent.

`GET /api/learning/skills/{id}` returns station materials and any question. `POST /api/learning/skills/{id}/attempt` grades a submitted choice and saves the result for that account. The learning catalog lists shared credential tracks and the learner’s private additions. Preparation and a self-reported award have separate controls.

## Choose a character

After registration, pick a Cartographer, Mechanist, Signal Keeper or Archivist. Each has two portraits, one man and one woman. Confirm the portrait to continue to the map you were saving. Returning accounts without a character get the same choice. A developer can change their portrait later and keep all their progress.

The character belongs to the account. Its uniform carries the rank of the developer’s highest-scoring saved route. A new account starts at Common. The portrait’s setting and frame change at every rank. At Epic the character earns a veteran uniform and keeps the same face and hair. Legendary adds a crown insignia and Mythic adds a sunburst. Opening a different route keeps the character’s account rank visible alongside the route’s own skills and progress. Switching accounts also switches characters.
