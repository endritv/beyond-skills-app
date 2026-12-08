# Work log

| About this build | Choice |
|---|---|
| Stack | Rust |
| Interface | Browser and JSON API |
| Coding agents | Codex with GPT-6.2 Astra managing four GPT-6.2 Sol workers on low reasoning |
| LLM used in the agent feature | Qwen2.5 3B through local Ollama |
| Extensions | Keyboard-navigable quest map, reversible XP, local profile roster, cross-stack skill journal, route changes and stale-tab recovery |

## D1. Ship a local Rust application

- **When** Day 4, December 7
- **Area** Architecture and workflow
- **Context** One developer has two days to deliver a runnable demo in an assigned stack.
- **Options considered** Separate frontend and API builds, or one executable serving both.
- **Choice** Axum serves an embedded browser interface. A written HTTP contract lets four workers build against the same examples.
- **Why** Reviewers can run one command. A small browser client can use standard controls and keep business rules in Rust.
- **Agent's role** The developer chose Rust and the agent team size. The manager chose the module boundaries and owns integration.
- **Commits** `66d087a`, `a51928c`, `1e0757f`, `f3dc5f6`, `a2ad589`.
- **Looking back** Revisit the frontend build if the app gains several editing screens.

## D2. Keep plan and progress independent

- **When** Day 4
- **Area** Domain and persistence
- **Context** A learner may remove a skill and add it back after changing their goal.
- **Options considered** Store a generated checklist per revision or compute the plan from the graph and retain completed skill IDs.
- **Choice** Traverse the curated targets and graph ancestors in Rust. SQLite stores the profile and completions. A version check rejects stale edits.
- **Why** The path has a reproducible order, and a returning skill recovers its progress. One local database is enough for the demo.
- **Agent's role** The planner and service workers implement the shared contract. The manager checks it across requests and process restarts.
- **Commits** `66d087a`, `31aa416`, `a51928c`, `1e0757f`, `ebc6d4d`.
- **Looking back** Treating a taxonomy parent as a foundation is an editorial choice. New destinations need a curriculum review.

## D3. Give the coach one exercise at a time

- **When** Day 4
- **Area** Agent feature
- **Context** A model can adapt practice to a learner's experience, but the demo must survive an unavailable model.
- **Options considered** Generate the full path in a model call, or ask for one exercise and an observable success check.
- **Choice** The coach sends structured context to Ollama. The learner sees whether the result came from the model or the built-in exercise.
- **Why** Local inference needs no API key and can run offline after setup. The model download adds a setup step.
- **Agent's role** The coach worker owns model I/O. The manager verifies failure and success independently.
- **Commits** `66d087a`, `3acf692`, `a51928c`, `1e0757f`, `8b88d6b`, `b3410ff`.
- **Looking back** The 0.5B model echoed the built-in task in a live test. With the revised prompt, 3B asked the learner to look up a missing product and compare the JSON response to their API contract. We chose 3B for the demo.

## D4. Make the learning route playable

- **When** Day 4
- **Area** Interface
- **Context** After the first browser tests, the developer asked for a vintage game feel, smooth motion and a map they could explore.
- **Options considered** Keep a scrolling checklist, or let learners inspect checkpoints on a route and earn XP for actual practice.
- **Choice** Make each checkpoint a keyboard-accessible control. Show its task, its place on the route and points derived from saved progress. Honor reduced motion.
- **Why** Learners can explore a later skill without losing their place. Deriving XP from completion keeps undo and replays consistent.
- **Agent's role** The developer supplied the references. The manager added interaction criteria and brought the same frontend worker back to implement them.
- **Commits** `f3dc5f6`, `ebc6d4d`.
- **Looking back** The accessibility check caught station labels that differed from their visible names. We fixed the buttons and checked map navigation, phone layout, reduced motion, and XP after undo.

## D5. Keep a skill record for each local developer

- **When** Day 4
- **Area** Product and persistence
- **Context** A learner could resume one browser profile, but could not find another saved developer or see when a skill changed.
- **Options considered** Add accounts and cloud sync, or name the local SQLite profiles and keep a dated journal beside them.
- **Choice** The local roster reopens existing profiles. The journal records actual changes in the same transaction as the saved profile. Completions and self-rated proficiency remain separate.
- **Why** A developer can switch stacks, inspect earlier practice and share a local installation. Anyone with access to that running installation can use the roster.
- **Agent's role** The developer requested flows before implementation. The manager specified the return visit, migration and undo cases before assigning work.
- **Commits** `6deabaa`, `3216a6c`, `6d1ec45`, `128631f`, `5b5b359`.
- **Looking back** A concurrent edit could land between loading a route and loading its journal. Returning a revision from both reads lets the interface detect that case. A browser test now reproduces it.

## D6. Require accounts before shared hosting

