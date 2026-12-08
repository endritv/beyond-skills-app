# The account edition

## Browse and save a map

From the landing page, go straight to the map directory and explore a destination before creating an account. The header gives returning learners a direct sign-in. The footer links to the project and the top of the page. Keyboard navigation and reduced-motion preferences apply throughout.

1. Explore a map in the public directory. The preview shows the practice stops and estimated time. Below the route you can open **External credentials** or see how many developers have saved the map. Open **Try starting skills** and rate a skill to see how the stops and minutes change. Choose **Use this map** to take those ratings into setup.
2. Sign in or create an account with a display name and email. Enter your password twice. If you submit an incomplete form, the first field needing attention gets focus and each error appears beside its field. Switchyard keeps the map you chose while you sign in.
3. If your account has no character, the picker names the map you are saving. Preview a character and confirm it. The starting-point editor then opens on the map you picked. Review your experience and ratings, or choose **Start with no rated skills** to clear them. **Build route** saves the route to your account.

Try searching for **React developer** under Roles. Frontend Developer matches because its title includes “developer” and one of its target skills is React. Open the preview and use **Map preview link** to share the public destination. Back takes you to the same filters and returns keyboard focus to the map you opened.

A returning account without a saved character sees the same picker. With no pending map, Switchyard reopens the remembered route when available or shows the directory with the account’s saved routes. Open **Saved routes** to resume a route from this browser or another device. A route without its own name uses the account’s display name. Numbered labels distinguish duplicate names.

## Return to practice or start another map

On a saved route, phone users can choose **Continue practice** to open the first unfinished station. Focus lands on the exercise and the next Tab reaches its completion control. After a missed check, choose **Get practice for this check** for a task on that topic. Returning to the station restores the offer until you pass. You can still review a fully completed route.

On the railway, larger stations mark target skills and smaller stops mark prerequisites. The amber signal and your character show the next stop. Finishing practice moves the character. Passing a check stamps that skill while your character stays put. Reduced motion shows the new position immediately.

Each wrong choice on a seeded check has a hint about that answer. When you pass, finish the exercise and choose **Record practice completion** to earn the station's XP. Find your passed checks in **Skill journal**, including checks from skills that a later route edit removed. **Current route XP** counts completed stations on the route you are viewing.

When building a second map, open **Reuse my starting skills**. Pick a saved route and review the ratings that meet a requirement, need more practice or fall outside the new route. Clear any skills you want to leave behind and choose **Use selected skills**. Existing ratings in the draft keep their levels. **Build route** saves the new starting point. **Back to maps** discards the draft.

## Choose or change your character

The Stack Tracer, Bug Wrangler, Pager Tamer and Git Archaeologist each have a male and a female portrait. All eight workers are adults aged 20–25. Select a portrait to preview it at your current account rank and see the score needed for the next tier. Choose **Confirm character** to save it. If the choices fail to load, choose **Retry characters**. If the save fails, your choice stays selected so you can confirm again.

Open **View account** to see your saved portrait, rank points and the next rank. Edit your display name or sign-in email there. Enter your current password when changing your email. Close the account view to return to the route or draft you were working on.

Choose **Change character** to preview other portraits. After you save a character, you can pick a different one 48 hours later. The picker shows the unlock time in your local time zone. Close or Escape leaves the current choice in place. Saving a new character updates your portrait in other open tabs of this account and keeps route edits open.

During the required first choice, **Switch developer** and **Sign out** are available. If another tab makes the first choice, an untouched picker continues automatically. If you were previewing someone else, choose **Use saved character** to continue with the portrait saved in the other tab.

Use Tab to move between controls and the arrow keys to move among portraits. Each choice has a text label, and the rank appears in text beside its artwork. The picker fits a 320px viewport and keeps the same controls available with touch and reduced motion.

## Account rank and route progress

The character’s rank comes from the highest score among your saved routes. Completing a skill adds four practice points to that route’s rank, and each recorded proficiency level adds one point per level. Route XP stays visible on the map and measures completed practice time at one XP per estimated minute. Opening a route with a lower score shows that route’s own progress and rank alongside the account rank in the header.

| Rank | Points | Character artwork |
|---|---:|---|
| Common | 0 | Rail yard, square frame and bar |
| Uncommon | 6 | Woodland, notched frame and chevron |
| Rare | 15 | Mountain pass, chamfered frame and diamond |
| Epic | 30 | Crystal valley, stepped frame and trident |
| Legendary | 50 | Golden station, ridged frame and crown |
| Mythic | 75 | Aurora, beacon frame and sunburst |

The veteran uniform starts at Epic. The face and hair stay consistent across ranks. At Mythic the picker displays **Highest rank**. Undoing practice or lowering a skill level can lower the account rank when the highest route score drops below its threshold. The portrait reflects the resulting rank, including the starting uniform below Epic.

### Switch developer accounts

Choose **Switch developer** and enter the other developer’s email and password. Closing the sign-in form or submitting incorrect credentials leaves the current account in place. A successful switch clears the previous workspace and loads the other developer’s display name, character and saved routes. Other tabs in this browser follow the change. Other devices keep their own sessions.

