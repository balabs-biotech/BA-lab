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


### Iteration 3 — Motion system and visual-reference study: Anime.js and Godly

#### Anime.js — selective motion, not motion as decoration

Reviewed the current Anime.js documentation for the core animation API, timelines, SVG utilities, scroll observation, responsive scopes, engine lifecycle and the Web Animations API (WAAPI).

Findings:
- The current engine can animate HTML/CSS, SVG and JavaScript objects. Timelines coordinate animations, timers and callbacks; SVG utilities cover path drawing, morphing and motion paths.
- The Scope API supports component/root scoping, media-query-aware behavior and cleanup/reversion. Its documented media-query example explicitly includes `prefers-reduced-motion`.
- The engine can pause animations when a browser tab is hidden; this behavior is enabled by default in the current documentation.
- Anime.js offers a smaller WAAPI-backed animation method for simpler CSS motion. Its own guidance recommends WAAPI when CPU/network load or initial bundle size matters, and the JavaScript engine for complex timelines, SVG, large target sets or advanced callbacks. The documented sizes are version-specific and should be rechecked before any dependency decision.
- ScrollObserver can synchronize animation with scrolling. This is useful for optional storytelling or progressive reveals, but must not be used to hide operational controls or make essential information dependent on scrolling.
- The existence of reduced-motion hooks does not automatically make every animation accessible. GreenTech must define its own policy: remove non-essential motion, preserve immediate state feedback, avoid flashing/continuous movement, and never make animation the only signal of status.

GreenTech application:
- Consider short, restrained transitions for panel changes, confirmation feedback and progressive disclosure.
- Consider SVG path drawing only for diagrams where the path itself explains a process or relationship.
- Avoid perpetual animated backgrounds, decorative particle fields, parallax, scroll-jacking and long entrance sequences.
- On mobile, prioritize opacity and transform transitions; keep interactions immediate and provide a no-motion path.
- Do not add Anime.js until a concrete animation requirement demonstrates value over CSS transitions or native WAAPI. If adopted, import only required modules and measure the production bundle/runtime impact.

#### Godly — visual research, not a component library

Reviewed Godly's curated website gallery and its dedicated mobile app screenshot collection.

Findings:
- Godly is a discovery gallery for selected website, app, UI and interaction work. The mobile collection provides iOS/Android screen references, which is more relevant to GreenTech's Android-first operational use than desktop landing-page inspiration alone.
- Its strongest use in this project is comparative observation: information hierarchy, typographic scale, spacing, navigation, map/data composition, empty states and the relationship between visual identity and functional controls.
- Gallery screenshots and showcase sites do not establish usability, accessibility, performance, localization quality or suitability for field conditions. Any candidate pattern must be checked against the live product and the actual user task.
- The gallery is not a source of reusable code or a design system; record the source and the specific lesson extracted from each chosen reference.

GreenTech reference-review rubric:
1. What real task does the screen help complete?
2. Can a first-time, non-technical user understand the next action?
3. Does the hierarchy remain clear on a narrow phone screen?
4. Are data values, units, source, freshness and uncertainty distinguishable?
5. Does the pattern still work with touch, sunlight, low bandwidth and interrupted connectivity?
6. Can it support French, English and Arabic RTL without breaking layout?
7. Does motion clarify state, and can it be reduced or removed?
8. Is the pattern reusable in the existing Web/Android architecture without importing an unrelated framework?

#### Decisions after iteration 3

| Topic | Decision |
|---|---|
| Anime.js | Conditional candidate only; first prefer CSS/native WAAPI for simple transitions |
| Timelines | Use only for short, purposeful sequences with no action delay |
| SVG animation | Use selectively for explanatory diagrams, never as required data access |
| Scroll animation | Optional presentation only; never gate operational content |
| Reduced motion | Mandatory design requirement, implemented and tested explicitly |
| Hidden-tab behavior | Preserve pause behavior; avoid background animation work |
| Godly | Use as a curated visual reference source, with mobile screens prioritized |
| Gallery pattern adoption | Extract the task and hierarchy lesson; validate against GreenTech users and constraints |

Sources reviewed:
- Anime.js documentation: https://animejs.com/documentation/
- Anime.js animation API: https://animejs.com/documentation/animation/
- Anime.js timelines: https://animejs.com/documentation/timeline
- Anime.js SVG utilities: https://animejs.com/documentation/svg
- Anime.js scroll observer: https://animejs.com/documentation/events/onscroll/
- Anime.js Scope and media queries: https://animejs.com/documentation/scope
- Anime.js engine pause-on-hidden: https://animejs.com/documentation/engine/engine-parameters/pauseondocumenthidden
- Anime.js WAAPI guidance: https://animejs.com/documentation/web-animation-api/when-to-use-waapi/
- Godly gallery: https://godly.design/
- Godly mobile app screenshots: https://godly.design/apps/

Next iteration: Impeccable and Aceternity UI — inspect their design workflow, critique/refinement methods, component patterns, dependencies and licensing. Then continue the planned audit of GreenTech's existing Web and Android surfaces before the final design brief. No UI implementation is started in this iteration.