- **When** Day 4
- **Area** Access to developer profiles
- **Context** The local roster lets anyone using the installation open a developer’s skill history.
- **Options considered** Require sign-in for the demo, keep a single shared roster everywhere, or introduce accounts for the hosted service.
- **Choice** Keep the demo on loopback. Plan sign-in and owner-scoped access as prerequisites for hosting.
- **Why** Judges can run all five capabilities offline. A developer who returns to a hosted installation should see only their own profiles and progress.
- **Agent's role** The manager documented four user journeys and the checks each implementation slice must pass. [Authentication plan](../docs/authentication-plan.md)
- **Commits** Find this plan with `git log --grep='Decision: D6'`.

## D7. Rank saved practice and skill levels

- **When** Day 4
- **Area** Progress and feedback
- **Context** The developer requested named tiers, promotion animations and a percentile.
- **Options considered** Rank route XP, rank self-assessments alone, or combine completed practice with recorded skill levels across goals.
- **Choice** Count each completed skill once and include its recorded level if present. Compare scores against other local profiles once five peers exist. Equal scores share the same standing.
- **Why** Changing destinations preserves the rank. The local roster gives us a real comparison group whose size we can show.
- **Agent's role** The manager specified the flows, score and ties before assigning implementation and tests.
- **Commits** Find the related changes with `git log --grep='Decision: D7'`.
- **Looking back** The badge can sit above the visible area when a learner finishes an exercise. A short promotion notice now reaches them there. The phone tests also exercise the final promotion from Legendary to Mythic by editing a saved skill.

## D8. Put saved maps behind accounts

