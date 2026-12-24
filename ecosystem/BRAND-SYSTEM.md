# BAL — système d’identité visuelle

Référence active de l'identité du site public BAL — Biotechnologie Appliquée, implanté à Sétif, Algérie.

## Logo principal — source fournie

- Source de référence : `../brand-assets/bal-logo-dark.png` (fichier fourni dans la bibliothèque de marque le 24 décembre 2026).
- Le fichier est le lockup horizontal complet utilisé comme master par les sources de l'animation BAL v2.
- L'en-tête et le pied de page du site public doivent utiliser cette source sans redessiner le symbole ni reconstruire le lettrage.
- Respecter le rapport largeur/hauteur et utiliser `object-fit:contain`.

## Fichiers historiques à ne pas traiter comme sources maîtresses

- `assets/bal-biotechnologie-appliquee.svg` : reconstruction vectorielle expérimentale du 23 décembre 2026. Elle n'est plus utilisée par l'en-tête ni le pied de page. La conserver temporairement pour traçabilité ; ne pas la réutiliser comme logo officiel.
- `assets/bal-mark.svg` : variante de symbole utilisée comme favicon. Conservée en attendant une comparaison visuelle explicite avec le symbole officiel fourni dans la bibliothèque de marque.

## Palette de référence

| Token | Valeur | Usage |
|---|---|---|
| Bleu nuit | `#071B36` | Fond institutionnel dominant et grandes surfaces |
| Bleu profond | `#102B49` | Cartes, navigation et surfaces secondaires |
| Bleu pétrole | `#087EAA` | Accent scientifique et éléments interactifs |
| Cyan | `#16A6C6` | Accent lumineux, focus et survols |
| Or | `#C58A3E` | Actions, filets et détails institutionnels |
| Or clair | `#E1B86D` | Titres accentués et micro-typographie |
| Ivoire | `#F3EEE3` | Fonds de présentation du logo et contrastes clairs |
| Anthracite | `#17212B` | Texte et surfaces sombres complémentaires |

## Source de vérité CSS

- `bal-brand-identity.css` est l'unique source de vérité des tokens de marque `--bal-*` et des alias de compatibilité.
- Les feuilles historiques chargées avant elle conservent les règles de structure, d'animation et de composants nécessaires.
- Les 12 feuilles historiques ne sont pas supprimées à ce stade : elles portent encore des responsabilités structurelles et interactives. Leur fusion devra être faite par composants, avec tests visuels, et non par suppression globale.
- Ne pas ajouter une nouvelle feuille de surcharges pour corriger un élément : corriger le composant propriétaire ou cette couche d'identité.

## Périmètre

Cette identité concerne le site public `ecosystem/` et son explorateur 2D. Elle ne modifie ni les applications opérationnelles, ni le Batch Tracker, ni BA Labs Academy.

## Direction artistique du site

- Dominante : bleu nuit `#071B36`.
- Or `#C58A3E` et or clair `#E1B86D` : accents premium, filets, repères, états actifs et appels à l'action.
- Bleu profond `#102B49` : profondeur des panneaux et cartes.
- Bleu pétrole `#087EAA` et cyan `#16A6C6` : accents scientifiques et interactions, avec parcimonie.
- Ivoire `#F3EEE3` : contraste éditorial ponctuel, notamment pour les zones de lecture ou le support du logo.
- Anthracite `#17212B` : texte sombre et surfaces complémentaires.

## Typographie et composition

- Utiliser une sans-serif contemporaine, nette et lisible pour l'interface.
- Respecter intégralement la signature typographique intégrée au logo officiel : aucun texte de substitution à l'intérieur du lockup.
- Préserver une hiérarchie éditoriale nette, des largeurs de lecture maîtrisées et des espacements généreux.
- Utiliser les dégradés bleu/or avec retenue ; éviter les effets métalliques excessifs sur les éléments d'interface.

## Accessibilité et responsive

- Focus clavier visible et contrasté.
- Cibles tactiles adaptées aux écrans mobiles.
- Mise en page adaptée au desktop, à la tablette et au mobile.
- Préférences `prefers-reduced-motion` respectées.

## Maintenance et régressions

- Conserver les tests d'identité et les tests navigateur du site public.
- Après modification du logo, vérifier son chargement dans l'en-tête, le pied de page et l'explorateur 2D.
- Toute modification du moteur interactif doit rester isolée et suivre `REGRESSION-POLICY.md`.
- Ne pas remplacer l'expérience 3D/2D ou ses interactions dans le cadre d'une simple harmonisation graphique.