### Iteration 4 — Design method and component patterns: Impeccable and Aceternity UI

#### Impeccable — separate design decisions from quality verification

Reviewed Impeccable's official workflow and documentation for context, shaping, critique, audit and polish.

Findings:
- Context is persistent project knowledge: `PRODUCT.md` records audience, purpose and constraints; `DESIGN.md` records the visual system; per-surface briefs capture page-specific purpose and decisions. This reduces generic output and prevents each screen from inventing its own direction.
- Shape is the discovery/planning step: agree the page, audience, task and design direction before implementation.
- Critique reviews design quality, usability, hierarchy and perspectives; it leaves the implementation unchanged and records findings for follow-up.
- Audit is a separate technical inspection. The documented web checks cover accessibility, performance, theming, responsive behavior and implementation integrity, with severity levels P0–P3. Native Android uses platform-specific checks rather than web detectors.
- Polish is for a direction that is already correct: refine spacing, typography, copy, interactions and missing states while preserving the existing purpose and identity.
- Impeccable's own guidance expects a human to try the main task, inspect narrow screens and loading/empty/error states, and review the code after changes. Automated or simulated critique is not a substitute for real users.

GreenTech application:
1. Finish research and define the product/task brief before visual design.
2. Record a single shared product context and explicit GreenTech visual rules.
3. Define separate screen/surface briefs for mobile-first field tasks, weather/satellite context and technical detail.
4. Critique each proposed screen against the beginner and field-operator journeys.
5. Audit Web and Android independently using platform-appropriate checks.
6. Fix blocking and major usability issues before visual polish.
7. Keep a record of accepted/rejected findings so repeated redesign loops are avoided.

Do not install or run Impeccable's commands as if they were already part of this repository; the current work is a research and planning exercise. Its workflow is adopted as a method, not as a new runtime dependency.

#### Aceternity UI — component-level assessment

Reviewed its official component catalog, installation guidance, pricing/licensing and representative components for maps, timelines, tabs, sidebars, stateful buttons and empty states.

Technical model:
- Aceternity's components are copy/paste React and Next.js source built around Tailwind CSS and Motion, often with shadcn registry installation. This is not a drop-in library for GreenTech's current vanilla JavaScript Web application or its existing native Android application.
- The free catalog is described as usable in personal and commercial projects. Premium blocks/templates are separately licensed; the license permits finished end products but prohibits redistributing source files or selling derivative component libraries/templates. Individual third-party assets/components may carry separate terms, so each item still needs a license check.
- Dependencies vary by component. Examples include Motion, dotted-map and icon packages. The catalog must be inspected item-by-item rather than assuming one uniform dependency footprint.

Potentially useful patterns:
- Stateful Button: clear working/success feedback. Recreate as a native semantic button with explicit disabled/loading/result states; no framework import required.
- Empty States: explain why there is no data and offer one obvious next action. This is particularly useful for first-run farm/site setup and unavailable weather/satellite data.
- Timeline: a chronological event/history pattern may help show observations, interventions and field activity. Keep a conventional scrollable list as the baseline; a scroll-following beam is decorative and should be omitted.
- Tabs: useful as a content organization pattern only when all tab labels remain visible and usable by touch, keyboard and screen readers. Do not rely on hover or animation to reveal active content.
- Sidebar: expandable navigation is a desktop pattern worth studying, but hover expansion must not be the only interaction. On mobile, use an explicit menu control and preserve clear navigation state.
- World Map: animated lines between geographic points are designed as a visual map effect, not a validated GIS/parcels solution. It does not replace a real map engine, geospatial data, offline tile strategy or precise field mapping.

Patterns to reject for operational GreenTech:
- Mouse-following pointers, magnetic buttons, cursor-dependent cards, hover-only effects and 3D tilt.
- Animated backgrounds, glowing beams and particle effects behind data.
- Auto-hiding navigation that makes location/context hard to understand.
- Any map or chart that implies real geographic or scientific accuracy without authoritative underlying data.

#### Decisions after iteration 4

| Topic | Decision |
|---|---|
| Impeccable product context | Adopt the principle: durable product, design and per-screen briefs |
| Shape before implementation | Adopt |
| Critique and audit | Keep as separate review passes with explicit evidence |
| Polish | Reserve for refinement after task and design direction are validated |
| Aceternity stateful button | Adapt interaction pattern, not React component |
| Aceternity empty states | Strong pattern candidate for first-run and no-data cases |
| Aceternity timeline | Adapt only if a chronological task genuinely exists |
| Aceternity tabs/sidebar | Study, then implement with accessible native controls if useful |
| Aceternity world map | Inspiration only; not a GIS or parcel mapping solution |
| Framework/dependency migration | Not justified; retain existing Web and Android architectures |

