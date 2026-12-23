//! Lecture d'une banque : ses comptes rattachés à ceux déjà exportés, leurs soldes et leurs opérations nouvelles, au
//! format des exports CSV.

use std::collections::HashSet;

use chrono::{Datelike, Days, Months, NaiveDate};
use serde_json::Value;

use super::client::{Client, ErreurApi, en_texte, encoder};
use super::exports::{Exports, LigneCompte, LigneOp, REDATEE, espaces_reduits, montant_fr};
use super::session::{CompteBanque, Session};
use super::Probleme;
use crate::libelle::{cents, date_iso, iso, norm};

/// DSP2 : sans nouvelle validation, la banque ne doit que les opérations des 90 derniers jours et peut refuser plus.
const HISTORIQUE: Days = Days::new(89);
/// Une opération peut n'apparaître qu'après une plus récente, déjà exportée : un compte est relu deux semaines avant sa
/// dernière opération.
const RELECTURE: Days = Days::new(15);
/// Demandé en plus : ce qui a pu être redaté, et la banque qui filtre sur une autre date que celle de l'écriture.
const MARGE: Days = Days::new(10);
/// Un achat à débit différé est prélevé jusqu'à six semaines plus tard, et la banque filtre sur la date d'achat.
const MARGE_CARTE: Days = Days::new(55);
/// Soldes de l'API, du plus fidèle au moins fidèle (CLBD : solde comptable de clôture).
const SOLDES: [&str; 12] =
    ["CLBD", "ITAV", "XPCD", "ITBD", "CLAV", "OPBD", "OPAV", "VALU", "PRCD", "FWAV", "INFO", "OTHR"];

/// Ce qu'une ou plusieurs banques viennent de donner.
#[derive(Default)]
pub(super) struct Releve {
    pub comptes: Vec<LigneCompte>,
    pub operations: Vec<LigneOp>,
    /// Comptes dont les opérations ont bien été relues.
    pub relus: HashSet<String>,
    /// Comptes de la banque déjà lus (`identite`).
    vus: HashSet<String>,
    pub rattaches: usize,
    pub nouveaux: usize,
    pub ignores: usize,
    pub deja_exportees: usize,
    pub soldes_illisibles: usize,
    pub historiques_illisibles: usize,
    pub operations_illisibles: usize,
    /// Ce qui manque alors que la banque a répondu.
    pub probleme: Option<Probleme>,
}

impl Releve {
    pub fn ajouter(&mut self, autre: Releve) {
        self.comptes.extend(autre.comptes);
        self.operations.extend(autre.operations);
        self.relus.extend(autre.relus);
        self.vus.extend(autre.vus);
        self.rattaches += autre.rattaches;
        self.nouveaux += autre.nouveaux;
        self.ignores += autre.ignores;
        self.deja_exportees += autre.deja_exportees;
        self.soldes_illisibles += autre.soldes_illisibles;
        self.historiques_illisibles += autre.historiques_illisibles;
        self.operations_illisibles += autre.operations_illisibles;
    }

    pub fn contient(&self, compte_id: &str) -> bool {
        self.comptes.iter().any(|c| c.compte_id == compte_id)
    }
}

