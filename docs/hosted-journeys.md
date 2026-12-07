# The account edition

## Browse, save, return

A visitor opens a public map directory on a phone or desktop. Each map names the destination, shows the target skills and counts distinct accounts with a saved route on that map. An empty map shows zero. A visitor can explore it before choosing to save.

Saving opens registration or login and keeps the chosen map. Registration asks for a display name, email and password. After sign-in the developer records their starting skills and saves the route. A returning developer can reopen their saved maps on another device. Signing out clears private data from the screen. Each account owns its profiles, journal, practice and coaching requests.

On a station, open an official learning resource, practice and try a short knowledge check where available. The skill record distinguishes a self-rating, completed practice and a passed check. A credential track links to its issuer, shows preparation milestones and lets the learner record an award themselves. The issuer decides whether to grant a certificate. Reduced motion, keyboard navigation and a 320px viewport are acceptance cases.

## Delivery through 9 December, 09:00 CET

1. **7 December, accounts and maps.** Run PostgreSQL with Docker, publish map counts, register and log in with revocable sessions, save a map and reopen it on a second device. Prove that two accounts cannot read or edit one another’s data.
2. **8 December, practice and credentials.** Link the curriculum to primary sources, check answers on the server, persist evidence and track credential preparation. Exercise the real database in CI and check the mobile flow.
3. **Before submission.** Test a clean Compose startup, a database restart and the coach fallback. Run Rust and npm dependency audits and record the account edition end to end. Review the recording and submission materials against all five challenge capabilities.

## HTTP contract

The Postgres edition preserves the profile, progress, journal and coach response shapes in the core spec. All profile routes require the session owner. New public routes are `GET /api/maps` returning `{maps:[{goal_id,developer_count}]}` and `GET /api/auth/me` returning `{user:null}` or `{user:{id,name,email}}`. Registration and login use JSON POSTs under `/api/auth/register` and `/api/auth/login` and return the signed-in user in the same envelope. Logout uses `POST /api/auth/logout`. Browser mutations send `X-Switchyard-Request: 1`. The server checks the configured browser origin and grants access from an opaque HttpOnly session cookie.

An authenticated profile has one current destination. Counts include an account once per destination even if it saves two profiles for that map. Counts update after a successful save or replan. Only aggregate counts are public.
