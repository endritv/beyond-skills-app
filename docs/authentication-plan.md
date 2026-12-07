# Private accounts for a hosted Switchyard

Historical proposal. D8 superseded the proposed OpenID Connect flow when the developer requested name, email and password registration. The account edition now uses PostgreSQL, salted Argon2id and revocable browser sessions. For the shipped behavior, read the [account journeys](hosted-journeys.md) and [deployment guide](deployment.md).

## What a developer should experience

- **First visit.** Browse destinations, then choose **Sign in to save a path**. After sign-in, return to the chosen destination, create a profile and save the first route. Cancelling sign-in returns to the catalog without creating a profile.
- **Return on another device.** Sign in with the same identity to see your profiles. Pick one to reopen its goal, skill levels, completed stations and dated journal. You can keep a second profile for another learning goal.
- **Shared computer.** Sign out to end the session and clear the displayed route, cached profile selection and journal. The next person starts with their own roster. Revisiting a private link while signed out prompts for sign-in.
- **Session expires mid-exercise.** Show that the completion still needs saving. After sign-in, reload the current revision and let the same learner confirm the change. A different account opens its own roster and discards the pending action.

## Implementation order

| Slice | Work in Rust and the browser | Acceptance check |
|---|---|---|
| 1. Set the deployment boundary | Keep local mode loopback-only. Select hosted mode explicitly with a separate SQLite database, an HTTPS origin and identity-provider settings. Refuse to start when hosted configuration is incomplete or the database belongs to local mode. | The offline demo still works. A hosted instance with a missing setting exits before serving requests. |
| 2. Establish identity | Use one OpenID Connect provider and its authorization-code flow with PKCE. Axum handles the callback. Validate state, nonce, issuer, audience, signature and expiry with a maintained OIDC library. Identify an account by its unique issuer and subject. | A first sign-in creates one account. A return visit reopens it. A cancelled, expired or replayed callback creates no session. |
| 3. Establish the session | Issue a new opaque session ID after login. Store its digest and expiry server-side and send the ID in a Secure, HttpOnly, SameSite=Lax host-only cookie. Set idle and absolute expiry. Use POST for logout, revoke the session on the server and clear the cookie. Protect writes with a CSRF token and an origin check. Keep credentials out of logs and browser storage. | A signed-out or expired session gets 401. Logout revokes the session across tabs. A cross-origin write leaves SQLite untouched. |
| 4. Enforce ownership | Give each hosted profile a required account foreign key. Derive the owner from the session at creation. Scope roster, profile, progress, journal and coach queries to that account in the store. Check access before a model call, rate-limit coaching per account and retain revision checks and journal transactions. | Two accounts may use the same profile name. Neither can list, read, change or request coaching for the other’s profile. Requests for another owner’s ID and a missing ID both return 404. |
| 5. Connect the interface | Add sign-in, sign-out, a private roster and the expired-session flow. Fetch personal data after session verification and mark personal responses and session endpoints as non-cacheable. Keep the public stack catalog available while signed out. | Run the four user flows above in Chromium, including Back after sign-out, two browser contexts and a switch of accounts on the same device. |

The identity flow follows [OpenID Connect Core](https://openid.net/specs/openid-connect-core-1_0.html) and the [OAuth security best current practice](https://www.rfc-editor.org/rfc/rfc9700.html). The session and ownership checks follow the [OWASP session guidance](https://cheatsheetseries.owasp.org/cheatsheets/Session_Management_Cheat_Sheet.html) and [authorization guidance](https://cheatsheetseries.owasp.org/cheatsheets/Authorization_Cheat_Sheet.html).

## Existing progress and rollout

The demo compares rank scores across the local roster. For the first hosted release, limit that query to profiles owned by the signed-in account and label the group “your other profiles.” A cross-account leaderboard would need its own participation and privacy design.

Start the hosted pilot with an empty database. Each existing local profile stays on its original machine with its full history. Its display name, browser selection and profile ID establish no ownership. If a learner later needs an import, an operator must verify the owner separately, take a backup and transfer the profile and journal together in one transaction. Check the resulting skill levels, completions, journal order and revision before handing it over.

Keep the hosted instance private until router tests against real SQLite cover every personal endpoint with two accounts. Run browser tests with a local test identity provider in CI, then exercise one real sign-in and a provider outage in staging. During an outage the catalog stays available and sign-in offers a retry. If a release fails, take the hosted instance offline and restore the verified hosted backup before reopening it.
