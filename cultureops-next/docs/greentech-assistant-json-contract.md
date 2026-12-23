# GreenTech — import JSON depuis un assistant généraliste

## Objectif

Permettre à une personne qui ne connaît pas les formulaires agricoles ou informatiques de décrire son exploitation en langage naturel à un assistant généraliste (ChatGPT, Gemini ou équivalent), puis de transférer sa réponse dans CultureOps GreenTech sans connexion IA intégrée.

CultureOps ne transmet aucune donnée à un LLM et n'appelle aucun fournisseur d'IA dans ce parcours. L'utilisateur choisit son assistant, copie le prompt fourni par l'application, échange avec lui, puis colle le JSON retourné dans GreenTech.

## Parcours utilisateur

1. Ouvrir **Exploitations** et choisir « Copier le prompt IA ».
2. Coller le prompt dans un assistant généraliste et décrire une ou plusieurs fermes, serres ou parcelles en langage naturel.
3. Répondre aux questions de clarification de l'assistant si nécessaire.
4. Demander la réponse JSON finale et la copier.
5. Revenir dans GreenTech, coller le JSON et lancer la validation.
6. Examiner les sites détectés et confirmer explicitement l'import.
7. GreenTech enregistre les sites dans l'organisation authentifiée, puis actualise le registre.

La validation et l'enregistrement sont deux étapes distinctes. Un JSON collé n'est jamais enregistré automatiquement.

## Contrat versionné

- Identifiant : `cultureops.greentech.assistant-import`
- Version : `1`
- Limite actuelle : 25 sites par import.
- Types autorisés : `farm`, `greenhouse`, `plot`, `monitoring`, `other`.

Exemple :

```json
{
  "schema": "cultureops.greentech.assistant-import",
  "version": 1,
  "sites": [
    {
      "code": "FERME-01",
      "name": "Ferme familiale",
      "location_type": "farm",
      "latitude": null,
      "longitude": null,
      "crop": "olivier",
      "area_ha": 2.5,
      "soil_type": "argilo-calcaire",
      "irrigation": "goutte à goutte",
      "planting_date": "2022-03-15",
      "notes": "Parcelle en pente douce"
    }
  ]
}
```

## Règles de sûreté et qualité des données

- Le prompt interdit explicitement d'inventer des informations.
- Les coordonnées ne doivent jamais être déduites d'un nom de lieu. Elles restent toutes deux nulles si l'utilisateur ne les a pas fournies.
- Latitude et longitude doivent être fournies ensemble et rester dans leurs limites géographiques.
- Les codes proposés par le LLM sont des suggestions, pas des identifiants officiels. Ils doivent être uniques dans le lot et ne pas entrer en collision avec les codes déjà présents.
- Les surfaces sont en hectares ; les dates de plantation doivent être des dates calendaires valides au format ISO.
- Les champs contextuels autorisés sont stockés dans `locations.metadata` : culture, surface, sol, irrigation, date de plantation et notes.
- Les observations météo, données de capteurs et résultats satellite ne sont pas créés par ce contrat. Ils nécessitent leurs propres sources et validations.
- L'import utilise la session Supabase et les politiques RLS existantes. Il n'élève aucun privilège et ne contourne pas le périmètre organisationnel.
- Un import multi-sites est effectué site par site. Si un enregistrement échoue, les autres peuvent être enregistrés ; l'application affiche le bilan et l'utilisateur doit vérifier le registre avant une nouvelle tentative.

## Implémentations

- Web : `apps/web/greentech/assistant-import.mjs`, panneau Exploitations et adaptateur de données existant.
- Android : `apps/android/app/greentech/GreenTechAssistantImport.kt`, copie via presse-papiers, collage, revue et écriture via `GreenTechSiteReader`.
- Les prompts sont fournis en français, anglais et arabe standard.
- Le même identifiant et la même version de contrat sont utilisés sur Web et Android.

## Évolutions prévues

Le contrat pourra ensuite être étendu, sans casser la version 1, à des opérations distinctes : ajout d'observations terrain, inventaire de capteurs, données de culture et tâches. Chaque nouvelle famille de données devra avoir son schéma, ses validations et sa confirmation utilisateur propres.
