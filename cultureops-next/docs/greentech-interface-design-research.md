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

## Component-level findings

### Uiverse — community micro-components
- The library offers copyable HTML/CSS, Tailwind, React and Figma elements, and advertises free personal/commercial use.
- Appropriate candidates: restrained buttons, switches, loaders, badges and compact status indicators.
- Selection rule: prefer semantic native controls; use snippets only when they improve feedback or visual clarity. Verify the individual source and attribution/license details before adoption; do not assume every third-party embedded asset or dependency has identical terms.
- Reject: hover-only controls, tiny hit targets, decorative toggles that obscure state, excessive gradients/glows, and controls whose animation delays the action.

### Bklit UI — environmental charts
- The chart library is MIT-licensed; Bklit Studio is separately proprietary and must not be treated as part of the MIT grant.
- Its chart set includes line/area/bar, gauge, heatmap, scatter, choropleth and other visualizations. SVG/D3, Motion and CSS-variable theming are central to the current Web implementation.
- The tooltip supports crosshair, dots, date/value content and animation controls. The changelog states that reduced motion is respected for tooltip transitions.
- The globe documentation describes touch interaction, cooperative scrolling, labelled real buttons and an SVG image role/ariaLabel.
- Useful GreenTech patterns: time-series with explicit units, range and source; compact sparklines only when labels and context remain available; heatmaps only when color is supplemented by numeric/text alternatives; clear tooltips and tap-accessible data points.
- Important limitations: React/shadcn integration is not drop-in for the current vanilla JS Web app. React Native/Expo support is beta and does not establish compatibility with the existing Android native application. The library should inform chart behavior and visual grammar before any dependency decision.
- Data integrity rule: preserve missing values and quality flags; do not smooth, interpolate or visually imply certainty unless the method is explicit. Label NASA POWER as gridded estimate and Sentinel-2/NDVI as satellite-derived context.

### Kokonut UI — workflow and feedback patterns
- Free source components are MIT licensed and distributed for React/Next.js through a shadcn registry; the component source is copied into the project and dependencies are installed. The stack uses Tailwind CSS v4 and commonly Motion, shadcn primitives and lucide-react.
- The most relevant categories for GreenTech are Inputs, Feedback, Navigation and Cards. The library also contains AI-specific elements, which are not a reason to make GreenTech look like an AI chat product.
- Strong reusable interaction ideas:
  - asynchronous action button with working/success/failure states;
  - undo or retry for recoverable operations;
  - inline alert that explains the failure and offers a corrective action;
  - persistent save/sync state that distinguishes saved, pending and offline;
  - empty state that explains what is missing and gives one clear next action;
  - file upload progress/retry/cancel if media is introduced later.
- Use cautiously or reject for field workflows:
  - magnetic/particle/gradient buttons, tear/break-glass gimmicks and decorative 3D cards;
  - rotary dials and wheel pickers for precise agronomic values unless a conventional numeric input remains available;
  - hover-driven navigation and swipe-only actions.
- A strong accessibility detail in the Detent Dial API is that it exposes a label, controlled value, onValueChange and aria-valuetext; nevertheless its 240px default footprint and motion-heavy rotary interaction make it unsuitable as the only way to enter temperature or other measurements.
- As with Bklit, the React/Tailwind/Motion dependency stack means direct adoption is not compatible with the current vanilla JS Web without an intentional framework change. Translate selected interaction patterns into native HTML/CSS/JS instead.

### Provisional selection matrix

| Reference | GreenTech value | Adoption decision |
|---|---|---|
| Uiverse | Small controls and visual feedback | Select individual semantic snippets; adapt to native HTML/CSS |
| Bklit UI | Chart grammar and rich data interaction | Learn from it; do not install in current Web or assume Android compatibility |
| Kokonut UI | Save/error/empty/loading workflows and input patterns | Adapt interaction logic; reject decorative effects and avoid framework migration |

## Iteration log

### Iteration 2 — Component-level study: Uiverse, Bklit UI and Kokonut UI

Reviewed the official component and installation documentation, including Bklit tooltip and globe interaction documentation, Kokonut button/input/feedback/card documentation, and the current registry installation requirements. The findings above separate transferable interaction principles from framework-specific code.

Sources:
- Uiverse: https://uiverse.io/
- Bklit docs: https://bklit.com/docs
- Bklit tooltip: https://bklit.com/docs/utility/tooltip
- Bklit globe: https://bklit.com/docs/components/globe-chart
- Bklit changelog on reduced motion: https://bklit.com/changelog/2026-10-22-tooltips
- Kokonut installation: https://kokonutui.com/docs
- Kokonut buttons: https://kokonutui.com/docs/buttons
- Kokonut inputs: https://kokonutui.com/docs/inputs
- Kokonut feedback: https://kokonutui.com/docs/feedback
- Kokonut cards: https://kokonutui.com/docs/cards
- Kokonut Detent Dial: https://kokonutui.com/docs/inputs/detent-dial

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
