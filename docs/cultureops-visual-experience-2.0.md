# CultureOps Visual Experience 2.0 — implementation record

Status: in progress  
Scope: presentation, navigation and visual ergonomics only  
Hosting: GitHub Pages  
Application stack: shared HTML template, CSS and vanilla JavaScript

## Art-direction comparison

| Direction | Composition and motion | Strength | Cost / decision |
|---|---|---|---|
| Instrumental console | Compact command shell, dense scientific registers, restrained signal motion | Strong daily-use efficiency and instrument credibility | Too technical if used alone; retained as the interaction and information hierarchy |
| Hybrid biological research environment | Instrumental shell plus three distinct sector scenes, layered records and spatial transitions | Balances scientific control with living biological identity | **Selected** because it directly matches the approved Hybrid Scientific / Biological direction |
| Cinematic immersive canvas | Full-bleed scenes, parallax and large motion surfaces | High visual impact | Rejected for daily operations: weak information density, mobile/GPU cost and unnecessary distraction |

## Existing architecture — verified on main

- batch-tracker/workspace.html: shared workspace template and existing functional DOM.
- batch-tracker/workspace-entry.js: shared static bootstrap for the three sector entry points.
- batch-tracker/workspace-pages.js: five existing workspace pages and horizontal navigation.
- batch-tracker/workspace-visuals.js: current sector hero illustrations and deferred tsParticles.
- batch-tracker/mycology-lineage-visuals.js: PixiJS graph driven by existing culture-lineage DOM data.
- batch-tracker/laboratory-process-visuals.js: PixiJS process map derived from persisted stage statuses.
- batch-tracker/styles/horizontal-pages.css: current horizontal page composition.
- batch-tracker/styles/editorial-harmonization.css: existing shared editorial surface layer.
- scripts/test-workspace-visual-system.mjs: existing visual-system regression guards.
- .github/workflows/ci.yml: repository CI and visual-system test entry point.
- .github/workflows/cultureops-browser-smoke.yml: desktop/mobile browser smoke workflow.

The shared app is not a React application. No framework migration or package dependency is introduced by this work.

## PixiJS sector scene module

New module: batch-tracker/cultureops-pixi-scenes.js

- Uses the pinned PixiJS 8.17.1 runtime through a lazy dynamic import.
- Creates a bounded canvas only inside the existing sector illustration.
- Mycology: branching hyphal-network abstraction with reconnecting filaments and pulsing nodes.
- GreenTech: root/rhizosphere branching abstraction with environmental flow nodes.
- Laboratory: instrumentation rings, orbital traces and process signal nodes.
- These are procedural visual metaphors, not measurements, lineage facts, environmental readings or experimental records.
- The existing SVG/HTML illustration remains the fallback if PixiJS fails, motion is reduced, data saver is active or WebGL cannot initialize.
- The scene pauses when the document is hidden; it is created only after intersection; resize observers and ticker are released on page exit.
- Mobile density, frame rate and pixel ratio are reduced.

The module is loaded by the shared bootstrap after the existing sector SVG visual runtime. No business module, Supabase client, authentication state, data query, form handler or persisted record is imported or modified.

## Visual reference register