Sources reviewed:
- Impeccable workflow: https://impeccable.style/designing/
- Impeccable context files: https://impeccable.style/docs/context/
- Impeccable critique: https://impeccable.style/docs/critique/
- Impeccable audit: https://impeccable.style/docs/audit/
- Impeccable polish: https://impeccable.style/docs/polish/
- Aceternity components: https://ui.aceternity.com/components
- Aceternity docs: https://ui.aceternity.com/docs
- Aceternity installation: https://ui.aceternity.com/installation
- Aceternity pricing and free/premium distinction: https://ui.aceternity.com/pricing
- Aceternity license: https://ui.aceternity.com/licence
- Aceternity world map: https://ui.aceternity.com/components/world-map
- Aceternity timeline: https://ui.aceternity.com/components/timeline
- Aceternity tabs: https://ui.aceternity.com/components/tabs
- Aceternity sidebar: https://ui.aceternity.com/components/sidebar
- Aceternity empty states: https://ui.aceternity.com/blocks/empty-states

Next step: inspect the actual GreenTech Web and Android implementations and their documentation. Map current screens, navigation, data states, localization/RTL, offline behavior and platform constraints. Then compare the implementation with the five user journeys and write evidence-based findings. This remains an audit/research phase; no UI redesign or implementation is started.


### Iteration 5 — Existing product audit: GreenTech Web and Android baseline

Inspected the current branch implementation, not the legacy Batch Tracker UI:
- Web: `apps/web/greentech/index.html`, `app.mjs`, `auth.mjs`, `data.mjs`, `i18n.mjs`, and shared `product-shell.css`.
- Android: GreenTech `MainActivity.kt`, site/weather/satellite readers, and the shared `ProductShellActivity`.
- Product documentation: `greentech-interface-integration.md`, `environmental-context-integration.md`, Android workspace README, and the structural workspace check script.

#### Current Web product surface

The existing Web app is a real initial application shell, not an empty project:
- Instrument-console visual direction: dark ink/graphite surfaces, ivory text, botanical green accent and copper detail.
- Persistent desktop sidebar and top bar; on narrow screens the sidebar becomes a horizontally scrollable navigation row.
- Overview/onboarding, Supabase authentication, site register and coordinate editor.
- NASA POWER weather observations and Sentinel-2 catalogue/NDVI preview.
- OSINT, devices and environmental history sections exist as explicit placeholders, not completed workflows.
- Weather and satellite views expose status regions; the UI distinguishes NASA POWER estimates from local measurements and NDVI preview from parcel geometry.
- The Web runtime has request counters for some asynchronous site/weather/satellite/NDVI operations and clears protected workspace content on sign-out.

#### Current Android product surface

The Android product is a separate native application module, not a WebView:
- The shared native shell supplies a scrollable product workspace and navigation between product sections.
- GreenTech has a custom programmatic native Activity, using standard Android TextView, EditText, Button, Spinner and ImageView controls.
- The connected flows include password sign-in/session restore, site reading, NASA POWER weather retrieval, Sentinel-2 scene search, Copernicus browser handoff and NDVI preview rendering.
- The app currently uses a single vertical home surface and section destinations rather than a mature mobile information architecture.
- Sites are currently read-only in the native screen; adding/editing a site and confirming coordinates is not yet a native workflow.
- The native Capteurs and Veille destinations still display a generic “to be activated” placeholder. OSINT/history are not yet complete native workflows.
- Native UI strings are hard-coded in French in the Activity and section definitions; no equivalent FR/EN/AR resource catalogue or RTL handling is evidenced in this product slice.

#### Cross-platform comparison

| Capability | Web baseline | Android baseline |
|---|---|---|
| Independent product boundary | Yes | Yes |
| Authentication UI | Connected | Connected |
| Site register | Read/create and coordinate editing | Read-only display |
| Weather | Connected, date-range controls and result table | Connected, fixed previous 30-day action and text rows |
| Sentinel-2 | Search controls, scene list and NDVI image/statistics | Search action, scene list, browser handoff and NDVI image/statistics |
| Sensors | Placeholder | Placeholder |
| OSINT / veille | Placeholder | Placeholder |
| Environmental history | Placeholder | Not implemented as a dedicated connected view |
| French/English/Arabic | Partial Web message catalogue | French hard-coded strings |
| RTL | Web document direction is switched for Arabic, but screen-level verification remains | Not evidenced |
| Offline UX | Auth/session and persisted server observations exist; user-facing offline workflow/cache freshness needs verification | Session has offline state; explicit local domain cache/offline browsing is not evidenced in the GreenTech screen |
| User task parity | Broader first-run site management | More limited site-management capability |

#### Concrete design and usability findings

