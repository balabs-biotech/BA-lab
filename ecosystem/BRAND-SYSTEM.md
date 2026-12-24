# BAL — système d’identité visuelle

Référence active de l'identité du site public BAL — Biotechnologie Appliquée, implanté à Sétif, Algérie.

## Logos officiels fournis — variantes d'usage

- `../brand-assets/bal-logo.png` : lockup horizontal à lettrage bleu nuit. C'est la variante à utiliser sur les fonds clairs ivoire de l'en-tête et du pied de page du site public ; elle évite le lettrage blanc peu lisible sur beige.
- `../brand-assets/bal-logo-dark.png` : lockup horizontal à lettrage blanc, fourni dans la même bibliothèque et utilisé comme master de composition par l'animation BAL v2. À réserver aux fonds suffisamment sombres ; ne pas l'utiliser sur un panneau ivoire.
- `../brand-assets/bal-mark.png` et `../brand-assets/app-32x32.png` : symbole seul pour les petites tailles et l'icône du navigateur. Le site utilise les fichiers fournis `favicon.ico`, `app-32x32.png` et `apple-touch-icon.png`.
- Conserver les proportions natives des lockups et utiliser `object-fit:contain`. Ne jamais redessiner le symbole ni reconstruire le lettrage.

## Fichiers historiques à ne pas traiter comme sources maîtresses

- `assets/bal-biotechnologie-appliquee.svg` : reconstruction vectorielle expérimentale du 23 décembre 2026. Elle n'est plus utilisée par l'en-tête ni le pied de page. La conserver temporairement pour traçabilité ; ne pas la réutiliser comme logo officiel.
- `assets/bal-mark.svg` : ancienne variante de symbole encapsulant une image WebP. Elle n'est plus référencée comme favicon par la page d'accueil ; la conserver temporairement pour traçabilité jusqu'à validation de la suppression.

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

- `bal-brand-identity.css` est la source de vérité des tokens `--bal-*` pour le site public et son explorateur.
- `shared/bal-brand-identity.css` applique les mêmes références officielles au portail CultureOps Next et aux espaces GreenTech, Mycology et Laboratory. Il ne redessine aucun élément du logo ; il ne fait que gérer son affichage et les tokens d'interface.
- Les feuilles historiques chargées avant chaque couche d'identité conservent les règles de structure, d'animation et de composants nécessaires.
- Les 12 feuilles historiques ne sont pas supprimées à ce stade : elles portent encore des responsabilités structurelles et interactives. Leur fusion devra être faite par composants, avec tests visuels, et non par suppression globale.
- Ne pas ajouter une nouvelle feuille de surcharges pour corriger un élément : corriger le composant propriétaire ou cette couche d'identité.

## Périmètre

Cette identité couvre le site public `ecosystem/`, son explorateur 2D et les applications CultureOps Next : portail, GreenTech, Mycology et Laboratory. BA Labs Academy conserve son propre système d'interface tout en pouvant réutiliser les ressources officielles de `brand-assets/`.

## Direction artistique du site

- Dominante : bleu nuit `#071B36`.
- Or `#C58A3E` et or clair `#E1B86D` : accents premium, filets, repères, états actifs et appels à l'action.
- Bleu profond `#102B49` : profondeur des panneaux et cartes.
- Bleu pétrole `#087EAA` et cyan `#16A6C6` : accents scientifiques et interactions, avec parcimonie.
- Ivoire `#F3EEE3` : contraste éditorial ponctuel, notamment pour les zones de lecture ou le support du logo.
- Anthracite `#17212B` : texte sombre et surfaces complémentaires.

## Déclinaison des espaces CultureOps

- Socle commun : bleu nuit `#071B36`, bleu profond `#102B49`, ivoire `#F3EEE3`, filets or/cuivre `#C58A3E`.
- GreenTech : accent cyan `#16A6C6` pour les interactions et les repères environnementaux.
- Mycology : accent cuivre-or `#C58A3E` pour les cultures, lignées et opérations biologiques.
- Laboratory : accent bleu pétrole `#087EAA` pour les mesures, protocoles et instruments.
- Les fonds restent sombres et lisibles ; les accents de domaine distinguent les espaces sans créer trois identités indépendantes.
- Les applications utilisent `bal-logo-dark.png` sur leurs surfaces sombres et les icônes BAL fournies pour les favicons. Le symbole Y et le lettrage ne doivent pas être reconstruits.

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