/// Lit une banque et note dans `session` le compte de Maille que chaque compte alimente. `deja` : ce que les banques
/// précédentes ont donné. Un compte qui ne répond pas n'arrête pas les autres ; si aucun ne répond, ou si l'accord est
/// fini, la banque entière est en échec.
pub(super) fn lire(
    client: &Client,
    session: &mut Session,
    exports: &Exports,
    deja: &Releve,
    jour: NaiveDate,
    arrete: u32,
) -> Result<Releve, ErreurApi> {
    if session.comptes.is_empty() {
        return Err(ErreurApi::muette(
            "La banque n'a donné aucun compte. Sur Enable Banking, lie tes comptes à ton application, puis reconnecte la banque.",
        ));
    }
    let natures: Vec<&str> = session.comptes.iter().map(|c| type_compte(&c.nature)).collect();
    let limite = jour - HISTORIQUE;
    let mut r = Releve::default();
    let (mut repondu, mut echec) = (false, None);
    for c in &mut session.comptes {
        // compte en devise, ou déjà donné par un autre accord
        let etranger = !en_euros(&c.devise);
        if etranger || deja.vus.contains(&identite(c)) {
            r.ignores += usize::from(etranger);
            repondu = true;
            continue;
        }
        r.vus.insert(identite(c));
        let seul = natures.iter().filter(|n| **n == type_compte(&c.nature)).count() == 1;
        let (ancien, connu) = rattacher(c, &session.banque, seul, exports, |id| deja.contient(id) || r.contient(id));
        if connu {
            r.rattaches += 1;
        } else {
            r.nouveaux += 1;
        }
        c.compte_id = Some(ancien.compte_id.clone());

        let mut compte = ancien.clone();
        match solde(client, &c.uid) {
            Ok(Some(cts)) => {
                repondu = true;
                compte.solde = montant_fr(cts);
                compte.solde_au = iso(jour);
            }
            Ok(None) => {}
            Err(e) if e.generale() => return Err(e),
            Err(e) => {
                r.soldes_illisibles += 1;
                echec = Some(e);
            }
        }

        let carte = compte.type_compte == "CARD";
        let derniere = exports.derniere(&compte.compte_id);
        // des opérations sont arrivées autrement depuis la dernière lecture (relevés importés) : la banque donne aussi ce
        // qui les précède, à partir de cette lecture. Le reste de leur période vient du relevé seul
        let manque = c.lu.as_deref().and_then(|lu| {
            let lu = date_iso(lu);
            Some((lu, exports.premiere_apres(&compte.compte_id, lu)?))
        });
        let repere = manque.map_or(derniere, |(lu, _)| lu);
        // un compte sans mouvement depuis trois mois, mais relu entre-temps, n'a pas de trou à combler
        let lu_le = c.lu_le.as_deref().and_then(date_iso).or_else(|| date_iso(&ancien.solde_au));
        let suivi = lu_le.map_or(carte, |d| d >= limite);
        let demande = repere.map(|d| depuis_banque(d, carte, suivi, jour));
        let mut trou = None;
        let lues = match operations(client, &c.uid, demande) {
            // elle ne remonte pas si loin : ce qu'elle donne est pris, et ce qui manque se dit
            Err(e) if !e.generale() && demande.is_some_and(|d| d < limite) => {
                trou = lu_le.or(repere).and_then(|du| exports.trou(&compte, du, limite));
                operations(client, &c.uid, Some(limite))
            }
            lues => lues,
        };
        let brutes = match lues {
            Ok(brutes) => brutes,
            Err(e) if e.generale() => return Err(e),
            Err(e) => {
                r.historiques_illisibles += 1;
                echec = Some(e);
                r.comptes.push(compte);
                continue;
            }
        };
        repondu = true;
        let depuis = |d: Option<NaiveDate>| d.map(|d| reprise(d, carte));
        let nouvelle = |l: &LigneOp| {
            let date = date_iso(&l.date);
            date >= depuis(derniere) || manque.is_some_and(|(lu, au)| date >= depuis(lu) && date < Some(au))
        };
        let mut lignes = Vec::new();
        for t in &brutes {
            match ligne_operation(t, &compte, jour, arrete) {
                None => r.operations_illisibles += 1,
                Some(_) if matches!(t["status"].as_str(), Some("CNCL" | "RJCT")) => {}
                Some(l) => lignes.push(l),
            }
        }
        // comparées toutes, même celles d'avant la reprise : chacune retrouve d'abord la sienne dans l'historique
        let couverture = demande.map_or(NaiveDate::MIN, |d| d + Days::new(REDATEE))..=NaiveDate::MAX;
        let (mut nouvelles, ecartees) = exports.retirer_deja_exportees(&compte.compte_id, couverture, lignes);
        nouvelles.retain(|l| l.a_venir || nouvelle(l));
        r.deja_exportees += ecartees;
        let dates = nouvelles.iter().filter(|l| !l.a_venir).filter_map(|l| date_iso(&l.date));
        let derniere = dates.map(|d| if carte { d } else { d.min(jour) }).max().max(derniere);
        match trou {
            // `lu` reste au bord du trou, pour qu'il soit redemandé la prochaine fois
            Some((du, au)) => r.probleme = Some(incomplet(du, au)),
            None => (c.lu, c.lu_le) = (Some(derniere.map(iso).unwrap_or_default()), Some(iso(jour))),
        }
        r.operations.extend(nouvelles);
        r.relus.insert(compte.compte_id.clone());
        r.comptes.push(compte);
    }
    match echec {
        Some(e) if !repondu => Err(e),
        Some(e) => {
            r.probleme.get_or_insert_with(|| Probleme::erreur(format!("Tout n'a pas pu être relu. {}", e.en_clair())));
            Ok(r)
        }
        None => Ok(r),
    }
}