1. **The current Web is a connected prototype, not the final interface.** Preserve the functioning data/auth boundaries and replace or reorganize the presentation only after screen/task decisions are made.
2. **Web and Android currently have different task coverage.** The first design deliverable must define a common task model and a capability-parity matrix; do not force identical layouts or frameworks.
3. **The user journey should start with a task, not a technical data source.** “Add a farm/site”, “check the weather for this site”, and “see vegetation changes” should remain primary. NASA POWER, Sentinel-2, NDVI, STAC and provider details should be progressively disclosed.
4. **Site creation and coordinate confirmation are high-priority cross-platform gaps.** The Web supports these; Android currently depends on sites being available already and georeferenced.
5. **The Web navigation has no dedicated compact mobile menu.** It becomes a horizontally scrolling row. Test discoverability, focus, touch reachability and long translated labels at narrow widths and in RTL before choosing the final mobile navigation.
6. **The native Android screen needs a real mobile hierarchy.** A long single-column surface is easy to bootstrap but does not yet establish an efficient everyday workflow. The design must prioritize the next action, selected site, current data state and clear navigation.
7. **Localization is not complete.** The Web catalogue supports fr/en/ar for a substantial but incomplete set of messages; numerous static labels and table metadata remain French. Arabic changes document `lang` and `dir`, but true RTL must be checked for every layout, icon direction, form, table and navigation state. Android has no corresponding multilingual resource layer in the inspected Activity.
8. **Offline behavior is not yet a product experience.** The code has session/offline state and server-persisted environmental observations, but the inspected GreenTech screens do not yet establish clear stale-data, pending-write, retry, conflict or offline-first site workflows. Do not equate server-side persistence with offline capability.
9. **Typography and touch sizing require a field-use review.** Several Web labels, metadata and controls are styled at 8–11 CSS pixels. That is too small to accept without testing at real phone scale, zoom/text scaling and outdoor viewing conditions. The native controls also need accessibility and touch-target verification.
10. **A source-level CSS anomaly needs verification before visual conclusions.** Several rules in the GreenTech HTML inline style block contain literal backslash-`n` sequences rather than actual line breaks. Confirm browser CSS parsing and computed styles in a real browser before treating those rules as active; do not silently rewrite them as part of the design research.
11. **Existing structural checks are useful but limited.** `check-greentech-workspaces.mjs` checks navigation anchors, explicit state surfaces and key integration contracts. It is not a visual regression, live browser, screen-reader, RTL, low-bandwidth or real-device acceptance test.
12. **No live acceptance claim is made.** The integration documentation itself says authenticated live login, tenant RLS, deployed Edge Functions and real site/scene availability still require browser/device verification. The current audit is source-level.

#### Proposed shared task model for the final design brief

| Task | Beginner flow | Advanced detail |
|---|---|---|
| Start / account | Sign in, understand access state, recover from failure | Session and organization context |
| Add a site | Name it, choose farm/greenhouse/plot, add coordinates when ready | Coordinate source and accuracy metadata |
| Select a site | Pick a familiar name and see whether it is mapped | Site identity and geospatial metadata |
| Check conditions | Read a simple weather summary and date | Variable, unit, provider, resolution, quality and retrieval time |
| Observe vegetation | Pick a date/image and understand what changed | Scene ID, cloud cover, NDVI method, valid pixels and source |
| Work without network | See what is available and when it was last updated | Cache provenance, pending operations and synchronization state |
| Expand capabilities | Clear explanation that sensors/history/veille are not ready yet | Device telemetry, OSINT source registry and historical provenance when implemented |

#### Scope boundaries confirmed

- This audit concerns GreenTech only.
- The legacy `batch-tracker/` was not treated as the target runtime or as a design template.
- No application source, Rust domain, Supabase schema, authentication policy, Android module or deployment was changed.
- The UI design phase has not started. The existing application remains a baseline to learn from, not a visual direction already approved for the final product.

Next iteration: inspect the existing Web and Android tests/build checks and the relevant data/state contracts in detail; then consolidate user journeys, missing states, RTL/mobile requirements and component inventory into the final GreenTech design brief. Keep the final brief separate from implementation work. A live device/browser session will still be required for visual and accessibility acceptance.


### Iteration 6 — Test coverage, state contracts and verification boundaries

Reviewed the existing GreenTech verification scripts and Android unit-test inventory. This is a source/test inspection; no test suite was executed from this chat environment.

#### Existing Web checks

The repository includes dedicated scripts for:
- Auth: validates the organization-membership lookup and fails closed when there are zero or multiple organization memberships.
- Data: validates weather date-window construction, organization-scoped site reads, site creation input validation, explicit coordinate confirmation, NASA POWER refresh/read behavior, Sentinel-2 search parameters and NDVI response parsing.
- i18n: validates locale selection and persistence, French/English/Arabic document language, Arabic RTL direction, translated dynamic states, interpolation and selected table/variable labels.
- Workspace structure: validates internal navigation anchors, explicit data-state surfaces, core integration wiring, CSP declaration, no legacy Batch Tracker route, and reduced-motion support in the shared shell.
- Module syntax: checks JavaScript module parsing.

The current i18n catalogue contains 111 message keys per locale (FR/EN/AR), but only 24 static HTML elements are directly keyed with `data-i18n`. Dynamic messages are also translated through `i18n.t()`; nevertheless, many static labels and explanatory strings remain embedded in HTML, and this explains the observed incomplete coverage. Equal key counts do not prove translation quality or visual fit.

#### Existing Android checks

Three GreenTech reader test classes cover:
- Site reader: organization filter, coordinate parsing, session/organization validation and RLS denial.
- Weather reader: NASA POWER refresh followed by scoped observation read, rejected refresh behavior and invalid date windows.
- Satellite reader: Copernicus catalogue parameters, NDVI PNG/statistics parsing, invalid date/cloud filter rejection and provider failure.

