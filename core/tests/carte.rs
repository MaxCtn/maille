//! Ce que la carte à débit différé va prélever : les achats déjà faits d'abord, la moyenne des derniers relevés pour ce
//! qu'on ne sait pas encore. Données inventées.

use chrono::NaiveDate;
use std::fs;

const ENTETE: &str =
    "compte_id;compte;type_compte;date;date_operation;montant;libelle;libelle_brut;type;categorie;a_venir\n";

/// Un compte courant, sa carte, et ce qui s'y est passé.
struct Cas(String);

impl Cas {
    /// Trois relevés de 900, 1 000 et 1 100 € : 1 000 € en moyenne.
    fn trois_releves() -> Self {
        Cas(ENTETE.into()).releve("2026-01-31", "-900,00").releve("2026-02-28", "-1000,00").releve("2026-03-31", "-1100,00")
    }

    /// `jours` : celui du débit, puis celui de l'achat.
    fn ligne(mut self, compte: &str, jours: [&str; 2], montant: &str, libelle: &str, nature: &str, a_venir: &str) -> Self {
        self.0 += &format!("{compte};{};{};{montant};{libelle};{libelle};{nature};;{a_venir}\n", jours[0], jours[1]);
        self
    }

    fn releve(self, date: &str, montant: &str) -> Self {
        self.ligne("C1;C/C;CHECKING", [date; 2], montant, "RELEVE CARTE 4810", "CARD_SUMMARY", "")
    }

    /// Achats débités un par un sur le compte courant, petits ou gros.
    fn directs(self, jours: &[&str]) -> Self {
        self.directs_de("-15,00", jours)
    }

    fn directs_de(self, montant: &str, jours: &[&str]) -> Self {
        jours.iter().fold(self, |cas, j| {
            let libelle = format!("PAIEMENT CB {}{} CAEN ZZ", &j[8..10], &j[5..7]);
            cas.ligne("C1;C/C;CHECKING", [j; 2], montant, &libelle, "UNKNOWN", "")
        })
    }

    /// Achat de la carte différée, connu avant d'être prélevé.
    fn differe(self, debit: &str, achat: &str, montant: &str) -> Self {
        self.ligne("C1-CB;Carte;CARD", [debit, achat], montant, "EPICERIE ZORBA", "DEFERRED_CARD", "")
    }

    /// Le détail des trois relevés.
    fn detail(self) -> Self {
        self.differe("2026-01-31", "2026-01-10", "-900,00")
            .differe("2026-02-28", "2026-02-10", "-1000,00")
            .differe("2026-03-31", "2026-03-10", "-1100,00")
    }

    /// Lignes « Carte » à venir : (jour, montant, estimé).
    fn prevus(&self, aujourd_hui: &str) -> Vec<(String, f64, bool)> {
        let tmp = tempfile::tempdir().unwrap();
        let exports = tmp.path().join("exports");
        fs::create_dir_all(&exports).unwrap();
        fs::write(exports.join(format!("operations-{aujourd_hui}.csv")), &self.0).unwrap();
        let comptes = "compte_id;compte;type_compte;solde;devise\nC1;C/C;CHECKING;3000,00;EUR\n";
        fs::write(exports.join(format!("comptes-{aujourd_hui}.csv")), comptes).unwrap();
        let jour = NaiveDate::parse_from_str(aujourd_hui, "%Y-%m-%d").unwrap();
        let p = maille_core::charger(tmp.path(), jour, "t".into()).unwrap();
        let carte = p.resume.echeances.iter().filter(|e| e.libelle == "Releve Carte");
        let lignes: Vec<_> = carte.map(|e| (e.date.clone(), e.montant, e.estime)).collect();
        assert_eq!(lignes.len(), p.resume.echeances.len(), "que des lignes de carte : {:?}", p.resume.echeances);
        lignes
    }
}

fn l(date: &str, montant: f64, estime: bool) -> (String, f64, bool) {
    (date.into(), montant, estime)
}