fn incomplet(du: NaiveDate, au: NaiveDate) -> Probleme {
    let (du, au) = (du.format("%d/%m/%Y"), au.format("%d/%m/%Y"));
    let message = format!(
        "Il manque sans doute des opérations entre le {du} et le {au} : la banque ne redonne que trois mois. Refais l'accord pour les récupérer, ou importe un relevé de cette période."
    );
    Probleme::Incomplet { message }
}

// ---------- comptes ----------

/// Ligne du compte à exporter, et si Maille le connaissait déjà : le compte garde alors son identifiant, son nom, son type,
/// et son dernier solde tant que la banque n'en donne pas d'autre. `seul` : l'accord n'a pas d'autre compte de ce type.
/// `pris` : identifiants déjà donnés à cette mise à jour.
fn rattacher(
    c: &CompteBanque,
    banque: &str,
    seul: bool,
    exports: &Exports,
    pris: impl Fn(&str) -> bool,
) -> (LigneCompte, bool) {
    let nature = type_compte(&c.nature);
    let carte = nature == "CARD";
    let ids = identifiants(c, carte);
    // une carte porte l'IBAN de son compte courant : elle ne se rattache qu'à une carte, et jamais par ce numéro
    let connus = || exports.connus().filter(|a| (a.type_compte == "CARD") == carte && !pris(&a.compte_id));
    let retenu = || connus().find(|a| c.compte_id.as_ref() == Some(&a.compte_id));
    let par_numero = || connus().find(|a| !carte && meme_numero(c, &a.compte_id));
    let par_id = || connus().find(|a| ids.contains(&a.compte_id));
    // rien en commun : la seule carte connue de la banque, ou son seul compte courant s'il vient d'un fichier
    let par_defaut = || {
        let mut candidats = connus().filter(|a| {
            let fichier = a.compte_id.starts_with("F-");
            a.type_compte == nature
                && (carte || (fichier && nature == "CHECKING"))
                && (meme_banque(&a.banque, banque) || (a.banque.is_empty() && !fichier)) // un vieil export ne la nomme pas
        });
        candidats.next().filter(|_| seul && candidats.next().is_none())
    };
    let ancien = retenu().or_else(par_numero).or_else(par_id).or_else(par_defaut);
    let connu = ancien.is_some();
    let ancien = ancien.cloned().unwrap_or_else(|| LigneCompte {
        compte_id: nouvel_id(ids, |id| pris(id) || exports.connus().any(|a| a.compte_id == id)),
        ..Default::default()
    });
    let ou = |a: String, b: &str| if a.is_empty() { b.to_string() } else { a };
    let compte = LigneCompte {
        compte: ou(ancien.compte, &c.nom),
        type_compte: ou(ancien.type_compte, nature),
        devise: c.devise.clone(),
        banque: banque.to_string(),
        ..ancien
    };
    (compte, connu)
}

fn type_compte(nature: &str) -> &'static str {
    match nature {
        "CACC" | "CASH" => "CHECKING",
        "SVGS" => "SAVINGS",
        "CARD" => "CARD",
        "LOAN" => "LOAN",
        _ => "OTHER",
    }
}

/// Ce qui reconnaît un compte d'un accord à l'autre : son numéro, sauf pour une carte, qui porte celui de son compte.
fn identite(c: &CompteBanque) -> String {
    let iban = alnum(&c.iban);
    let numero = if iban.is_empty() || type_compte(&c.nature) == "CARD" { c.empreinte() } else { &iban };
    format!("{numero} {} {}", c.nature, c.devise)
}