These are useful adapter/contract tests. They do not test the Android screen hierarchy, touch targets, TalkBack labels/order, text scaling, RTL, navigation, lifecycle restoration, screen rotation, offline cache or real network/device rendering.

#### Test coverage matrix for the future UI

| Concern | Existing evidence | Required design-phase acceptance |
|---|---|---|
| Auth and organization isolation | Web/Android adapter tests and structural checks | Test full sign-in, expiry, sign-out and protected states on browser/device |
| Site form validation | Web data tests | Task-based tests for a beginner; Android site creation/edit workflow |
| Weather and satellite contracts | Web data tests and Android reader tests | UI tests for loading, empty, stale, provider failure, invalid site and retry |
| French/English/Arabic catalogue | Web i18n tests | Complete static/dynamic translation audit and language-length stress test |
| RTL | Web test asserts document `dir=rtl` | Browser/device screenshot and interaction tests in RTL; verify icons, tables, date/number fields and navigation |
| Responsive | CSS breakpoints exist | Real browser tests at narrow widths, tablets and desktop; text scaling/zoom |
| Accessibility | Semantic landmarks and some status roles; reduced-motion CSS exists | Keyboard, screen reader, focus order, contrast, touch target and native TalkBack checks |
| Offline | Session offline state and persisted provider records | Explicit offline read, stale timestamp, pending action, retry and reconnect behavior |
| Motion | Shared shell reduced-motion rule | Verify all chosen motion paths with reduced motion and on low-end Android |
| Visual regression | None found in inspected GreenTech test inventory | Baseline screenshots for Web and Android after design is approved |

#### CI status observation

The documentation commit `0c378b1` triggered the repository's Rust autoformat workflow; its format job completed successfully. The workflow's validation dispatch was queued at the time of inspection. This is not evidence that GreenTech UI tests or live browser/device acceptance passed. The branch head remained `0c378b1` during this check; no application files were changed by this research iteration.

#### Data and state implications for design

- Keep authentication state, organization scope, provider loading, provider failure, no data, stale data and offline state visually distinct. Never collapse them into one generic “unavailable” badge.
- Weather must show date range, units, source, resolution and quality; satellite results must show acquisition date, cloud cover, preview status and the regional-not-parcel limitation.
- The site model needs an explicit un-georeferenced state and a clear coordinate confirmation step; do not silently infer location.
- When the network fails, already persisted observations may remain readable. The UI must communicate their retrieval time/freshness and must not suggest they are current.
- A successful API/reader test is not proof that the user understands the result. The UI acceptance criteria must include plain-language comprehension and task completion.

Next iteration: consolidate the findings into the final design brief: user/task journeys, screen map, information hierarchy, navigation model, component inventory, multilingual/RTL behavior, states, visual tokens, motion policy and prioritized implementation phases. Keep unresolved live browser/device validation items explicit. No interface implementation begins in this step.


## Final design brief — GreenTech interface (research phase complete)

Status: design brief prepared. This is a specification and decision record only. It does not authorize UI implementation, framework migration, dependency installation, PR merge or deployment.

### Product promise

GreenTech helps a farmer or field operator answer three questions without needing to understand scientific data systems:
1. What sites am I following?
2. What environmental conditions are available for each site?
3. What can the available satellite observations tell me about vegetation over time?

The technical layer remains accessible for advanced users, but it must not be required to complete the basic workflow. GreenTech is not an AI chat interface, a generic SaaS dashboard, or a GIS expert console.

### Personas and primary jobs

| User | Primary job | Interface requirement |
|---|---|---|
| First-time farmer | Register a farm/greenhouse/plot and understand what to do next | Plain language, few fields, clear examples, safe defaults, no required coordinates at first |
| Field operator | Select a site, check conditions and record/confirm site information | Fast touch workflow, large controls, visible status, recoverable errors |
| Environmental observer | Compare weather context and vegetation observations over time | Clear date ranges, units, sources, freshness and quality |
| Technical user | Inspect provenance, spatial resolution, quality flags and acquisition metadata | Progressive technical details and traceable source metadata |
| Arabic-first user | Complete the same tasks in Arabic | Full RTL layout, correct directionality, translated dynamic/static strings and resilient text expansion |

### Information architecture and screen map

**Primary navigation (mobile-first, four destinations):**
1. **Accueil** — selected site, important status, next recommended action, concise environmental summary.
2. **Exploitations** — site list, add/edit site, type, coordinates and coordinate-confirmation status.
3. **Climat** — selected site, simple weather summary, historical chart/table, date range and data provenance.
4. **Végétation** — Sentinel-2 scene discovery, acquisition date/cloud cover, NDVI preview and plain-language limitations.

**Secondary navigation / “Plus”:**
- Capteurs — expose only when a working device registration/telemetry workflow exists.
- Journal — expose when history records and filters are implemented.
- Veille — expose when source registry, source quality and collection workflows are implemented.
- Compte et préférences — language, session, organization/access state and app information.

**Desktop adaptation:** retain a persistent left navigation rail/sidebar with labels and clear active state; the top bar contains the current product, language and account/session context. Do not simply stretch the mobile layout. On mobile, use an explicit bottom navigation or another always-discoverable compact navigation; do not rely on a horizontal strip of tiny labels as the only way to reach sections.

