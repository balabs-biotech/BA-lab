# GreenTech — Journal de terrain

## Rôle

Le journal conserve les faits rapportés par l'utilisateur au sujet d'une exploitation ou d'une parcelle. Il ne constitue ni un diagnostic agronomique, ni une mesure instrumentale, ni une observation satellitaire.

Les notes sont stockées dans `public.greentech_field_notes`, séparément de `environmental_observations`. Cette séparation est intentionnelle : une déclaration humaine ne doit jamais être confondue avec une donnée calculée ou fournie par un capteur ou un service externe.

## Parcours utilisateur

1. L'utilisateur choisit une exploitation.
2. Il saisit une note directement, ou copie le prompt GreenTech dans un assistant généraliste.
3. L'assistant échange en langage naturel et retourne un objet JSON.
4. L'utilisateur colle le JSON dans CultureOps.
5. CultureOps valide le contrat et affiche un aperçu.
6. L'utilisateur confirme explicitement l'enregistrement.

Aucun appel automatique à un LLM n'est effectué. Le contenu n'est pas envoyé à un fournisseur externe par CultureOps.

## Contrat JSON

Identifiant : `cultureops.greentech.assistant-import`

Version actuelle : `2`

La version 2 ajoute `field_notes` au contrat des sites. Une note contient :

- `site_code` : code exact d'un site présent dans la réponse ou déjà enregistré ;
- `title` : titre de 1 à 120 caractères ;
- `description` : déclaration fidèle de 1 à 4 000 caractères ;
- `category` : `general`, `crop`, `soil`, `water`, `weather`, `equipment` ou `other` ;
- `observed_at` : date ISO `YYYY-MM-DD`, ou `null`.

Le contrat accepte jusqu'à 100 notes par import. Les versions 1 et 2 restent lisibles. La version 1 correspond aux imports de sites antérieurs sans notes de terrain.

Règles de génération : ne jamais inventer de fait, de date ou de coordonnée ; ne pas déduire des coordonnées depuis un nom de lieu ; ne pas transformer une déclaration en diagnostic phytosanitaire.

## Provenance et sécurité

- `input_method=manual` : saisie directe dans CultureOps.
- `input_method=external_llm` : contenu préparé par un assistant externe, puis relu et confirmé par l'utilisateur.
- `metadata.origin` conserve cette distinction.
- `recorded_by` reçoit par défaut `auth.uid()` côté base.
- Les accès sont limités à l'organisation via RLS et `private.is_org_member(organization_id)`.
- Le site parent est référencé avec une clé étrangère composite `(organization_id, location_id)`, pour empêcher les rattachements inter-organisations.

## Limites actuelles

- Le journal est une saisie déclarative ; il ne certifie pas la véracité de l'observation.
- Les notes ne sont pas encore fusionnées dans une chronologie commune avec les séries météo, capteurs ou satellites.
- Les parcours Android et Web sont implémentés ; la validation sur appareil, l'accessibilité TalkBack, le mode hors ligne et les conflits de synchronisation restent à tester.
- La migration doit être appliquée par le processus Supabase du projet avant que la fonctionnalité soit disponible sur un environnement déployé.

## Vérifications

Le contrôle GreenTech Web exécute les vérifications de structure, de localisation, d'authentification, de données, d'import JSON et le contrat de migration du journal. Les tests unitaires Android sont présents mais ne sont pas remplacés par une validation sur appareil.