const DEPUIS_LE_26_MARS: [&str; 6] = ["2026-03-26", "2026-03-28", "2026-03-30", "2026-04-02", "2026-04-05", "2026-04-08"];

#[test]
fn toujours_en_differe_sans_detail_la_moyenne() {
    assert_eq!(Cas::trois_releves().prevus("2026-04-10"), [l("2026-04-30", -1000.0, true)]);
}

/// Repassée en débit immédiat le 26 mars : il ne reste à prélever que les deux achats faits avant.
#[test]
fn repassee_en_immediat_seulement_les_achats_d_avant() {
    let cas = Cas::trois_releves()
        .detail()
        .differe("2026-04-30", "2026-03-22", "-40,00")
        .differe("2026-04-30", "2026-03-24", "-25,50")
        .directs(&DEPUIS_LE_26_MARS);
    assert_eq!(cas.prevus("2026-04-10"), [l("2026-04-30", -65.5, false)]);
    // une fois ce dernier relevé passé, plus rien : surtout pas la moyenne des anciens
    let apres = cas.releve("2026-04-30", "-65,50").directs(&["2026-04-15", "2026-04-22", "2026-05-02"]);
    assert_eq!(apres.prevus("2026-05-05"), []);
}

/// Les deux façons de débiter se croisent quelques jours : un achat encore différé après les premiers directs.
#[test]
fn repassee_en_immediat_avec_quelques_jours_croises() {
    let cas = Cas::trois_releves().detail().differe("2026-04-30", "2026-03-29", "-40,00").directs(&DEPUIS_LE_26_MARS);
    assert_eq!(cas.prevus("2026-04-10"), [l("2026-04-30", -1000.0, true)], "quatre achats directs depuis : pas assez pour conclure");
    assert_eq!(cas.directs(&["2026-04-09", "2026-04-10"]).prevus("2026-04-10"), [l("2026-04-30", -40.0, false)]);
}

/// La banque arrête la carte le 15, l'app suppose le 20 : le relevé des derniers achats différés arrive plus tard qu'elle
/// ne le croit. Il ne prouve pas que la carte est encore en différé.
#[test]
fn repassee_en_immediat_jour_d_arrete_mal_connu() {
    let cas = Cas::trois_releves()
        .detail()
        .differe("2026-04-30", "2026-03-17", "-40,00")
        .releve("2026-04-30", "-40,00")
        .directs(&["2026-03-18", "2026-03-23"])
        .directs(&DEPUIS_LE_26_MARS);
    assert_eq!(cas.prevus("2026-05-05"), []);
}

/// Sans le détail de la carte : au prorata des jours d'avant le changement (21 au 25 mars, sur 31 jours).
#[test]
fn repassee_en_immediat_sans_detail_au_prorata() {
    let cas = Cas::trois_releves().directs_de("-85,00", &DEPUIS_LE_26_MARS);
    assert_eq!(cas.prevus("2026-04-10"), [l("2026-04-30", -161.29, true)]);
    let apres = cas.releve("2026-04-30", "-150,00").directs_de("-250,00", &["2026-04-15", "2026-04-22", "2026-05-02"]);
    assert_eq!(apres.prevus("2026-05-05"), []);
}

/// La carte en est déjà au relevé suivant : celui-ci ne bougera plus, son montant est connu au centime.
#[test]
fn releve_clos_montant_exact() {
    let cas = Cas::trois_releves()
        .detail()
        .differe("2026-04-30", "2026-03-25", "-300,00")
        .differe("2026-04-30", "2026-04-10", "-200,00")
        .differe("2026-05-31", "2026-04-22", "-30,00");
    assert_eq!(cas.prevus("2026-04-24"), [l("2026-04-30", -500.0, false), l("2026-05-31", -1000.0, true)]);
}