**Important scope decision:** remove unfinished Capteurs, Journal and Veille destinations from the primary navigation until they have a useful end-to-end workflow. Do not present empty placeholders as active capabilities. Their future architecture can remain documented.

### Core journeys

#### Journey A — first use and site creation
1. Sign in or show a clear access/connection state.
2. Explain the product in one short sentence.
3. Ask for the site's familiar name and type (farm, greenhouse or plot).
4. Save without forcing coordinates.
5. Offer a clear next step to add coordinates when the user wants weather/satellite context.
6. Explain why coordinates matter and allow explicit confirmation/editing.
7. Return the user to the selected site overview.

#### Journey B — check weather
1. Start from the selected site, not from the provider name.
2. Show whether the site is georeferenced.
3. Present the date range and a simple summary before detailed variables.
4. Show chart and accessible tabular alternative with labels/units.
5. Distinguish NASA POWER grid estimates from local sensor readings.
6. Show source, approximate resolution, quality and last retrieval time in expandable details.
7. On refresh failure, preserve previously persisted observations and clearly mark their age.

#### Journey C — observe vegetation
1. Start from a selected georeferenced site.
2. Explain that the system is searching available images for a period.
3. List available acquisitions with date, cloud cover and source.
4. Let the user request an NDVI preview for a selected acquisition.
5. Present the image, concise explanation and relevant statistics.
6. Explicitly state that the preview is a regional context window around the site point, not a parcel boundary, yield estimate or causal diagnosis.
7. Make missing imagery, cloud/quality limitations and provider errors understandable.

#### Journey D — offline or interrupted connection
1. Keep the app shell and previously saved site identity available where safe.
2. Distinguish “saved on this device”, “waiting to sync”, “synced”, “stale data” and “not available”.
3. Display the last retrieval/refresh date for external observations.
4. Offer retry without discarding the user's current context.
5. Never display stale data as current or imply that a server-side persisted record proves offline-first support.

### Visual direction

**Direction:** scientific field instrument, botanical environmental console.

- Base: deep ink, charcoal and graphite surfaces.
- Content: warm ivory, high-contrast primary text and clearly differentiated secondary metadata.
- GreenTech accent: botanical green used for primary action and positive/environmental states, tuned to meet measured contrast requirements.
- Secondary accent: restrained copper/patinated-gold for provenance, secondary emphasis and instrument-like detail.
- Avoid generic gradient-heavy SaaS cards, pastel green, decorative glassmorphism, excessive glow, giant hero art and AI-chat visual tropes.
- Use spacing and typography to communicate hierarchy; do not make every section a bordered card.
- Keep the identity distinctive but operational. The main dashboard should foreground the selected site and its next useful action, not a decorative marketing hero.

**Typography and density:**
- Establish readable body text around 14–16 CSS px on Web as a starting target; use smaller text only for non-essential metadata and never for core labels/actions.
- Avoid all-caps micro-labels as the only name for a feature.
- Use tabular numerals for comparable measurements and dates.
- Preserve line-height and wrapping for French, English and Arabic; never hard-code widths based only on French strings.
- Validate contrast with WCAG measurements rather than relying on visual impression.

**Surface and component language:**
- Clear page title, selected-site context, primary action and one dominant content region.
- Use restrained dividers and compact instrument panels for related data.
- Buttons and form controls use native semantics and visible focus/pressed/disabled states.
- Status is communicated with text plus color/icon, never color alone.
- Empty states explain the missing prerequisite and offer one next action.
- Advanced provenance is expandable, not hidden from technical users.

### Component inventory and source decisions

| Component family | Required behavior | Research source decision |
|---|---|---|
| Product shell/navigation | Persistent location, responsive adaptation, keyboard/touch access | Godly for visual study; adapt existing native/Web shell |
| Site picker and site cards | Clear name/type/georeference state and selection | Native controls; Uiverse only for small verified details |
| Site form | Minimal fields first, coordinates optional and explicitly confirmed | Adapt Kokonut input patterns, no React dependency |
| Weather summary/chart | Units, dates, quality, missing values and table alternative | Bklit chart grammar only; implement with stack-compatible rendering |
| Satellite scene list | Date, cloud cover, source, explicit preview action | Native list/row pattern; no 3D or animated map gimmick |
| NDVI preview | Image, stats, limitations and provenance | Existing data result contract; no map component substitute |
| Feedback states | Loading, success, failure, retry, stale/offline and empty | Kokonut/Aceternity interaction patterns translated to native code |
| Timeline/history | Chronological events with accessible text fallback | Aceternity timeline as inspiration only; wait for real history capability |
| Motion | Short state transitions, optional explanatory SVG animation | CSS/WAAPI first; Anime.js only if a specific complex case justifies it |
| Data maps | Accurate location/parcel representation and map controls | Do not use Aceternity World Map as GIS; select a proper map stack only when required |

### Multilingual and RTL specification

