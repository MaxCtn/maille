//! Connexion aux banques par Enable Banking (open banking DSP2), en lecture seule : soldes et opérations.
//!
//! La personne crée une application Enable Banking, en donne le fichier .pem, puis valide l'accès à chaque banque sur le
//! site de celle-ci. Ensuite les mises à jour passent sans identifiant ni mot de passe, jusqu'à la fin de l'accord
//! (180 jours au plus dans la plupart des banques). Elles écrivent les mêmes CSV que les autres exports, dans
//! `racine/exports`. Tout reste sur l'ordinateur ; le diagnostic et les bilans ne portent que des compteurs.

mod client;
pub(crate) mod exports;
mod releve;
mod session;

use std::collections::BTreeMap;
use std::fs;
use std::mem;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, NaiveDate, SecondsFormat, TimeDelta, Utc};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::libelle::norm;
use crate::reseau::Http;
use client::{Client, en_texte, encoder};
use exports::Exports;
use releve::Releve;
use session::{CompteBanque, Reglages, Session};

pub(crate) use releve::debit_carte;
pub(crate) use session::{ARRETE_CARTE, empreinte};

/// Adresse de retour utilisée tant que l'application n'en a pas donné d'autre. La page ne charge pas : seule son adresse
/// compte.
pub const REDIRECTION: &str = "https://localhost/maille";

/// Adresses de retour que Maille sait suivre, de la plus simple à la moins simple pour la personne : la première est une
/// page qui renvoie vers l'app par un lien, l'autre ne charge pas et son adresse est à recopier.
const RETOURS: [&str; 2] = ["https://maxctn.github.io/maille/retour/", REDIRECTION];

/// Durée d'un accord quand la banque n'en donne pas : 90 jours.
const ACCORD_S: i64 = 90 * 86400;

/// Une banque qu'Enable Banking sait joindre.
#[derive(Debug, Clone, Serialize)]
pub struct Banque {
    pub nom: String,
    pub pays: String,
    /// Adresse https de son logo.
    pub logo: Option<String>,
    /// Durée d'accord la plus longue qu'elle accepte, en secondes.
    pub duree_max_s: i64,
    pub beta: bool,
}

/// Accord demandé, à garder en mémoire jusqu'au retour de la banque.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Demande {
    /// Page de la banque, à ouvrir dans le navigateur du système.
    pub url: String,
    /// Valeur tirée au sort que l'adresse de retour doit reprendre.
    pub etat: String,
    pub banque: String,
    pub pays: String,
    pub fin: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct EtatConnexion {
    /// À passer à `retirer_banque`.
    pub id: String,
    pub banque: String,
    pub pays: String,
    /// AAAA-MM-JJ ; vide si l'accord enregistré est illisible.
    pub valide_jusqu_au: String,
    /// 0 : accord terminé.
    pub jours: i64,
    pub comptes: usize,
}

/// L'application Enable Banking de la personne, telle qu'elle est chez Enable Banking.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Application {
    pub id: String,
    /// Faux tant que la personne n'y a pas lié ses comptes (« Activate by linking accounts »).
    pub active: bool,
    /// Adresse de retour retenue parmi celles qu'elle accepte.
    pub redirection: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct EtatBanques {
    /// ID de l'application Enable Banking enregistrée.
    pub application: Option<String>,
    pub connexions: Vec<EtatConnexion>,
}

