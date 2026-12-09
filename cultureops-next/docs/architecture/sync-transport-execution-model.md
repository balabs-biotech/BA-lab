# Synchronisation — modèle d'exécution du transport

**Statut :** décision technique proposée, à valider avant modification de l'API runtime.  
**Périmètre :** CultureOps Next, branche `cultureops-next/rust-first`.  
**Effet immédiat :** aucun changement de code, de backend ou de progression.

## Constat vérifié

Le runtime expose actuellement :

```rust
pub trait SyncTransportPort {
    type Error;

    fn send(
        &self,
        envelope: &SyncTransportEnvelope,
    ) -> Result<SyncServerResponse, Self::Error>;
}
```

Les fonctions `send_validated_envelope` et `dispatch_claimed_delivery` appellent ce port de manière synchrone. Le worker one-shot propage lui aussi ce modèle d'appel.

Le workspace cible Rust 1.77. Les plateformes décidées pour CultureOps Next sont Android natif et Web navigateur. Le port est générique (dispatch statique) et le runtime ne dépend actuellement d'aucun exécuteur asynchrone ni client HTTP.

## Problème

Un transport HTTP natif peut être exposé par un client bloquant, mais l'API Fetch du navigateur est asynchrone. Faire attendre le navigateur sur une fonction synchrone n'est pas une abstraction portable. Ajouter un client HTTP bloquant dans le runtime commun lierait également le cœur de synchronisation à un modèle d'exécution qui ne convient pas à toutes les plateformes.

Le problème précède le choix du client HTTP : même avec un format wire approuvé, le port actuel impose une méthode synchrone à chaque adaptateur.

## Décision proposée

Faire évoluer le port de transport et la chaîne de dispatch vers un modèle asynchrone, sans introduire d'exécuteur dans les crates métier ou dans le runtime commun.

Forme minimale envisagée, compatible avec la version minimale Rust déclarée :

```rust
pub trait SyncTransportPort {
    type Error;

    async fn send(
        &self,
        envelope: &SyncTransportEnvelope,
    ) -> Result<SyncServerResponse, Self::Error>;
}
```

La fonction de dispatch et le worker one-shot deviennent eux aussi asynchrones et attendent ce port. Le runtime reste générique sur l'implémentation concrète ; aucun objet `dyn SyncTransportPort` n'est requis par l'architecture actuelle.

### Contraintes de conception

1. **Pas d'exécuteur commun.** Android et Web pilotent l'exécution depuis leurs runtimes de plateforme. Le crate runtime ne choisit ni Tokio, ni async-std, ni un exécuteur navigateur.
2. **Pas de contrainte `Send` dans le contrat commun par défaut.** Les futures issues d'API navigateur peuvent être non-`Send`. Un adaptateur natif qui a besoin d'une tâche `Send` peut imposer cette contrainte à sa propre frontière, sans l'imposer au contrat partagé.
3. **Pas de changement de responsabilité.** Le transport effectue l'échange authentifié et la traduction wire stricte. Le runtime conserve validation d'enveloppe, contrôle de lease, validation du reçu et persistance locale.
4. **Timeout et annulation conservateurs.** Un timeout, une annulation après dispatch ou une perte de réponse restent un résultat inconnu. L'opération garde le même identifiant, les mêmes octets canoniques et le même digest ; aucune réponse inconnue ne devient un acquittement.
5. **Lease toujours bornée.** La durée maximale du bail doit couvrir le délai de requête et la marge de persistance. Une réponse qui revient après expiration ne peut pas acquitter localement, même si le serveur a réussi.
6. **Pas de dépendance HTTP dans le runtime.** Les adaptateurs peuvent utiliser des clients différents. Le choix concret (Fetch côté navigateur, client natif côté Android) intervient après le contrat wire.
7. **Pas de dépendance de sérialisation dans Core.** Les DTO wire et leurs codecs restent hors du domaine métier. Le format JSON, les champs et les statuts ne sont pas définis par cette décision.

## Alternatives écartées

| Option | Motif |
|---|---|
| Garder `send()` synchrone et bloquer le navigateur | Incompatible avec le modèle Fetch ; risque de blocage du thread UI |
| Introduire un client HTTP bloquant dans le runtime commun | Couple le runtime à une implémentation et ne résout pas la cible Web |
| Ajouter immédiatement Tokio ou un exécuteur au runtime | Déplace une décision de plateforme dans une crate commune et ajoute une dépendance non nécessaire au contrat |
| Ajouter maintenant un adaptateur HTTP avec des champs JSON supposés | Le contrat wire et le mapping des réponses ne sont pas approuvés ; risque de fausse compatibilité |

## Plan de migration si la décision est approuvée

1. Ajouter des tests de contrat asynchrone avec un transport fake retournant des futures immédiatement prêtes ; vérifier qu'aucun appel ne se produit avant validation de l'enveloppe et du lease.
2. Convertir `SyncTransportPort`, `send_validated_envelope`, `dispatch_claimed_delivery` et le worker one-shot en fonctions asynchrones, sans modifier l'ordre read → claim commit → network → outcome commit.
3. Ajouter des tests de timeout/annulation et de réponse tardive : résultat inconnu, aucune persistance de succès, récupération par la même identité d'opération.
4. Vérifier le workspace avec le Rust minimum 1.77, rustfmt, tous les tests et Clippy.
5. Seulement ensuite, implémenter le codec wire versionné et les adaptateurs HTTP natifs/navigateur sur un contrat approuvé.

## Critères d'acceptation

- Le runtime partagé compile sans dépendance à un exécuteur ni à un client HTTP.
- Le transport asynchrone est attendu avant toute tentative de persistance d'outcome.
- Les invariants de scope, opération, digest, capacités et lease restent inchangés.
- Un timeout ou une annulation ne peut jamais être assimilé à `Applied` ou `AlreadyApplied`.
- Le stockage local ne dépend pas de la représentation JSON ou HTTP.
- Les adaptateurs Android et Web peuvent fournir des implémentations distinctes du même port.

## Incidence sur la progression

Aucun jalon n'est crédité par cette proposition. Le worker interne reste à **87,0 %**, la synchronisation officielle à **50,0 %** et le global pondéré à **48,72 %**. Le transport HTTP concret, le serveur idempotent et les intégrations Android/Web restent non livrés.
