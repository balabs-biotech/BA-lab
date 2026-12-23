# GreenTech interface design research

Status: research in progress. No user-interface redesign or component implementation is authorized by this document.

## Objective

Prepare a grounded design and implementation plan for the GreenTech application before beginning interface work. The result must serve farmers, field teams, beginners and technical users; remain understandable without specialist vocabulary; support French, English and Arabic with right-to-left layout; and respect the existing Rust-first product boundaries and Web/Android separation.

## Guardrails

- GreenTech only. Do not mix progress or scope with Mycology, Laboratory or the shared Rust engine.
- The legacy `batch-tracker/` is reference-only.
- Do not merge PR #438 or deploy without explicit authorization.
- Do not replace the existing Web implementation with React, Next.js or Tailwind merely because a reference library uses them.
- Do not add a dependency until its compatibility, license, bundle/runtime cost, accessibility and maintenance implications have been checked.
- Motion must explain state or guide attention, not obstruct field work. Respect reduced-motion preferences and low-powered/mobile devices.
- Keep plain-language workflows first; advanced scientific details can be progressively disclosed.
- No UI coding until the research and design brief are complete and the user explicitly advances to the interface phase.

## Research and execution plan

### Track 1 — Reference-source investigation
For each named reference, inspect its purpose, design philosophy, component inventory, implementation model, accessibility/motion guidance, licensing, maintenance and limitations. Record what is useful for GreenTech and what should not be copied.

Sources currently identified:
- Uiverse: community-contributed UI elements and CSS/HTML/Tailwind/React snippets.
- Bklit UI: charting components, chart configuration and data visualization.
- Kokonut UI: application components, navigation, cards, inputs, AI patterns and motion.
- Anime.js: JavaScript animation engine, timelines, scroll observation, layout and SVG tools.
- Godly: curated website and interaction inspiration.
- Impeccable: design workflow, product/design context, critique, planning, refinement and consistency.
- Aceternity UI: React/Tailwind/Motion components, blocks, page patterns and interactions.

### Track 2 — Existing GreenTech product and architecture
Inspect the actual GreenTech Web and Android surfaces, shared shell styles, current data flows, state handling, localization, responsive behavior and build constraints. Map every important task to its current implementation. Identify what is reusable, missing, fragile or duplicated.

### Track 3 — User and task model
Translate the product goals into task journeys for:
1. A first-time farmer with little digital experience.
2. A field operator recording and checking site information.
3. A user reading weather and satellite context.
4. A technical user inspecting detailed data and provenance.
5. An Arabic-language user navigating a right-to-left interface.

Prioritize task completion, plain-language labels, safe defaults, visible feedback, recoverable errors and progressive disclosure.

### Track 4 — Design principles and component strategy
Create a coherent visual language for GreenTech and classify reference patterns into:
- adopt directly (only when compatible),
- adapt to the GreenTech visual language and workflows,
- use as inspiration only,
- reject (decorative, inaccessible, heavy, confusing or technically incompatible).

Define typography, spacing, surfaces, color roles, data visualization rules, navigation, forms, empty/loading/error/success states, responsive behavior and motion rules.

### Track 5 — Cross-platform and quality plan
Define how Web and Android share the same task model and visual principles without forcing identical implementation technology. Specify accessibility checks, RTL checks, keyboard/touch behavior, reduced motion, performance budgets, localization coverage and test evidence.

### Track 6 — Final design brief and implementation sequence
Produce a prioritized screen map, interaction map, component inventory, token specification, technical decisions, risk register and test plan. The design phase begins only after this research package is complete.

## Iteration log

### Iteration 1 — Source identification and initial compatibility scan

Confirmed references:
- Uiverse: https://uiverse.io/
- Bklit UI: https://github.com/bklit/bklit-ui
- Kokonut UI: https://kokonutui.com/
- Anime.js: https://animejs.com/
- Godly: https://godly.design/
- Impeccable: https://impeccable.style/
- Aceternity UI: https://ui.aceternity.com/

Initial findings:
- Uiverse is a large community library of copyable UI elements. Treat individual snippets as inspiration or isolated primitives, not as a coherent application design system; review each snippet's source, behavior and license before adoption.
- Bklit UI is a chart-focused library and is relevant to environmental data visualization, but its React/shadcn registry approach must be assessed against the current Web implementation before any adoption.
- Kokonut UI offers broad React components for navigation, cards, inputs and feedback. Its source-install model gives control over copied code, but the components depend on a React/Tailwind-oriented ecosystem.
- Anime.js is a dedicated JavaScript motion engine with timelines, staggering, scroll observation, layout transitions, text and SVG utilities. It is a candidate for selective motion, not a reason to animate every interaction.
- Godly is a curated discovery gallery. Its value is comparative visual research: composition, hierarchy, navigation, storytelling and interaction patterns, not direct code reuse.
- Impeccable provides a disciplined design workflow: capture product and design context, shape a plan, critique, refine, check and maintain. This aligns with the requested research-first sequence.
- Aceternity UI provides polished React/Tailwind/Motion components and page blocks. It is a source of selected interaction patterns, but not a ready-made visual identity for GreenTech.

Architecture finding:
- The current GreenTech Web entry point is a vanilla JavaScript module (`app.mjs`) with an HTML entry point and shared CSS; it is not currently a React/Next.js application.
- Therefore React/Tailwind component libraries cannot be assumed to be drop-in dependencies. We must either translate a small number of useful patterns into the existing stack or justify a deliberate architecture change separately. No such change is currently justified.
- The current product documentation explicitly keeps UI separate from the Rust domain core and requires stable domain contracts before UI work.

Open research questions for the next iterations:
- Inspect representative Uiverse elements and establish a safe selection rubric.
- Inspect Bklit chart capabilities, accessibility, data handling and performance, then compare with the current GreenTech chart/data requirements.
- Inspect Kokonut navigation, inputs, feedback and cards individually for non-technical field workflows.
- Inspect Anime.js API and reduced-motion/performance guidance for mobile use.
- Study a curated sample of Godly sites by task type (data-heavy dashboard, mapping/geospatial, mobile-first field tool, editorial/educational interface) and extract repeatable patterns rather than aesthetic trends.
- Inspect Impeccable's shape, critique, accessibility checks, responsive checks and design-system documentation workflow.
- Inspect Aceternity's relevant components and dependencies, separating useful interaction ideas from landing-page decoration.
- Audit existing GreenTech CSS/HTML and Android implementation before writing the final brief.
