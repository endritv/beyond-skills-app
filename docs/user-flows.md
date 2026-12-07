# Offline developer profiles and route progress

The offline edition opens local routes and profiles directly. For registration, character selection and account rank, see the [PostgreSQL account workflow](hosted-journeys.md). Both editions share the skill planner and route controls.

## Earn a developer tier

1. Open a saved profile. Its rank badge shows the current tier, rank points from completed practice and recorded skill levels, and the points needed for the next tier.
2. Finish a station or edit a skill level. When the saved change raises the tier, the badge briefly stamps the new rank into place. Reduced motion shows the change immediately. Reloading or switching profiles opens the badge quietly.
3. Change destinations within the same profile. Its rank counts completed skills across destinations. Reopening a station or lowering a skill level recalculates the rank and can lower the tier.
4. Inspect the comparison beside the badge. With five or more other saved profiles, see the percentage whose rank score is strictly lower and the size of the local comparison group. With fewer, see how many more profiles the comparison needs.

## Start a route

1. Choose a new developer profile and give it a recognizable local name.
2. Browse destinations by category. Preview the selected stack and its target skills before saving.
3. Record years of experience and known skills at familiar, working or confident level. Build the route.
4. The map opens on the next unfinished station. A prerequisite the developer already meets stays visible in the explanation.

## Return to a developer

1. Reopen Switchyard. The browser remembers the last developer.
2. Open **Saved profiles** to find a different developer saved on this computer. Each entry shows its name and goal.
3. Selecting an entry loads that developer’s skills, route and journal. Starting a new profile leaves the previous developer’s data intact.
4. An older offline profile without a recorded name appears as **Unnamed profile**. Open it and enter a name in the editor to make it easier to find next time.

## Record progress

1. Complete the selected exercise and check its expected outcome. Choose **Mark done**.
2. The station changes state, the progress bar moves, and the route awards one XP per estimated practice minute. Undo reverses that award.
3. Open the journal to see current self-assessed levels, completed skills across all destinations, and recent dated changes. Checking off an exercise records practice. The developer changes their own proficiency level in the profile editor.
4. Reload to verify the result. A stale tab has to load the latest saved revision before it can edit. Repeating an already-applied state produces no duplicate journal entry.

## Change stacks or skills

1. Edit the starting point and preview another stack. The preview animates briefly as the selection changes.
2. Change a skill level or add a target. Rebuild the route and inspect what changed.
3. The route reflects the new goal, the journal retains previous completions, and returning to an earlier goal restores its completed stations. Reduced-motion mode presents the same state changes immediately.

## Acceptance checks

- Switch between two local profiles and reload. Each keeps its skill levels, completions and journal. Use the picker, stack preview and progress controls with keyboard and touch, including with reduced motion. [Offline browser tests](../tests/browser.test.mjs) · [Returning developer tests](../tests/returning-developer.test.mjs)
- Complete, reopen or repeat a station, edit a skill and change goals. Only committed changes enter the journal. Original database profiles and completion flags survive migration, with old completions undated. [Offline router tests](../tests/router.rs)
- Verify tier thresholds, demotion and the local comparison for five or more other profiles. [Rank browser tests](../tests/rank.test.mjs) · [Offline router tests](../tests/router.rs)
- Each curated role, project and stack produces an ordered path through valid catalog skills. [Planner tests](../src/planner.rs)