/// Un ancien export garde le numéro affiché par la banque ; l'IBAN français le contient (RIB).
fn meme_numero(c: &CompteBanque, compte_id: &str) -> bool {
    let (iban, autre, connu) = (alnum(&c.iban), alnum(&c.autre), alnum(compte_id));
    let bban = iban.get(4..).unwrap_or_default();
    // RIB : banque (5 caractères), guichet (5), numéro de compte (11), clé (2)
    let rib = bban.len() == 23 && (iban.starts_with("FR") || iban.starts_with("MC"));
    let numero = if rib { &bban[10..21] } else { "" };
    let contient = |long: &str, court: &str| court.len() >= 6 && long.contains(court);
    contient(bban, &connu)
        || contient(&connu, bban)
        || contient(&connu, numero)
        || contient(&autre, &connu)
        || contient(&connu, &autre)
}

/// Identifiants possibles d'un compte, du plus parlant au dernier recours. Le dernier de la liste est celui d'une version
/// antérieure : il ne sert qu'à retrouver un compte déjà exporté.
fn identifiants(c: &CompteBanque, carte: bool) -> Vec<String> {
    let eb = |t: &str| format!("EB-{}", t.chars().take(12).collect::<String>());
    let iban = alnum(&c.iban);
    let bban = if carte { "" } else { iban.get(4..).unwrap_or_default() };
    // l'empreinte commence par la liste des champs utilisés, la même pour tous : ce qui distingue suit le point
    let empreinte = c.empreinte();
    let propre = empreinte.rsplit('.').next().unwrap_or(empreinte);
    let ids = [bban.to_string(), alnum(&c.autre), eb(propre), eb(empreinte)];
    ids.into_iter().filter(|id| !id.is_empty()).collect()
}

/// Premier identifiant encore libre ; deux comptes que rien ne distingue sont numérotés.
fn nouvel_id(mut ids: Vec<String>, pris: impl Fn(&str) -> bool) -> String {
    ids.pop();
    let dernier = ids.last().cloned().unwrap_or_default();
    ids.into_iter().chain((2..).map(|n| format!("{dernier}-{n}"))).find(|id| !pris(id)).unwrap_or_default()
}

/// Une banque régionale peut s'appeler « Banque X » ou « Banque X Nord ».
fn meme_banque(a: &str, b: &str) -> bool {
    let (a, b) = (norm(a), norm(b));
    !a.is_empty() && !b.is_empty() && (a.starts_with(&b) || b.starts_with(&a))
}

fn alnum(texte: &str) -> String {
    texte.to_uppercase().chars().filter(char::is_ascii_alphanumeric).collect()
}

/// Devise vide ou XXX : la banque ne la précise pas.
fn en_euros(devise: &str) -> bool {
    matches!(devise.to_uppercase().as_str(), "" | "EUR" | "XXX")
}

/// Solde en centimes ; `None` si la banque n'en donne aucun de lisible en euros.
fn solde(client: &Client, uid: &str) -> Result<Option<i64>, ErreurApi> {
    let r = client.appel("GET", &format!("/accounts/{}/balances", encoder(uid)), &[], None)?;
    let mut soldes: Vec<&Value> = r["balances"].as_array().into_iter().flatten().collect();
    soldes.sort_by_key(|s| SOLDES.iter().position(|t| s["balance_type"] == *t).unwrap_or(SOLDES.len()));
    Ok(soldes.iter().find_map(|s| montant(&s["balance_amount"])))
}

/// `{ "amount": "12.50", "currency": "EUR" }` en centimes.
fn montant(m: &Value) -> Option<i64> {
    if !en_euros(m["currency"].as_str().unwrap_or_default()) {
        return None;
    }
    cents(&en_texte(&m["amount"])?)
}

// ---------- opérations ----------

/// Première date à relire, avant la dernière opération exportée : ce qui arrive en retard y est ajouté, le reste est
/// reconnu et écarté. Un achat carte peut arriver après un achat plus récent, prélevé un mois plus tard : la carte
/// reprend au relevé précédent.
fn reprise(derniere: NaiveDate, carte: bool) -> NaiveDate {
    if carte { premier_du_mois(derniere) - Days::new(1) } else { derniere - RELECTURE }
}

/// Date à demander à la banque, qui refuse une date future. Large, mais jamais plus loin que ce que la banque doit sans
/// nouvelle validation : elle peut le refuser. Seul un vrai trou de plus de trois mois (compte pas `suivi`) est redemandé
/// en entier.
fn depuis_banque(derniere: NaiveDate, carte: bool, suivi: bool, jour: NaiveDate) -> NaiveDate {
    let limite = jour - HISTORIQUE;
    let large = reprise(derniere, carte) - if carte { MARGE_CARTE } else { MARGE };
    // la date d'une carte, celle du prélèvement, ne dit pas jusqu'où ses achats sont connus
    let proche = suivi || (!carte && derniere >= limite);
    let du = if proche { large.max(limite) } else { large };
    du.min(jour)
}