/// Résultat d'une mise à jour. Si aucune banque n'a répondu, rien n'est écrit et les compteurs sont à zéro.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Bilan {
    /// Comptes de l'export, gardés compris.
    pub comptes: usize,
    /// Comptes que Maille connaissait déjà.
    pub rattaches: usize,
    pub nouveaux: usize,
    /// Repris du dernier export : absents de l'open banking, ou d'une banque qui n'a pas répondu.
    pub comptes_gardes: usize,
    /// Tenus dans une autre devise que l'euro, laissés de côté.
    pub comptes_ignores: usize,
    pub types: BTreeMap<String, usize>,
    pub ajoutees: usize,
    pub a_venir: usize,
    pub achats_carte: usize,
    pub deja_exportees: usize,
    pub soldes_illisibles: usize,
    pub historiques_illisibles: usize,
    pub operations_illisibles: usize,
    /// Première et dernière date des opérations ajoutées.
    pub periode: Option<(String, String)>,
    pub banques: Vec<BilanBanque>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BilanBanque {
    pub banque: String,
    pub jours: i64,
    pub probleme: Option<Probleme>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Probleme {
    /// À renouveler auprès de la banque.
    AccordExpire,
    /// Une période manque : la banque ne la redonne qu'après un nouvel accord.
    Incomplet { message: String },
    Erreur { message: String },
}

impl Probleme {
    fn erreur(message: impl Into<String>) -> Self {
        Probleme::Erreur { message: message.into() }
    }
}

/// Application et banques enregistrées, sans rien demander au réseau.
pub fn etat(racine: &Path, maintenant: DateTime<Utc>) -> Result<EtatBanques> {
    Ok(EtatBanques {
        application: Reglages::lire(racine).application(racine).map(String::from),
        connexions: session::connexions(racine)?.iter().map(|c| c.etat(maintenant)).collect(),
    })
}

/// Vérifie l'application auprès d'Enable Banking, puis l'enregistre avec sa clé. `nom_fichier` et `pem` : nom et contenu
/// du fichier .pem téléchargé, qu'Enable Banking nomme d'après l'ID de l'application.
pub fn enregistrer_application(racine: &Path, http: &dyn Http, nom_fichier: &str, pem: &str) -> Result<Application> {
    let Some(id) = client::lire_id(nom_fichier) else {
        bail!("Ce fichier a été renommé. Télécharge-le à nouveau, ou remets son nom d'origine.");
    };
    let (cle, pem) = client::lire_cle(pem)?;
    let reglages = Reglages::lire(racine);
    let application = lire_application(&Client::new(http, id, cle), id, &reglages)?;
    reglages.enregistrer(racine, &application, &pem)?;
    Ok(application)
}

/// Où en est l'application enregistrée. Ne change rien, sauf l'adresse de retour si l'application en accepte une autre.
pub fn verifier_application(racine: &Path, http: &dyn Http) -> Result<Application> {
    let reglages = Reglages::lire(racine);
    let client = reglages.client(racine, http)?;
    let application = lire_application(&client, reglages.application(racine).unwrap_or_default(), &reglages)?;
    reglages.changer_redirection(racine, &application.redirection)?;
    Ok(application)
}

fn lire_application(client: &Client, id: &str, reglages: &Reglages) -> Result<Application> {
    let r = match client.appel("GET", "/application", &[], None) {
        Ok(r) => r,
        Err(e) if (400..500).contains(&e.statut) => bail!(
            "Enable Banking refuse l'application ({} {}). Vérifie que ce fichier .pem est bien le sien, et l'heure de ton ordinateur.",
            e.statut,
            e.code
        ),
        Err(e) => return Err(e.into()),
    };
    if r["environment"].as_str().is_some_and(|e| !e.eq_ignore_ascii_case("PRODUCTION")) {
        bail!("Cette application est une application d'essai, sans accès aux vraies banques. Crées-en une autre sur Enable Banking en choisissant « Production ».");
    }
    let acceptees: Vec<&str> = r["redirect_urls"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let connue = RETOURS.into_iter().find(|u| acceptees.contains(u));
    let redirection = connue.or_else(|| acceptees.iter().copied().find(|u| u.starts_with("https://")));
    Ok(Application {
        id: id.to_string(),
        active: r["active"].as_bool().unwrap_or_default(),
        redirection: redirection.unwrap_or(reglages.redirection()).to_string(),
    })
}

/// Banques d'un pays (code à deux lettres), par ordre alphabétique.
pub fn banques(racine: &Path, http: &dyn Http, pays: &str) -> Result<Vec<Banque>> {
    let client = Reglages::lire(racine).client(racine, http)?;
    lister_banques(&client, pays)
}

fn lister_banques(client: &Client, pays: &str) -> Result<Vec<Banque>> {
    let pays = pays.trim().to_uppercase();
    let r = client.appel("GET", "/aspsps", &[("country", &pays), ("psu_type", "personal")], None)?;
    let lire = |b: &Value| {
        Some(Banque {
            nom: en_texte(&b["name"])?,
            pays: en_texte(&b["country"])?,
            logo: en_texte(&b["logo"]).filter(|l| l.starts_with("https://")),
            duree_max_s: b["maximum_consent_validity"].as_i64().filter(|d| *d > 0).unwrap_or(ACCORD_S),
            beta: b["beta"].as_bool().unwrap_or_default(),
        })
    };
    let mut banques: Vec<Banque> = r["aspsps"].as_array().into_iter().flatten().filter_map(lire).collect();
    banques.sort_by_key(|b| norm(&b.nom));
    Ok(banques)
}

/// Demande à lire les comptes d'une banque : la personne le valide ensuite sur la page `url`. À refaire à la fin de
/// l'accord ; les comptes gardent leur historique.
pub fn demander_accord(racine: &Path, http: &dyn Http, banque: &str, pays: &str, maintenant: DateTime<Utc>) -> Result<Demande> {
    let reglages = Reglages::lire(racine);
    let client = reglages.client(racine, http)?;
    let Some(b) = lister_banques(&client, pays)?.into_iter().find(|b| norm(&b.nom) == norm(banque)) else {
        bail!("Enable Banking ne connaît pas « {banque} » dans ce pays. Choisis-la dans la liste.");
    };
    // une heure de moins que le maximum : l'horloge de l'ordinateur peut avancer
    let duree = TimeDelta::try_seconds(b.duree_max_s).unwrap_or_default() - TimeDelta::hours(1);
    let fin = maintenant.checked_add_signed(duree).ok_or_else(|| anyhow!("Durée d'accord illisible pour « {banque} »."))?;
    let fin = fin.to_rfc3339_opts(SecondsFormat::Secs, false);
    let mut hasard = [0; 16];
    SystemRandom::new().fill(&mut hasard).map_err(|_| anyhow!("Le générateur aléatoire du système ne répond pas."))?;
    let etat = URL_SAFE_NO_PAD.encode(hasard);
    let demande = json!({
        "access": { "valid_until": fin, "balances": true, "transactions": true },
        "aspsp": { "name": b.nom, "country": b.pays },
        "state": etat,
        "redirect_url": reglages.redirection(),
        "psu_type": "personal",
        "language": "fr",
    });
    let r = client.appel("POST", "/auth", &[], Some(&demande))?;
    let url = en_texte(&r["url"]).filter(|u| u.starts_with("https://"));
    let url = url.ok_or_else(|| anyhow!("Enable Banking n'a pas donné la page de la banque. Réessaie plus tard."))?;
    Ok(Demande { url, etat, banque: b.nom, pays: b.pays, fin })
}

/// Code d'autorisation lu dans l'adresse de retour de la banque (page web, ou lien qui ouvre l'app).
pub fn lire_retour(adresse: &str, etat_attendu: &str) -> Result<String> {
    let requete = adresse.trim().split('#').next().and_then(|a| a.split_once('?')).map_or("", |(_, r)| r);
    let parametre = |nom: &str| {
        let paires = requete.split('&').filter_map(|p| p.split_once('='));
        paires.map(|(n, v)| (decoder(n), decoder(v))).find(|(n, v)| n == nom && !v.is_empty()).map(|(_, v)| v)
    };
    let attendue = parametre("state").as_deref() == Some(etat_attendu);
    if let Some(erreur) = parametre("error") {
        if erreur == "access_denied" {
            bail!("Tu as refusé l'accès, ou la banque l'a refusé.");
        }
        // un site peut ouvrir ce lien à la place de la banque : ce qu'il raconte n'est répété que s'il répond à la demande
        match parametre("error_description").filter(|_| attendue) {
            Some(raison) => bail!("La banque a refusé ou annulé : {raison}"),
            None => bail!("La banque a refusé ou annulé. Réessaie plus tard."),
        }
    }
    if !attendue {
        bail!("Cette adresse ne correspond pas à la demande en cours. Relance la connexion à la banque.");
    }
    parametre("code")
        .ok_or_else(|| anyhow!("Pas de code dans cette adresse. Copie bien toute l'adresse de la page, après la banque."))
}

/// Valeur d'un paramètre d'adresse : « + » pour l'espace, « %C3%A9 » pour « é ».
fn decoder(texte: &str) -> String {
    let octets = texte.as_bytes();
    let mut lus = Vec::with_capacity(octets.len());
    let mut i = 0;
    while i < octets.len() {
        let hexa = octets.get(i + 1..i + 3).filter(|_| octets[i] == b'%');
        let code = hexa.and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        lus.push(code.unwrap_or(if octets[i] == b'+' { b' ' } else { octets[i] }));
        i += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&lus).into_owned()
}

/// Échange le code de l'adresse de retour contre l'accord, et l'enregistre à la place du précédent de cette banque. La
/// première mise à jour est à lancer aussitôt : passé une heure, beaucoup de banques s'en tiennent aux 90 derniers jours.
pub fn terminer_accord(racine: &Path, http: &dyn Http, demande: &Demande, adresse: &str) -> Result<EtatConnexion> {
    let code = lire_retour(adresse, &demande.etat)?;
    let r = Reglages::lire(racine).client(racine, http)?.appel("POST", "/sessions", &[], Some(&json!({ "code": code })))?;
    let session = Session {
        session_id: en_texte(&r["session_id"]).ok_or_else(|| anyhow!("Enable Banking n'a pas enregistré l'accord. Recommence."))?,
        valid_until: en_texte(&r["access"]["valid_until"]).unwrap_or_else(|| demande.fin.clone()),
        banque: demande.banque.clone(),
        pays: Some(demande.pays.clone()),
        comptes: r["accounts"].as_array().into_iter().flatten().filter_map(CompteBanque::lire).collect(),
    };
    Ok(session::enregistrer(racine, session)?.etat(Utc::now()))
}

/// Oublie une banque et met fin à son accord. Ses comptes et ses opérations restent dans Maille.
pub fn retirer_banque(racine: &Path, http: &dyn Http, id: &str) -> Result<()> {
    let fichier = session::fichier(racine, id)?;
    let Some(connexion) = session::connexions(racine)?.into_iter().find(|c| c.id == id) else {
        bail!("Cette banque n'est plus connectée.");
    };
    if let Some(s) = connexion.session
        && let Ok(client) = Reglages::lire(racine).client(racine, http)
    {
        // au mieux : sans réponse, l'accord s'éteint de lui-même à sa date de fin
        let _ = client.appel("DELETE", &format!("/sessions/{}", encoder(&s.session_id)), &[], None);
    }
    fs::remove_file(&fichier).with_context(|| format!("suppression de {}", fichier.display()))
}

/// Lit les soldes et les opérations nouvelles de toutes les banques, et complète l'export du jour. Une banque en échec
/// n'arrête pas les autres : elle garde ses comptes et ressort dans `Bilan::banques`. `presente` : la personne vient de
/// lancer la mise à jour elle-même (les banques limitent celles qui se font sans elle).
pub fn mettre_a_jour(
    racine: &Path,
    http: &dyn Http,
    aujourd_hui: NaiveDate,
    maintenant: DateTime<Utc>,
    presente: bool,
) -> Result<Bilan> {
    let reglages = Reglages::lire(racine);
    let client = reglages.client(racine, http)?.en_presence(presente);
    let arrete = reglages.arrete_carte()?;
    let mut connexions = session::connexions(racine)?;
    if connexions.is_empty() {
        bail!("Aucune banque connectée. Connecte la tienne, puis réessaie.");
    }

    let exports = Exports::lire(racine, aujourd_hui)?;
    let mut releve = Releve::default();
    let mut bilan = Bilan::default();
    let mut diagnostic = vec![String::new()];
    let (mut repondu, mut changes) = (false, Vec::new());
    for (i, c) in connexions.iter_mut().enumerate() {
        let (banque, jours) = (c.banque().to_string(), c.etat(maintenant).jours);
        diagnostic.push(format!("Banque : {banque}"));
        if let Some(s) = &c.session {
            diagnostic.push(format!("Accord de la banque valable jusqu'au {} ({jours} jours)", s.dernier_jour_fr()));
        }
        let probleme = match &mut c.session {
            None => Some(Probleme::erreur("L'accord enregistré est illisible. Retire cette banque, puis reconnecte-la.")),
            Some(_) if jours == 0 => Some(Probleme::AccordExpire),
            Some(s) => {
                let avant = s.clone();
                match releve::lire(&client, s, &exports, &releve, aujourd_hui, arrete) {
                    Ok(mut lu) => {
                        repondu = true;
                        if *s != avant {
                            changes.push(i);
                        }
                        let probleme = lu.probleme.take();
                        releve.ajouter(lu);
                        probleme
                    }
                    Err(e) if e.accord_fini() => Some(Probleme::AccordExpire),
                    Err(e) => Some(Probleme::erreur(e.en_clair())),
                }
            }
        };
        if probleme.is_some() {
            let accord = probleme == Some(Probleme::AccordExpire);
            diagnostic.push(format!("Pas à jour : {}", if accord { "accord terminé" } else { "erreur signalée dans l'app" }));
        }
        bilan.banques.push(BilanBanque { banque, jours, probleme });
    }
    if !repondu {
        return Ok(bilan);
    }

    for c in &releve.comptes {
        *bilan.types.entry(c.type_compte.clone()).or_default() += 1;
    }
    // l'open banking ne donne que les comptes de paiement, et une banque en échec ne donne rien : les autres comptes du
    // dernier export sont gardés tels quels, sinon ils disparaîtraient de Maille
    let gardes: Vec<_> = exports.comptes.iter().filter(|c| !releve.contient(&c.compte_id)).cloned().collect();
    let mut comptes = mem::take(&mut releve.comptes);
    bilan.comptes_gardes = gardes.len();
    comptes.extend(gardes);
    let dates = || releve.operations.iter().filter(|l| !l.a_venir).map(|l| l.date.clone());
    bilan.comptes = comptes.len();
    bilan.rattaches = releve.rattaches;
    bilan.nouveaux = releve.nouveaux;
    bilan.comptes_ignores = releve.ignores;
    bilan.ajoutees = dates().count();
    bilan.a_venir = releve.operations.len() - bilan.ajoutees;
    bilan.achats_carte = releve.operations.iter().filter(|l| l.nature == "DEFERRED_CARD").count();
    bilan.deja_exportees = releve.deja_exportees;
    bilan.soldes_illisibles = releve.soldes_illisibles;
    bilan.historiques_illisibles = releve.historiques_illisibles;
    bilan.operations_illisibles = releve.operations_illisibles;
    bilan.periode = dates().min().zip(dates().max());

    diagnostic.extend(compteurs(&bilan, exports.garde.len()));
    exports.ecrire(&comptes, &releve.operations, &releve.relus, &diagnostic)?;
    for i in changes {
        connexions[i].ecrire(racine)?;
    }
    Ok(bilan)
}

/// Compteurs du diagnostic.
fn compteurs(b: &Bilan, gardees: usize) -> Vec<String> {
    let types: Vec<String> = b.types.iter().map(|(t, n)| format!("{t} {n}")).collect();
    let periode = b.periode.as_ref().map_or("aucune nouvelle opération".into(), |(du, au)| format!("du {du} au {au}"));
    let sans_carte = if b.types.contains_key("CARD") { "" } else { " (la banque ne donne pas de compte carte)" };
    let mut lignes = vec![
        format!(
            "Comptes : {} (rattachés à l'historique : {}, nouveaux : {}, gardés du dernier export car absents de l'open banking : {})",
            b.comptes, b.rattaches, b.nouveaux, b.comptes_gardes
        ),
        format!("Types : {}", types.join(", ")),
        format!("Nouvelles opérations : {} ({periode}), à venir : {}", b.ajoutees, b.a_venir),
        format!("Achats carte à débit différé : {}{sans_carte}", b.achats_carte),
        format!("Déjà exportées, non reprises : {}", b.deja_exportees),
        format!("Opérations gardées d'un export du même jour : {gardees}"),
        format!(
            "Soldes illisibles : {}, historiques illisibles : {}, opérations illisibles : {}",
            b.soldes_illisibles, b.historiques_illisibles, b.operations_illisibles
        ),
    ];
    if b.comptes_ignores > 0 {
        lignes.push(format!("Comptes en devise, ignorés : {}", b.comptes_ignores));
    }
    lignes
}

/// Jour d'arrêté de la carte à débit différé.
pub(crate) fn arrete_carte(racine: &Path) -> Result<u32> {
    Reglages::lire(racine).arrete_carte()
}