/// Relevé encore ouvert : d'autres achats viendront. La moyenne, sauf si on l'a déjà dépassée.
#[test]
fn releve_ouvert_la_moyenne_puis_les_achats_s_ils_la_depassent() {
    let cas = Cas::trois_releves().detail().differe("2026-04-30", "2026-03-25", "-300,00");
    assert_eq!(cas.prevus("2026-04-10"), [l("2026-04-30", -1000.0, true)]);
    let cher = cas.differe("2026-04-30", "2026-04-09", "-950,00");
    assert_eq!(cher.prevus("2026-04-10"), [l("2026-04-30", -1250.0, false)]);
}

/// Passage au débit différé : annoncé dès les premiers achats, sans attendre trois relevés.
#[test]
fn passage_au_differe_annonce_tout_de_suite() {
    let cas = Cas(ENTETE.into())
        .directs(&["2026-01-12", "2026-02-19", "2026-03-10"])
        .differe("2026-04-30", "2026-04-02", "-80,00")
        .differe("2026-04-30", "2026-04-06", "-20,00");
    assert_eq!(cas.prevus("2026-04-10"), [l("2026-04-30", -100.0, false)]);
}

/// Une carte différée et une autre à débit immédiat, dont on se sert plus que d'habitude : la première n'a pas changé.
#[test]
fn deux_cartes_rien_a_conclure() {
    let cas = Cas::trois_releves().directs(&["2026-02-03", "2026-02-20", "2026-03-05"]).directs(&DEPUIS_LE_26_MARS);
    assert_eq!(cas.prevus("2026-04-10"), [l("2026-04-30", -1000.0, true)]);
}

/// Une nouvelle carte à débit immédiat pour les petits achats, sans le détail de l'autre : ce que la carte différée va
/// prélever ne disparaît pas.
#[test]
fn nouvelle_petite_carte_ne_cache_pas_la_grande() {
    let cas = Cas::trois_releves().directs(&["2026-04-02", "2026-04-04", "2026-04-05", "2026-04-07", "2026-04-08", "2026-04-09"]);
    assert_eq!(cas.prevus("2026-04-20"), [l("2026-04-30", -1000.0, true), l("2026-05-30", -1000.0, true)]);
}

/// Des achats directs, mais les relevés continuent d'arriver : c'est une deuxième carte.
#[test]
fn un_releve_de_plus_dement_le_changement() {
    let cas = Cas::trois_releves()
        .directs_de("-250,00", &DEPUIS_LE_26_MARS)
        .directs_de("-350,00", &["2026-04-25", "2026-05-12", "2026-05-28"])
        .releve("2026-04-30", "-1050,00")
        .releve("2026-05-31", "-1000,00");
    assert_eq!(cas.prevus("2026-06-05"), [l("2026-06-30", -1050.0, true)]);
}

/// Le 31 tombe un samedi, la banque prélève le 30 : les achats datés du 31 sont déjà payés.
#[test]
fn releve_deja_preleve_pas_annonce_une_deuxieme_fois() {
    let cas = Cas(ENTETE.into()).releve("2026-01-30", "-900,00").differe("2026-01-31", "2026-01-10", "-900,00");
    assert_eq!(cas.prevus("2026-01-30"), []);
}

/// Achats de la carte pas encore comptabilisés : dans le relevé à venir, pas une ligne chacun.
#[test]
fn achats_en_attente_dans_le_releve_a_venir() {
    let cas = Cas(ENTETE.into())
        .differe("2026-04-30", "2026-04-02", "-80,00")
        .ligne("C1-CB;Carte;CARD", ["2026-04-30", "2026-04-09"], "-12,00", "EPICERIE ZORBA", "DEFERRED_CARD", "oui")
        .ligne("C1-CB;Carte;CARD", ["2026-04-30", "2026-04-10"], "-8,00", "BOUTIQUE ZEPHYR", "DEFERRED_CARD", "oui");
    assert_eq!(cas.prevus("2026-04-10"), [l("2026-04-30", -100.0, false)]);
}