- **When** Day 4
- **Context** Developers asked to browse maps before registering, see real participation counts and resume private progress on another device.
- **Choice** Use Axum with PostgreSQL, unique account counts and owner-scoped queries. Use salted Argon2id for passwords and revocable opaque browser sessions. Test sign-in with a hash from the previous release when upgrading Argon2. Keep the loopback edition for existing SQLite data.
- **Why** A single service can serve the map, authorize each request and revoke a session immediately. The database can commit a progress change and its journal entry together. The challenge demo can still run offline.
- **Delivery** Four workers own identity, persistence, curriculum and interface. The manager owns integration, containers, security checks and the submission evidence.
- **Review** The [CTO Advisor](https://github.com/alirezarezvani/claude-skills/tree/main/c-level-advisor/skills/cto-advisor) decision framework informed the comparison. A React rewrite would duplicate the existing, tested map controls. The browser loads separate account and learning modules from the Rust service.
- **Commits** `git log --grep='Decision: D8'`

## D9. Separate learning evidence from practice

- **When** Day 4
- **Context** Developers asked where to learn a skill, how to check it and how to prepare for a credential.
- **Choice** Seed role maps and credential-to-skill links in PostgreSQL. Recommend issuer tracks for the actual practice stations and show the matching skills. Keep earlier credential progress in the learner’s portfolio when the route changes.
- **Why** A learner can show what they practiced and what they answered correctly. Only the issuer can award an external credential. Versioned seeds allow curriculum updates without embedding new roles in handlers.
- **Commits** `git log --grep='Decision: D9'`

## D10. Compare developers who opted into the same map

- **When** Day 4
- **Context** Private accounts let developers resume their routes, but comparing a developer with their own routes did little to explain where they stood among peers.
- **Choice** Participation is voluntary for each map. Compare the best saved score for each participating account. Show a percentage once five other accounts participate. Keep the public map count independent.
- **Why** Saving several routes cannot multiply a vote. Developers can leave the comparison without losing practice. The display names the cohort and handles tied scores explicitly.
- **Commits** `git log --grep='Decision: D10'`
- **Looking back** Five profiles from one account would have produced a misleading comparison. The PostgreSQL and browser tests now include a second profile for one participant, a tied score and a learner who leaves the last route on a map.

## D11. Authenticate a change of developer

- **When** Day 4
- **Context** Switching developers looked like choosing another named route. A legacy profile could also appear under a fragment of its internal ID.
- **Choice** Switch accounts through password sign-in. Display the name registered to the signed-in account and keep its route picker separate. Block writes from a tab that still shows the previous account.
- **Why** A route selection can change what someone is learning. Only a successful sign-in should change whose progress they can access.
- **Commits** `git log --grep='Decision: D11'`

## D12. Give each account a character

- **Choice** Offer four character classes with two portraits each. Use the best saved route to dress the character at its current rank.
- **Why** A developer can recognize their character across maps and devices. The same completed skill on two maps cannot earn extra character points. Commits appear under `Decision: D12`.

## D13. Keep character identity through promotions

- **Choice** Keep the starting face and hair when the uniform changes. Give each rank its own setting and frame.
- **Why** A promotion should be recognizable as the same developer earning better gear. A distinct frame shape also helps distinguish ranks at header size. Commits appear under `Decision: D13`.

## D14. Preview and recover a character choice

- **Choice** Preview before saving. Keep the map and selected portrait through a failed request, and refresh the portrait in other tabs after a successful save.
- **Why** A learner can check the character before committing and recover from an interruption without starting a route again. Commits appear under `Decision: D14`.

## D15. Prioritize the next practice session

- **Choice** Propose the route restoration fix and a visible next exercise before expanding the catalog. Pilot the coach on a missed check and verify both model and fallback exercises.
- **Why** The review reproduced an outdated route response replacing a newer selection. The mobile walkthrough required over a screen of scrolling to reach the first practice control. [Evidence and proposed work](../docs/product-review.md) Commits appear under `Decision: D15`.

## D16. Resume practice and carry skills between routes

- **Choice** Give the newest navigation priority and put the next exercise at the top of a saved mobile route. Tie follow-up coaching to a recorded missed check. Add six checks on frequently used stations. Let learners choose which starting skills to bring to another route.
- **Why** A returning learner can resume the right task on a phone, get help on the station they missed, and use an existing self-rating again without duplicating completed practice. [Acceptance criteria](../docs/spec.md#returning-to-practice) Commits appear under `Decision: D16`.

## D17. Open the map directory and make registration easier to correct

- **Choice** Link directly to the map directory heading. The navigation test checks that the cards actually come into view as well as where keyboard focus lands. Keep sign-in in the header, validate registration fields on submission and use a compressed night-yard illustration.
- **Why** Visitors can see what they want to learn before signing up. A typing mistake can be fixed in place. A static illustration keeps the scene intact for learners who pause the motion. [Account journey](../docs/hosted-journeys.md#browse-and-save-a-map) Commits appear under `Decision: D17`.

<details><summary>Night-yard artwork prompt (built-in image generation)</summary>

Create an original wide 3:2 pixel-art videogame environment for the Switchyard learning-map landing page: a chunky vintage black-and-burnished-brass locomotive approaching the viewer in three-quarter view from the right, warm amber headlamp, tracks branching toward the lower foreground, one signal glowing teal-green, distant layered mountain silhouettes and just a few windows under a charcoal night sky. Make the beautifully drawn locomotive fill the frame, cozy amber-lit cab windows, geometric wheels, curling smoke drawn in jagged pixel clusters. Hand-placed 16-bit adventure game pixel art, coherent chunky square pixels, restrained near-black, deep teal and amber palette, crisp highlights and strong silhouettes. Let the far edges dissolve naturally into near-black. No words, logos, interface, lettering, frames, purple or bloom.

The [served WebP](../web/images/night-yard.webp) is 960 × 640. The [icon license](../web/icons-LICENSE.txt) identifies the separate set of interface symbols.
</details>

## D18. Make background motion visible at reading distance

- **Choice** Give the drifting pixels and engine cinders a longer path and stagger their starting positions. Keep the existing pause switch and reduced-motion setting.
- **Why** The landing page looked still even when the switch said “Pause scenery.” The browser test now compares two rendered frames in the black gutter and checks that a paused frame stays still. Commits appear under `Decision: D18`.

## D19. Help a learner find a map, understand a miss and finish practice

- **Choice** Store explanations alongside quiz content. Show the existing practice action at the point of success and keep account-wide passed checks in the journal. Give map previews public URLs and preserve the directory search.
- **Why** The walkthrough exposed three obstacles in a single visit. A common search missed a relevant map, two wrong answers got the same hint and passing a quiz left the next action unclear. [Acceptance cases](../docs/spec.md#from-the-first-search-to-a-completed-exercise) Commits appear under `Decision: D19`.

## D20. Let learners try the railway and recover their account

- **Choice** Use the Rust planner for the public preview, mark targets and prerequisites on the track, and move the character when saved practice changes. Validate account fields on submission and send expiring reset links by email.
- **Why** A visitor can see how one known skill changes the route before signing up. A returning learner can recover access to that same progress. [Acceptance cases](../docs/spec.md#try-a-route-take-your-place-and-recover-an-account) Commits appear under `Decision: D20`.

## D21. Guide the first session and refresh the railway crew

- Put the next action and its consequence beside each choice from preview to practice. Optional credentials can wait until the learner wants them.
- Replace all eight characters with young adult portraits and keep their identities through promotion. Existing accounts keep their chosen railway role. Commits appear under `Decision: D21`.

## D22. Give each developer an account page

- Put personal details, the saved portrait and account rank together. Require the current password to change the sign-in email. Start a 48-hour wait when a character choice is saved. Existing choices with no timestamp can change immediately. Engineering nicknames live in the character catalog so a rename preserves every saved choice and cooldown. Commits appear under `Decision: D22`.

## D23. Explain what happens to completed practice

- Excluding a completed station lowered route XP without explaining where that work went. Show which practice remains in the journal and which completions return with a rebuilt route. [Review and acceptance cases](../docs/product-review.md#product-engineering-review-8-december-2026)
- **Commits** `git log --grep='Decision: D23'`

## D24. Practice the mistaken concept and preview a route edit

- Give each wrong answer a short exercise and success check. Both the model and its offline fallback use the learner’s latest unresolved miss. The [recording walkthrough](../docs/recording-script.md) uses a fresh synthetic account per take because passing a check retires its coaching prompt.
- Preview a draft with the same Rust planner and saved completions as a rebuild. Learners can inspect remaining time and change their minds before saving. [Acceptance cases](../docs/spec.md#practice-the-latest-misconception)
- **Commits** `git log --grep='Decision: D24'`