- Supported launch locales: French, English and Arabic standard.
- Locale applies to every visible string: navigation, forms, validation, helper text, units/labels, loading/error/empty/success states, accessibility names, tooltips and technical details.
- Arabic uses real RTL layout at document and component level. Check sidebar/bottom navigation, icon direction, breadcrumb order, forms, table alignment, date controls, charts, numeric coordinate fields and dialogs.
- Use logical CSS properties (`margin-inline`, `padding-inline`, `inset-inline`, `border-inline-start`) rather than hard-coded left/right wherever directional layout is intended.
- Isolate Latin identifiers, coordinates, URLs, numeric values and scientific codes with correct bidirectional handling so they do not reorder inside Arabic sentences.
- Use locale-aware number/date formatting while preserving canonical machine values and decimal semantics.
- Test long English labels, Arabic expansion and mixed Arabic/Latin technical strings.
- Darija is a later language/content layer; do not substitute dialect spellings for standard Arabic without a deliberate localization pass.

### Motion, accessibility and field-use rules

- No animation is required to understand state or complete a task.
- Respect `prefers-reduced-motion`; replace non-essential motion with immediate state changes.
- Use CSS transitions/native WAAPI for simple transitions. Add Anime.js only after a measured requirement and dependency review.
- No hover-only controls, cursor-following elements, magnetic buttons, scroll-jacking, parallax, continuous animated backgrounds or long entrance sequences.
- All actions must work by touch and keyboard; Android controls must have meaningful TalkBack labels and order.
- Core labels/actions must remain readable under Android font scaling and browser zoom.
- Provide visible focus, adequate target sizes, error association, form labels and status announcements.
- Charts/images require text alternatives and tabular/numeric access to underlying information.
- Test at low-end Android performance, narrow phones, tablets, desktop, bright/outdoor use and interrupted connectivity.

### Data presentation rules

- Never conflate direct sensor readings, manually entered measurements, NASA POWER gridded estimates and satellite-derived indices.
- Every external observation carries source, dataset/parameter, units, observation period, retrieval time, spatial/temporal resolution and quality.
- Preserve missing values and quality flags; do not interpolate/smooth or imply certainty without an explicit method.
- Do not present NDVI as a diagnosis, yield prediction, disease detector or proof of irrigation status.
- Avoid charts where a small number of data points gives a false sense of continuous measurement.
- Provide an accessible table or explicit values for every chart; do not encode categories solely by color.

### Platform and architecture decisions

- Preserve the Rust-first domain/application boundaries and three separate products.
- Preserve the current vanilla JS/HTML/CSS Web application unless a measured requirement proves otherwise.
- Preserve the native Android application; do not embed Web screens or force a shared React UI.
- Share task model, content vocabulary, state semantics, design tokens and data contracts—not necessarily UI implementation code.
- Reuse existing authenticated data adapters and provider Edge Functions. No provider/schema/auth migration is implied by this brief.
- Do not introduce Uiverse/Bklit/Kokonut/Aceternity packages wholesale.
- Keep `batch-tracker/` reference-only and do not import it into the target runtime.

### Prioritized implementation sequence after approval

1. **Foundation and shell:** validate the existing CSS anomaly in a real browser; establish final design tokens, typography, navigation and responsive behavior; define shared state vocabulary.
2. **Core field workflow:** redesign site overview, site creation/editing and coordinate confirmation for Web and Android. This is the first functional design slice.
3. **Environmental context:** design weather summary/chart/table and loading/stale/error states; keep provenance progressively disclosed.
4. **Vegetation observation:** design Sentinel-2 scene discovery and NDVI preview with limitations and quality states.
5. **Multilingual completion:** translate all static/dynamic UI strings and implement verified Arabic RTL on Web and Android.
6. **Offline and recovery:** specify and implement local read/cache behavior, freshness, retry and synchronization only after the underlying data contract is approved.
7. **Future capabilities:** sensors, environmental journal and OSINT become primary destinations only when their domain/data workflows are actually ready.

### Acceptance gates before release

- A first-time farmer can add a site and understand the next step without technical assistance.
- A user can find a site and understand whether it is georeferenced.
- Weather and satellite screens clearly communicate source, date, units, freshness and limitations.
- The same task can be completed in Web and Android, with platform-appropriate layouts.
- FR/EN/AR have complete visible-string coverage; Arabic RTL works in all core flows.
- Keyboard, screen-reader, touch, text-scaling, contrast and reduced-motion checks pass.
- Loading, empty, error, stale, offline and retry states are tested.
- Browser/device screenshots and task-based user testing support acceptance.
- Live authenticated provider/RLS checks are performed separately from unit tests.

### Research completion checklist

- [x] Uiverse, Bklit UI and Kokonut UI investigated.
- [x] Anime.js and Godly investigated.
- [x] Impeccable and Aceternity UI investigated.
- [x] Existing GreenTech Web baseline inspected.
- [x] Existing GreenTech Android baseline inspected.
- [x] Existing auth/data/i18n/reader tests and verification boundaries inspected.
- [x] Final user/task model, screen map, visual direction, component strategy, RTL/motion/accessibility rules and implementation sequence consolidated.
- [ ] Live browser/device inspection and user task testing — requires a real authenticated browser/device session; intentionally not claimed complete.

