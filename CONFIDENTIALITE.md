# Confidentialité

Maille est un logiciel que tu installes sur ton ordinateur. Tes comptes y restent. **L'éditeur n'y a jamais accès** : il n'a
ni serveur, ni compte utilisateur, ni statistiques, ni rapport d'erreur automatique.

Cette page sert aussi de politique de confidentialité à l'application que tu crées à ton nom chez Enable Banking pour relier
ta banque.

## Ce que Maille garde, et où

Tout est dans un seul dossier, lisible par ta session seulement. L'écran Réglages l'ouvre d'un clic.

| Système | Dossier |
|---|---|
| Mac | `~/Library/Application Support/Maille` |
| Windows | `%LOCALAPPDATA%\io.github.maxctn.maille\donnees` |
| Linux | `~/.local/share/Maille` |

Dedans : tes opérations, tes soldes, tes règles de classement, tes abonnements, ta clé et tes accords Enable Banking, la
conversation avec l'assistant et ce que tu l'as laissé retenir. Ta clé API Anthropic, si tu en donnes une, va dans le trousseau du
système.

Ces fichiers ne sont pas chiffrés par Maille : quelqu'un qui ouvre ta session peut les lire. Active FileVault sur Mac, ou
BitLocker sur Windows.

## Ce qui sort de ton ordinateur

Rien sans un clic de ta part.

| Vers | Quand | Quoi |
|---|---|---|
| `api.enablebanking.com` | Tu relies une banque, ou tu cliques sur « Mettre à jour » | La demande de lire tes comptes, signée avec ta clé. Enable Banking va les chercher auprès de ta banque et te les renvoie. Tu te connectes sur le site ou dans l'appli de ta banque : Maille ne voit jamais tes codes. |
| `maxctn.github.io` | Ta banque te renvoie vers Maille | Une page fixe, hébergée par GitHub, rouvre l'app. Son adresse contient un code à usage unique, inutilisable sans la clé gardée sur ton ordinateur. La page n'enregistre rien et ne l'envoie nulle part. |
| `api.anthropic.com` | Tu écris à l'assistant de Maille avec ta clé API | Ta question et des résumés de tes comptes (voir plus bas). |
| Ton app Claude | Tu as ajouté Maille à Claude, et tu lui poses une question sur ton argent | Les mêmes résumés, lus sur ton ordinateur par ton app Claude, qui les envoie à Anthropic avec ta conversation. |
| `api.github.com` | Tu cliques sur « Chercher une mise à jour » | Une demande du numéro de la dernière version. |

### Ce que Claude reçoit

- **Des totaux** : soldes par type de compte, revenus, dépenses et épargne de chaque mois sur un an, par catégorie.
- **Les prélèvements prévus**, avec leur catégorie, leur date et leur montant.
- **Tes abonnements**, sous le nom d'une enseigne que Maille connaît (Netflix, Deezer…). Les autres sont comptés sans leur nom.
- **Les enseignes connues d'une catégorie** (Carrefour, SNCF…), quand il en demande le détail. Un commerce que Maille ne
  connaît pas est compté sans être nommé : il peut porter le nom de quelqu'un, ou dire ta ville. Un réseau de bus ou de
  métro devient « Transports en commun ». Aucun nom non plus pour la santé, le logement, les virements, les placements et
  les revenus. Seule limite : quelqu'un qui s'appelle comme une enseigne (Leclerc, Picard) peut être pris pour elle.
- **Tes placements par type** (actions, fonds, crypto…), sans le nom d'aucun titre.
- **Ce que tu l'as laissé retenir** de vos conversations. Il propose, l'app te montre le texte, et rien n'est gardé sans ton
  accord. Le fichier se lit et s'efface.

Il ne reçoit jamais la liste de tes opérations, un nom de personne, un IBAN ou un numéro de compte. Dans Maille, « Voir ce
qu'il reçoit » montre mot pour mot le résumé qu'il lit : soldes, mois, prélèvements prévus, abonnements. S'il demande en plus
le détail d'une catégorie ou de tes placements, la discussion le dit.

L'assistant de Maille peut chercher sur le web, mais seulement sur [cette liste de sites](core/src/conseiller/sites.json) :
services publics, associations, presse, banques et courtiers. Il a pour consigne de ne jamais y mettre ton nom, ta ville ni
tes montants. Chaque recherche s'affiche au-dessus de sa réponse, et ses liens ne s'ouvrent que vers ces sites. Dans ton app
Claude, c'est elle qui cherche, avec ses propres réglages.

## Effacer

- **Une banque** : écran Comptes, « Retirer ». L'accord est annulé chez Enable Banking ; sans connexion internet à ce
  moment-là, il s'éteint tout seul à sa date de fin.
- **Tout** : écran Réglages, « Effacer toutes mes données ». Les accords sont annulés, la clé API oubliée, les fichiers de
  Maille supprimés.
- **L'application créée chez Enable Banking** : dans ton espace sur [enablebanking.com](https://enablebanking.com/cp/applications).

## Les services que tu utilises à ton nom

Enable Banking, Anthropic et GitHub ont leurs propres règles, et c'est avec eux que tu passes un accord :
[Enable Banking](https://enablebanking.com/privacy-policy/), [Anthropic](https://www.anthropic.com/legal/privacy),
[GitHub](https://docs.github.com/fr/site-policy/privacy-policies/github-general-privacy-statement).

## Une question

[Ouvre une discussion publique](https://github.com/MaxCtn/maille/issues), sans y mettre de relevé, d'IBAN ni de clé. Pour un
problème de sécurité, suis [SECURITY.md](SECURITY.md).
