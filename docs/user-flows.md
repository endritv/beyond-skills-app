# Developer profiles and progress

For the PostgreSQL account edition, start with [browse, register, save and return](hosted-journeys.md). The local roster steps below describe how to reopen existing offline profiles. Both editions share the same skill planner and route controls.

## Earn a developer tier

1. Open a saved profile. Its rank badge shows the current tier, rank points from completed practice and recorded skill levels, and the points needed for the next tier.
2. Finish a station or edit a skill level. When the saved change raises the tier, the badge briefly stamps the new rank into place. Reduced motion shows the change immediately. Reloading or switching profiles opens the badge quietly.
3. Change destinations. The rank follows the developer across routes. Reopening a station or lowering a skill level recalculates it from the saved record.
4. Inspect the comparison beside the badge. With five or more other saved profiles, see the percentage whose rank score is strictly lower and the size of the local comparison group. With fewer, see how many more profiles the comparison needs.

## Start a route

1. Choose a new developer profile and give it a recognizable local name.
2. Browse destinations by category. Preview the selected stack and its target skills before saving.
3. Record years of experience and known skills at familiar, working or confident level. Build the route.
4. The map opens on the next unfinished station. A prerequisite the developer already meets stays visible in the explanation.

## Return to a developer

1. Reopen Switchyard. The browser remembers the last developer.
2. Open the profile picker to find a different developer saved on this computer. Each entry shows its name and goal.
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

- Give two developers different profiles. Switch between them and reload. Their levels, completions and journal entries stay independent.
- Exercise at least twelve destinations, including role, project and stack choices. Every destination points to real catalog skills and produces an ordered path.
- Open a database from the first release. Its original profiles and completion flags survive. Historical completions have no invented dates.
- Complete, repeat, undo, edit a skill, and change goals. Only successful state changes enter the journal, in commit order. A failed or conflicting write leaves it untouched.
- Use the picker, stack preview, and progress controls with keyboard and touch. Honor reduced motion. Check the published commit in CI.

Shared local profiles and a progress journal solve the immediate return-visit problem. A later release could let a developer attach a work sample to a completed exercise or plan the next week around a time budget. Those would add evidence and scheduling to the same saved profile.
