# BAL — système d’identité visuelle

Référence active de l'identité du site public BAL — Biotechnologie Appliquée, implanté à Sétif, Algérie.

## Logo officiel

Le fichier `assets/bal-biotechnologie-appliquee.svg` contient le lockup fourni par la direction de BAL : symbole ramifié bleu et or, lettrage BAL et signature « Biotechnologie Appliquée ». Il est utilisé dans l'en-tête, le pied de page et l'explorateur 2D. Ne pas recréer le lettrage avec une police de substitution et ne pas déformer le rapport largeur/hauteur.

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
- Les feuilles historiques chargées avant elle conservent les règles de structure, d'animation et de composants nécessaires. Les principaux anciens tokens de palette (graphite/forest/copper/mineral/paper) ont été migrés vers les valeurs BAL dans les 12 feuilles historiques et dans les styles inline de la page.
- Les doublons de présentation de l'identité ont été retirés de la couche finale ; les alias de compatibilité sont regroupés en tête du fichier pour faciliter leur migration.
- Les 12 feuilles historiques ne sont pas supprimées à ce stade : elles portent encore des responsabilités structurelles et interactives. Leur fusion devra être faite par composants, avec tests visuels, et non par suppression globale.
- Ne pas ajouter une nouvelle feuille de surcharges pour corriger un élément : corriger le composant propriétaire ou cette couche d'identité.

## Périmètre

Cette identité concerne le site public `ecosystem/` et son explorateur 2D. Elle ne modifie ni les applications opérationnelles, ni le Batch Tracker, ni BA Labs Academy.

## Direction artistique du site

- Dominante : bleu nuit `#071B36` pour l'identité institutionnelle et les fonds principaux.
- Or `#C58A3E` et or clair `#E1B86D` : accents premium, filets, repères, états actifs et appels à l'action, sans couvrir de grandes surfaces.
- Bleu profond `#102B49` : profondeur des panneaux et cartes.
- Bleu pétrole `#087EAA` et cyan `#16A6C6` : accents scientifiques et interactions, utilisés avec parcimonie.
- Ivoire `#F3EEE3` : contraste éditorial ponctuel, notamment pour les zones de lecture ou le support du logo.
- Anthracite `#17212B` : texte sombre et surfaces complémentaires.

## Typographie et composition

- Utiliser une sans-serif contemporaine, nette et lisible pour l'interface.
- Respecter la signature typographique intégrée au logo officiel : aucun texte de substitution à l'intérieur du lockup.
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