| Reference | Component / page examined | Intended lesson | CultureOps decision | Provenance |
|---|---|---|---|---|
| OriginKit | [Line Ripple Background](https://www.originkit.dev/components/line-ripple-background) | Simplex-noise line field, pointer swirl/push, adjustable count/movement/length, responsive sizing, single-path SVG | Reference only. The procedural PixiJS scenes use bounded branching line systems, but do not reproduce its cursor-flow algorithm. | Official demo/API inspected. The public page exposes a “Get this Component” action rather than a readable source listing; no source was copied or imported. |
| OriginKit | [Reactive Lines](https://www.originkit.dev/components/reactive-lines) | Cursor-reactive curved line count/curvature, eased mouse-follow, bounded line count and automatic offscreen/tab pause | Rejected as a direct integration: the sector artwork is deliberately non-interactive; the performance lesson is already handled by IntersectionObserver and ticker suspension. | Official demo/API inspected; source listing was not publicly exposed in the page capture. No source copied. |
| React Bits | [AnimatedContent](https://www.reactbits.dev/animations/animated-content) — source: DavidHDev/react-bits, src/content/Animations/AnimatedContent/AnimatedContent.jsx | Directional entry, opacity/transform, easing, stagger, scroll threshold, reduced-motion branch and cleanup | Adapted selectively: CultureOps uses directional View Transitions with short transform/opacity motion; keyboard navigation is immediate and reduced-motion disables transitions. GSAP/ScrollTrigger are not imported. | Source and demo reviewed at commit 249231e. Source imports React hooks, gsap and ScrollTrigger; direct component rejected for this vanilla app. |
| Vengeance UI | [Spotlight Navbar](https://www.vengenceui.com/components/spotlight-navbar) — source: Ashutoshx7/VengeanceUI, src/components/ui/spotlight-navbar.tsx | Pointer-local radial spotlight, active-item ambience, CSS variables, hover/focus states and listener cleanup | Adapted: a restrained pointer-local radial highlight is implemented on existing workspace tabs with native pointer events and CSS. The navigation targets and tab semantics are unchanged. | Demo and source reviewed at commit ca561b5. Source imports React hooks, framer-motion and project utility classes; direct component rejected. |

### Source and dependency policy

- OriginKit is used as a visual reference, not as a runtime package. The public page documents component behavior and parameters; no private/source bundle is copied.
- React Bits and Vengeance UI publish React-oriented component sources. Their catalogue patterns are not imported wholesale into this static app.
- Any later copied source must be checked for license, peer dependencies, keyboard/touch behavior, reduced-motion support and performance before it is added.
- No API keys, secrets or private registry credentials belong in this repository.

## Engine documentation reviewed

- PixiJS 8 Application guide: https://pixijs.com/8.x/guides/components/application — async Application.init, stage graph, TickerPlugin start/stop, renderer resize and destroy lifecycle. The scene module uses the same v8 lifecycle: async init, a private ticker, manual ResizeObserver sizing, visibility-driven start/stop and child destruction on teardown.
- tsParticles v4 options: https://particles.js.org/docs/documents/tsParticles_Engine.Options.html — fpsLimit, detectRetina, pauseOnBlur and pauseOnOutsideViewport. The shared runtime uses a 24–30 FPS cap, disables retina scaling, and pauses when the canvas is outside the viewport or the tab loses focus.
- tsParticles performance guide: https://particles.js.org/options/performance — low particle counts, few active interaction modes, reduced retina cost and explicit lifecycle control. CultureOps uses 4–10 particles per sector and only the interactions needed by that sector.

No filters, emitters, 3D renderer, or full-screen canvas are introduced.

## Spatial navigation and compact shell

The five existing views now form a documented spatial cross, with Production as the central operational hub. The existing cards are also arranged into distinct main surfaces and inspector rails: Mycology culture catalogue, GreenTech plant register, production lot register/comparison, observation import/history, and analytics filters/summary. Overview retains its existing metrics/activity composition.

- Up from Production: Overview.
- Down from Production: Analytics.
- Left from Production: Cultures.
- Right from Production: Observations.
- Each outer view returns toward Production on its reciprocal direction.

All five tabs remain directly accessible in the persistent navigation. Each page also exposes only its valid neighbouring directional commands. Arrow keys operate the spatial map from the workspace surface; the tab strip retains its standard left/right ARIA tab behavior. Keyboard-triggered navigation is immediate, while pointer/touch commands may use the short directional View Transition. Touch swipes are limited to the non-interactive page header/footer so form fields, charts and vertical document scrolling are not hijacked.

The authenticated shell now exposes the active universe label and reduces the duplicated landing-page hero into a compact context strip. The page title header is also reduced in height. Existing sector accent colors remain unchanged.

## Validation status

- Static assertions added to scripts/test-workspace-visual-system.mjs for three distinct PixiJS branches, pinned runtime, fallback policy, reduced motion, offscreen pause and cleanup.
- CI now runs node --check batch-tracker/cultureops-pixi-scenes.js.
- Automated CI and browser smoke are pending on the pull request.
- Desktop/tablet/mobile visual review and public GitHub Pages verification are not yet complete.

## tsParticles lifecycle refinement

The existing shared sector particle layer is retained rather than replaced. Its sector-specific low-density configurations remain local to the existing illustration container. Mycology uses a very restrained proximity-link layer (72px distance, 0.13 opacity, 0.55px width) to evoke spore proximity; these links are ambient effects, never lineage data. GreenTech retains repulse/push interaction; Laboratory retains a restrained bubble response. The runtime skips loading under data-saver mode and disconnects its pending visibility observer on page exit. PixiJS and tsParticles remain independent optional layers with the original SVG/CSS fallback.

## Non-regression boundary

This visual tranche must not change:
- Supabase migrations, tables, RPCs, policies or data.
- Authentication, authorization, organization membership or session state.
- Culture, batch, measurement, observation or analytics calculations.
- Form submissions, validation, event handlers or data synchronization.
- Existing IDs, data attributes, semantic fallback lists or keyboard access to scientific records.

## Work remaining

1. Complete visual QA of the shared shell, directional map and view-specific register/inspector compositions.
2. Complete the three PixiJS scene visual QA and tsParticles lifecycle review.
3. Obtain a fresh passing CI and browser-smoke run on the latest pull-request head; inspect desktop, tablet and mobile screenshots and console output.
4. Confirm no business or backend regressions.
5. Merge under repository protections and verify the GitHub Pages deployment and public URL.


## QA correction tranche — 2026-12-01

- Restored the authenticated sector illustration as a compact shell strip. The prior editorial rule hid the complete app hero, which also hid the PixiJS scene; the revised treatment removes the long description and tags while retaining the sector scene.
- Aligned the PixiJS palette with the existing BA Labs accents: Mycology copper, GreenTech botanical green and Laboratory scientific blue.
- Expanded the browser matrix to desktop (1440), tablet (834), mobile (390) and compact mobile (360).
- Added no-preference PixiJS mount checks on desktop and mobile for each of the three universes, with the authenticated shell visible. The explicit PixiJS failure-path test remains.
- Static regression guards now assert the compact authenticated scene, sector palette values and tablet/mobile PixiJS coverage.

These changes are committed to the existing cultureops/visual-experience-2 branch. CI and browser execution are pending; no visual QA, merge or publication is claimed until their results and the public deployment are verified.



- Corrected the tsParticles CDN bootstrap to load the v4 engine before the v4 slim bundle, matching the official installation sequence. Browser smoke now checks the actual particle canvas and tests independent PixiJS and tsParticles failure paths.

## Additional catalogue screening

The wider reference catalogues were screened to avoid importing effects that would weaken scientific readability or introduce unnecessary framework dependencies.

| Library | Candidates screened | Decision |
|---|---|---|
| React Bits | Split Text, Blur Text, Count Up, Glow Cursor, plus the Text, Animations and Background categories | No direct integration. Split/blur reveals are unsuitable for frequently read scientific labels and multilingual records; Count Up is not used to animate measured values; Glow Cursor adds persistent pointer ambience without an operational purpose. The retained AnimatedContent pattern is adapted through native View Transitions rather than its React/GSAP runtime. |
| Vengeance UI | Spotlight Navbar, Animated Tooltip, Liquid Button, Wave Grid, Light Lines, Interactive Particles | Spotlight Navbar is adapted as a native pointer-local highlight on existing tabs. Animated Tooltip and the more theatrical button/background effects are rejected for this dense, touch-first scientific workspace; no React or Framer Motion dependency is added. |
| OriginKit | Line Ripple Background and Reactive Lines | Visual behavior reviewed at the official component pages. Kept as design references only; no copied source or runtime dependency because the public page did not expose a readable source listing. The bounded PixiJS line systems and existing intersection-aware lifecycle are implemented independently. |

Source inspection confirmed that React Bits AnimatedContent imports React hooks, GSAP and ScrollTrigger, while Vengeance Spotlight Navbar imports React hooks, Framer Motion and project utility classes. Those runtime dependencies are not appropriate for this vanilla JavaScript workspace. Their useful motion principles are implemented with existing DOM elements, native pointer events, CSS and the browser View Transitions API.