**Research phase complete.** The next phase is interface design, beginning with the GreenTech shell and the core farm/site workflow. Do not begin code implementation until the user explicitly advances to that phase.

### Implementation delta — 2026-12-24

The Iteration 5 comparison above is a historical baseline, not a statement of the current branch state. A source-level recheck of the current GreenTech implementation confirms subsequent work:

- Android now has a native site-creation form, with name/type and optional coordinates; it writes through the organization-scoped `GreenTechSiteReader.create` method.
- Android now has a per-site coordinate editor. It starts collapsed, requires a complete valid latitude/longitude pair, and persists coordinates with `coordinate_source = user_confirmed`.
- Android and Web both support the external general-purpose LLM → versioned JSON → validation → human review → explicit import workflow, including field notes.
- Android now has FR/EN/AR string resource catalogues, RTL manifest support and per-app locale declarations. The three Android string-key sets are checked for parity by the workspace contract script.
- The assistant-import reference validation now rejects unknown note site codes and conflicting site-code reuse before confirmation, and rechecks Android references against the server register before writing.
- Assistant reference errors are localized in FR/EN/AR on both platforms.
- A source scan of the current Web `index.html` found no literal backslash-`n` sequences in the file. This removes the specific source-level anomaly recorded in Iteration 5; it does **not** establish computed CSS correctness or replace browser inspection.
- OSINT/Veille and sensor destinations remain incomplete/placeholder capabilities. They must not be presented as operational until their data workflows exist.

These are source-level findings backed by the current implementation and automated checks. They do not imply live authenticated provider verification, visual browser acceptance, TalkBack testing, or real-device RTL validation. Those gates remain open.

## Navigation alignment — 2026-12-24

- Web GreenTech primary navigation now uses the four user-facing destinations: Accueil, Exploitations, Climat, Végétation (FR/EN/AR).
- The mobile fixed bottom navigation keeps the four destinations and reserves the device safe area both for page content and anchor scrolling.
- Android GreenTech home exposes Sites, Climat and Végétation as its three workspaces; the home screen itself remains the first destination. Sensor inventory and OSINT watch are no longer presented as primary workspaces while they remain incomplete.
- Android labels and descriptions are localized in French, English and Arabic. The vegetation workspace still opens the existing satellite/NDVI flow; it does not imply parcel-level diagnosis.
- Static regression checks were extended for the navigation hierarchy, localized labels, safe-area spacing and Android section routing.
- The Web language selector's accessible name now follows the active French, English or Arabic locale through the existing ARIA localization pass; the i18n regression script asserts all three names.
- No browser/device visual inspection or RTL physical-device test is claimed. No successful CI run has yet been observed for this navigation tranche.

## Amazigh localization — selected direction (2026-12-24)

Product decision: add **Tamazight in Latin script** as the first Amazigh localization direction for GreenTech. Keep French, English and Arabic unchanged. This is a deliberately single-script implementation choice, not a claim that Latin is the only official or universally preferred Amazigh writing system in Algeria.

- Algerian public-sector precedent is polygraphic: the APS Tamazight service was launched in Arabic, Tifinagh and Latin scripts. A Tamazight translation of the Constitution was also published in Latin characters. The public-sector precedent therefore supports Tamazight publication, but does not establish one exclusive national script.
- For this product's first pass, use Latin script and left-to-right layout. Do not add Tifinagh or Arabic-script Tamazight as separate languages; they are writing-system variants, not separate language identities.
- Do not label Kabyle as interchangeable with all Amazigh varieties. The first translation catalog must be explicitly reviewed as Tamazight/Kabyle wording appropriate to the intended Algerian audience. Other varieties (including Chaoui/Tachawit, Mozabite/Tumzabt, Chenoua and Tuareg varieties) remain possible future locale catalogs.
- The language selector must not expose an incomplete locale as if it were translated. Until a fluent-speaker-reviewed catalog exists, keep the current FR/EN/AR selector unchanged; the selected Tamazight direction is recorded here as the implementation target, not as a shipped translation.
- Preserve the existing external-LLM JSON workflow and all source/provenance safeguards in every future locale.

Implementation sequence:
1. Prepare a dedicated Tamazight/Kabyle Latin catalog, with the intended variety and terminology reviewed by a fluent speaker.
2. Add the locale to Web and Android only when catalog key parity is complete; set correct language metadata and LTR direction.
3. Test persistence, Unicode rendering, mixed-script content and fallback behavior.
4. Verify the resulting UI on Android and mobile browsers before marking the locale complete.

Reference material:
- Algerian public-sector APS service in three scripts and the Latin-script Constitution translation: Radio Algérienne reports on the [APS Tamazight launch](https://radioalgerie.dz/news/fr/article/20150502/39019.html) and [Constitution translation](https://radioalgerie.dz/news/fr/article/20160729/84853.html).
- UK Government, *Algeria Toponymic Factfile* (2026), section on Amazigh languages and Algerian orthographies: https://assets.publishing.service.gov.uk/media/69b1739195b7465160349650/Algeria_Toponymic_Factfile.pdf
- Unicode CLDR, Kabyle locale summary: https://www.unicode.org/cldr/charts/50/summary/kab.html
