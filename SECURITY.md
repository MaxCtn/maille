# Sécurité

## Signaler une faille

[Écris un signalement privé](https://github.com/MaxCtn/maille/security/advisories/new), pas un ticket public. Dis comment la
reproduire, avec des données inventées : jamais de relevé, d'IBAN, de clé `.pem` ni de clé API.

C'est un projet personnel : la réponse vient en quelques jours, pas en quelques heures. Seule la dernière version est corrigée.

## Ce que Maille protège

- **Tes codes bancaires** : ils ne passent jamais par Maille. Tu te connectes sur le site de ta banque.
- **Tes comptes, en lecture seule** : le code ne contient aucun appel qui déplace de l'argent.
- **Tes fichiers** : dossier et fichiers réservés à ta session. La clé API Anthropic est dans le trousseau du système.
  Sur Mac, seule Maille la relit ; après une mise à jour, le Mac te demande si la nouvelle version y a droit.
- **L'interface** : elle n'a pas accès au réseau (sa politique de sécurité l'interdit). Tout passe par le cœur en Rust, vers
  les seules adresses listées dans [CONFIDENTIALITE.md](CONFIDENTIALITE.md), en HTTPS et sans suivre de redirection.
- **Les versions publiées** : GitHub les fabrique à partir de ce dépôt et les signe. Le README dit comment le vérifier.

## Ce que Maille ne protège pas

- Quelqu'un qui ouvre ta session, ou un logiciel malveillant qui tourne dedans : les fichiers ne sont pas chiffrés par l'app.
- Ce que tu envoies à Claude, une fois chez Anthropic.
- L'app n'est signée ni par Apple ni par Microsoft : télécharge-la ici, et nulle part ailleurs.
