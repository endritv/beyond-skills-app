---
name: product-engineering
description: Review a working product against its brief, identify where a user journey breaks down, and turn the best-supported opportunity into a testable change. Use for product-quality reviews, feature prioritization, or deciding what to improve before launch.
---

# Product engineering

Start with the user's job and the decision they need to make on screen. Read the actual brief and distinguish mandatory behavior, judging or launch criteria, and optional ideas. A passing test can establish behavior. Only observed users or appropriate usage data can establish how often people struggle or whether a feature improves retention.

## Trace the journey

Choose a concrete starting state, action and expected result. Follow the normal entry point. Inspect what a person sees after success, after an interruption, and when they return if persistence matters. Record one specific mismatch, including how to repeat it. When runtime access is unavailable, label code or test findings as such. Check earlier reviews against today's implementation before recommending their fixes again.

## Decide what to change

Compare the strongest opportunities by the user decision they improve, the requirement they support, the evidence available and the cost before the deadline. Prefer a demonstrable gap in a core journey to a speculative extension. Explain one tradeoff that affects the choice. Use external research to interpret a finding when helpful and link the source. Distinguish a research principle from a finding about this product.

## Ship and check

For a review request, deliver ranked findings with an acceptance case for each. When implementation is in scope, record the selected case before editing. Locate the authoritative state and reuse it. Include the failure or boundary most likely to mislead the user, such as a failed save, an empty result or a change to previously earned progress. Verify through the same entry point as the original observation.

Report what shipped, what the checks established and which outcomes still need a user or experiment. Give the next decision-maker a way to repeat the result. When a demo is part of acceptance, map each claim to an observable moment and identify any footage that predates the change.
