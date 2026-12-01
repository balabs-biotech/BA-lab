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
| OriginKit | [Line Ripple Background](https://www.originkit.dev/components/line-ripple-background) | Noise-driven line flow, local pointer response, bounded SVG field and resize behavior | Adapted at the visual-language level: branching line fields and low-amplitude signal pulses are rendered in the isolated PixiJS scene. The OriginKit runtime is not imported. | Official component page and API description; implementation is original BA Labs code. |
| OriginKit | [Reactive Lines](https://www.originkit.dev/components/reactive-lines) | Eased curved line field, responsive bounds and offscreen pause | Reference only; pointer-reactive field is not enabled in the first scene pass because the hero artwork is non-interactive and should not compete with controls. | Official component page; no source copied. |
| React Bits | [Official component catalogue](https://www.reactbits.dev/) | Source-owned components, JS/CSS variants, text motion, backgrounds and micro-interactions | Direct React components rejected for CultureOps because the app is vanilla HTML/JS and React/Framer dependencies would be disproportionate. Native patterns may be adapted individually where useful. | Official catalogue reviewed; no React runtime or package added. |
| Vengeance UI | [Component catalogue](https://www.vengenceui.com/components) | Spotlight navigation, compact tooltips, tactile buttons, subtle number transitions | React/Tailwind registry components rejected as runtime dependencies. The existing app shell remains native; selected interaction patterns will be implemented only when they improve a specific control. | Official catalogue reviewed; no React/Tailwind/Framer dependency added. |

### Source and dependency policy

- OriginKit is used as a visual reference, not as a runtime package. The public page documents component behavior and parameters; no private/source bundle is copied.
- React Bits and Vengeance UI publish React-oriented component sources. Their catalogue patterns are not imported wholesale into this static app.
- Any later copied source must be checked for license, peer dependencies, keyboard/touch behavior, reduced-motion support and performance before it is added.
- No API keys, secrets or private registry credentials belong in this repository.

## Spatial navigation and compact shell

The five existing views now form a documented spatial cross, with Production as the central operational hub:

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

The existing shared sector particle layer is retained rather than replaced. Its sector-specific low-density configurations remain local to the existing illustration container, with links disabled so particles do not masquerade as scientific relationships. GreenTech retains repulse/push interaction; Laboratory retains a restrained bubble response; Mycology remains non-interactive. The runtime now also skips loading under data-saver mode and disconnects its pending visibility observer on page exit. PixiJS and tsParticles remain independent optional layers with the original SVG/CSS fallback.

## Non-regression boundary

This visual tranche must not change:
- Supabase migrations, tables, RPCs, policies or data.
- Authentication, authorization, organization membership or session state.
- Culture, batch, measurement, observation or analytics calculations.
- Form submissions, validation, event handlers or data synchronization.
- Existing IDs, data attributes, semantic fallback lists or keyboard access to scientific records.

## Work remaining

1. Complete the shared shell and directional navigation map without changing navigation targets or page semantics.
2. Replace the long vertical content feel with view-specific register/inspector compositions while preserving all original DOM nodes.
3. Complete the three PixiJS scene visual QA and tsParticles lifecycle review.
4. Inspect and adapt a small number of suitable motion/interactions from the reference libraries without adding a framework runtime.
5. Run existing CI and browser smoke at desktop and mobile sizes; inspect screenshots and console output.
6. Verify the GitHub Pages deployment workflow and public URL before declaring completion.