/// Toutes les opérations d'un compte, page après page. Sans date : tout l'historique que la banque donne.
fn operations(client: &Client, uid: &str, depuis: Option<NaiveDate>) -> Result<Vec<Value>, ErreurApi> {
    let chemin = format!("/accounts/{}/transactions", encoder(uid));
    let depuis = depuis.map(iso);
    let debut = depuis.as_deref().map_or(("strategy", "longest"), |d| ("date_from", d));
    let (mut toutes, mut suite) = (Vec::new(), None);
    for _ in 0..500 {
        let mut params = vec![debut];
        params.extend(suite.as_deref().map(|s| ("continuation_key", s)));
        let mut page = client.appel("GET", &chemin, &params, None)?;
        if let Value::Array(lues) = page["transactions"].take() {
            toutes.extend(lues);
        }
        suite = en_texte(&page["continuation_key"]);
        if suite.is_none() {
            return Ok(toutes);
        }
    }
    Err(ErreurApi::illisible("La banque renvoie trop de pages d'opérations. Réessaie plus tard."))
}

/// Opération de la banque au format des exports ; `None` si son montant ou sa date est illisible, ou si elle n'est pas
/// en euros.
fn ligne_operation(t: &Value, compte: &LigneCompte, jour: NaiveDate, arrete: u32) -> Option<LigneOp> {
    let cts = montant(&t["transaction_amount"])?.checked_abs()?;
    let sortie = t["credit_debit_indicator"] == "DBIT";
    let carte = compte.type_compte == "CARD";
    let date = |cle: &str| date_iso(t[cle].as_str()?.get(..10)?);
    let achat = date("transaction_date");
    let debit = date("booking_date")
        .or_else(|| date("value_date"))
        .or_else(|| achat.map(|a| if carte { debit_carte(a, arrete) } else { a }));
    let statut = t["status"].as_str().unwrap_or_default();
    if debit.is_none() && statut == "BOOK" {
        return None;
    }
    // sans date et pas encore comptabilisée : en attente, datée du jour
    let a_venir = debit.is_none() || matches!(statut, "PDNG" | "HOLD" | "SCHD");
    let debit = debit.unwrap_or(jour);
    let libelle = libelle(t, sortie);
    Some(LigneOp {
        compte_id: compte.compte_id.clone(),
        compte: compte.compte.clone(),
        type_compte: compte.type_compte.clone(),
        date: iso(debit),
        date_operation: achat.filter(|a| *a != debit).map(iso).unwrap_or_default(),
        montant: montant_fr(if sortie { -cts } else { cts }),
        libelle: libelle.clone(),
        libelle_brut: libelle,
        nature: if carte { "DEFERRED_CARD".into() } else { String::new() },
        categorie: String::new(),
        a_venir,
    })
}

/// Libellé donné par la banque, sinon le nom de l'autre partie, sinon la nature de l'opération.
fn libelle(t: &Value, sortie: bool) -> String {
    let infos = match &t["remittance_information"] {
        Value::Array(infos) => infos.iter().filter_map(en_texte).collect::<Vec<_>>().join(" "),
        info => en_texte(info).unwrap_or_default(),
    };
    let infos = espaces_reduits(&infos);
    if !infos.is_empty() {
        return infos;
    }
    let partie = &t[if sortie { "creditor" } else { "debtor" }]["name"];
    let secours = [partie, &t["bank_transaction_code"]["description"], &t["note"]].into_iter().find_map(en_texte);
    espaces_reduits(&secours.unwrap_or_default())
}

/// Jour du prélèvement d'un achat à débit différé : dernier jour du mois, ou du mois suivant après l'arrêté.
pub(crate) fn debit_carte(achat: NaiveDate, arrete: u32) -> NaiveDate {
    let mois = if achat.day() > arrete { 2 } else { 1 };
    premier_du_mois(achat) + Months::new(mois) - Days::new(1)
}

fn premier_du_mois(d: NaiveDate) -> NaiveDate {
    d - Days::new(u64::from(d.day0()))
}