**Sign out** returns to the public directory and clears the account’s portrait and private data from the screen. For local profiles and route progress without an account, see the [offline workflow](user-flows.md).

## Delivery through 9 December, 09:00 CET

1. **7 December, accounts and maps.** Run PostgreSQL with Docker, publish map counts, register and log in with revocable sessions, save a map and reopen it on a second device. Prove that two accounts cannot read or edit one another’s data.
2. **8 December, practice and credentials.** Link the curriculum to primary sources, check answers on the server, persist evidence and track credential preparation. Exercise the real database in CI and check the mobile flow.
3. **Before submission.** Test a clean Compose startup, a database restart and the coach fallback. Run Rust and npm dependency audits and record the account edition end to end. Review the recording and submission materials against all five challenge capabilities.

## HTTP contract

The Postgres edition preserves the profile, progress, journal and coach response shapes in the core spec. All profile routes require the session owner. New public routes are `GET /api/maps` returning `{maps:[{goal_id,developer_count}]}` and `GET /api/auth/me` returning `{user:null}` or `{user:{id,name,email}}`. Registration and login use JSON POSTs under `/api/auth/register` and `/api/auth/login` and return the signed-in user in the same envelope. Logout uses `POST /api/auth/logout`. Browser mutations send `X-Switchyard-Request: 1`. The server checks the configured browser origin and grants access from an opaque HttpOnly session cookie.

An authenticated profile has one current destination. Counts include an account once per destination even if it saves two profiles for that map. Counts update after a successful save or replan. Only aggregate counts are public.

## Bring a credential and compare progress

Open a station for an official resource and, where available, a knowledge check. The station shows your self-rating, completed practice and check result separately. Each account owns its routes, journal, practice and coaching requests.

A learner whose certification is outside the curated tracks can add its name, issuer and HTTPS page to their own portfolio, track preparation and record an award. On a second device the same account sees it again. Another account sees only the shared issuer catalog and its own entries. User-supplied links open only after a deliberate click.

From a saved route, a learner can opt into a score comparison with other participating accounts on that destination. Participation defaults to off. The service compares each account’s highest profile score on that map, once per account, and excludes the learner’s own account. Five other participating accounts unlock the percentage. Ties count as peers. Opting out removes the account from the comparison. The public directory’s participation count continues to measure distinct accounts with a saved map.

## What to add after this release

| Idea | Useful first flow | Evidence that would justify shipping it |
|---|---|---|
| Weekly practice budget | Enter minutes available this week, split a long station into sessions and resume after a missed day. | The next session fits the budget and rescheduling preserves completed work. |
| Evidence attached to a skill | Add a link to a public example with a note about what it demonstrates. | It follows the skill across maps and is visible only to its owner until deliberately shared. |


The current release supports reading material, graded practice checks, issuer credentials matched to route skills, personal credentials and saved milestones.

## Standing and learning endpoints

For a signed-in developer, `GET /api/maps/{goal_id}/standing` reads map comparison settings and `PUT` saves `{participating: true|false}`. The response contains participation, peer count, best personal score and the percentage of peers strictly below it. The percentage is null below the minimum cohort or while opted out. Removing the final saved route from that destination clears consent.

`GET /api/learning/skills/{id}` returns station materials and any question. `POST /api/learning/skills/{id}/attempt` grades a submitted choice and saves the result for that account. In a map preview, open **External credentials** to see which skills each issuer assesses. Changing your starting levels updates the list. On a saved route, preparation and a self-reported award have separate controls. If a rebuild removes a matching skill, your saved milestones remain under **Other tracked credentials**.

## Acceptance coverage

After a missed check, select **Get practice for this check**. Try two different wrong choices on the same question. Each opens an exercise about the latest choice and tells you how to check the result. When Ollama is unavailable, the heading reads **Built-in practice**. A miss recorded before this feature uses the station exercise until the learner tries the question again.

To try an edit, open **Edit starting point**, change a skill level and select **Preview changes**. Compare the saved and proposed practice time, the affected stations and any completed work. **Cancel edits** discards the draft. **Rebuild route** saves it. The preview and save use the same Rust planner. [Mobile journeys](../tests/hosted-browser.test.mjs)

| Journey | Checks |
|---|---|
| First choice and reopening | Phone tests cover all eight portraits, first-choice preview, retry after a failed load or save, and a pending map through registration and reload. They also cover onboarding for a returning account with a saved route. The same journeys exercise keyboard and touch controls, reduced motion and a 320px viewport. [Hosted browser tests](../tests/hosted-browser.test.mjs) |
| Character changes and rank | The hosted suite checks cancelling an edit, updating a second tab, the six rank renderings, and a station completion followed by undo across the Epic threshold. The router test covers selection persistence, account ownership and score boundaries. [Hosted browser tests](../tests/hosted-browser.test.mjs) · [Hosted router tests](../tests/hosted.rs) |
| Private data and practice | Hosted tests cover browser account switching, cross-device return, sign-out, learning evidence and credential ownership. [Hosted browser tests](../tests/hosted-browser.test.mjs) · [Learning router tests](../tests/learning.rs) |
