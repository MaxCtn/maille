//! Lecture du flux SSE de l'API Messages : reconstruit la réponse bloc par bloc, telle que l'API l'aurait
//! renvoyée d'un coup. Les blocs de réflexion (texte vide, signature) doivent repartir à l'identique.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{ErreurApi, Modele, type_de};

/// Jetons et recherches d'un appel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Usage {
    pub entree: u64,
    pub sortie: u64,
    pub cache_ecrit: u64,
    pub cache_lu: u64,
    pub recherches: u64,
}

impl Usage {
    /// Les valeurs du flux sont des totaux : la dernière vue l'emporte.
    fn fusionner(&mut self, u: &Value) {
        let lire = |cle: &str| u.get(cle).and_then(Value::as_u64);
        if let Some(v) = lire("input_tokens") {
            self.entree = v;
        }
        if let Some(v) = lire("output_tokens") {
            self.sortie = v;
        }
        if let Some(v) = lire("cache_creation_input_tokens") {
            self.cache_ecrit = v;
        }
        if let Some(v) = lire("cache_read_input_tokens") {
            self.cache_lu = v;
        }
        if let Some(v) = u.pointer("/server_tool_use/web_search_requests").and_then(Value::as_u64) {
            self.recherches = v;
        }
    }

    /// Coût en dollars, au tarif public de décembre 2026 ; 0,01 $ la recherche.
    pub fn cout(&self, modele: Modele) -> f64 {
        // dollars le million de jetons : lus, écrits par le modèle, mis en cache, relus du cache
        let (entree, sortie, cache_ecrit, cache_lu) = match modele {
            Modele::Precis => (4.0, 20.0, 5.0, 0.2),
            // au-delà de 100 000 jetons envoyés (cache compris), tout l'appel passe au tarif long
            Modele::Rapide if self.entree + self.cache_ecrit + self.cache_lu > 100_000 => (0.5, 2.5, 0.625, 0.05),
            Modele::Rapide => (0.1, 0.5, 0.125, 0.01),
        };
        (self.entree as f64 * entree
            + self.sortie as f64 * sortie
            + self.cache_ecrit as f64 * cache_ecrit
            + self.cache_lu as f64 * cache_lu)
            / 1e6
            + self.recherches as f64 * 0.01
    }
}

/// Ce qu'un événement du flux change pour l'affichage.
pub enum Signal {
    Rien,
    Reflexion,
    Texte(String),
    /// Bloc `i` complet (une étape s'affiche à ce moment-là, son entrée étant connue).
    Fin(usize),
}

/// Réponse complète d'un appel.
pub struct Reponse {
    pub contenu: Vec<Value>,
    pub stop: String,
    pub usage: Usage,
    /// Entrées d'outils au JSON illisible, par identifiant d'appel (texte brut reçu).
    pub invalides: HashMap<String, String>,
    /// Bac à sable utilisé par l'API pour filtrer les recherches web.
    pub conteneur: Option<String>,
}

#[derive(Default)]
pub struct Assembleur {
    blocs: Vec<Value>,
    json: HashMap<usize, String>,
    invalides: HashMap<String, String>,
    usage: Usage,
    stop: Option<String>,
    conteneur: Option<String>,
    fini: bool,
    contenu: bool,
}

impl Assembleur {
    pub fn recevoir(&mut self, d: &Value) -> Result<Signal, ErreurApi> {
        let conteneur = d.pointer("/message/container/id").or_else(|| d.pointer("/delta/container/id"));
        if let Some(id) = conteneur.and_then(Value::as_str) {
            self.conteneur = Some(id.to_string());
        }
        match type_de(d) {
            "message_start" => {
                if let Some(u) = d.pointer("/message/usage") {
                    self.usage.fusionner(u);
                }
                Ok(Signal::Rien)
            }
            "content_block_start" => {
                let i = index(d)?;
                let bloc = d.get("content_block").cloned().unwrap_or_else(|| json!({}));
                let reflexion = matches!(type_de(&bloc), "thinking" | "redacted_thinking");
                if self.blocs.len() <= i {
                    self.blocs.resize(i + 1, Value::Null);
                }
                self.blocs[i] = bloc;
                self.contenu = true;
                Ok(if reflexion { Signal::Reflexion } else { Signal::Rien })
            }
            "content_block_delta" => {
                let i = index(d)?;
                let delta = d.get("delta").unwrap_or(&Value::Null);
                let lire = |cle: &str| delta.get(cle).and_then(Value::as_str).unwrap_or("");
                let Some(bloc) = self.blocs.get_mut(i).filter(|b| b.is_object()) else {
                    return Err(ErreurApi::new("flux", "Flux de réponse incohérent (morceau sans bloc)."));
                };
                match type_de(delta) {
                    "text_delta" => {
                        ajouter(bloc, "text", lire("text"));
                        return Ok(Signal::Texte(lire("text").to_string()));
                    }
                    "thinking_delta" => ajouter(bloc, "thinking", lire("thinking")),
                    "signature_delta" => bloc["signature"] = json!(lire("signature")),
                    "input_json_delta" => self.json.entry(i).or_default().push_str(lire("partial_json")),
                    "citations_delta" => {
                        if let Some(c) = delta.get("citation") {
                            match bloc.get_mut("citations") {
                                Some(Value::Array(liste)) => liste.push(c.clone()),
                                _ => bloc["citations"] = json!([c]),
                            }
                        }
                    }
                    _ => {}
                }
                Ok(Signal::Rien)
            }
            "content_block_stop" => {
                let i = index(d)?;
                if let (Some(brut), Some(bloc)) = (self.json.remove(&i), self.blocs.get_mut(i)) {
                    let lu = if brut.trim().is_empty() { Ok(json!({})) } else { serde_json::from_str::<Value>(&brut) };
                    match lu {
                        Ok(v) => bloc["input"] = v,
                        Err(_) => {
                            if let Some(id) = bloc.get("id").and_then(Value::as_str) {
                                self.invalides.insert(id.to_string(), brut);
                            }
                            bloc["input"] = json!({});
                        }
                    }
                }
                Ok(Signal::Fin(i))
            }
            "message_delta" => {
                if let Some(s) = d.pointer("/delta/stop_reason").and_then(Value::as_str) {
                    self.stop = Some(s.to_string());
                }
                if let Some(u) = d.get("usage") {
                    self.usage.fusionner(u);
                }
                Ok(Signal::Rien)
            }
            "message_stop" => {
                self.fini = true;
                Ok(Signal::Rien)
            }
            "error" => Err(ErreurApi::depuis_json(Some(d), None)),
            _ => Ok(Signal::Rien),
        }
    }

    pub fn bloc(&self, i: usize) -> Option<&Value> {
        self.blocs.get(i)
    }

    /// Un bloc a commencé : ce qui a été affiché ne doit pas être affiché deux fois (pas de nouvel essai).
    pub fn a_du_contenu(&self) -> bool {
        self.contenu
    }

    pub fn terminer(self) -> Result<Reponse, ErreurApi> {
        if !self.fini {
            return Err(ErreurApi::new("flux", "La réponse s'est interrompue avant la fin. Réessaie."));
        }
        Ok(Reponse {
            contenu: self.blocs.into_iter().filter(Value::is_object).collect(),
            stop: self.stop.unwrap_or_else(|| "end_turn".into()),
            usage: self.usage,
            invalides: self.invalides,
            conteneur: self.conteneur,
        })
    }
}

fn index(d: &Value) -> Result<usize, ErreurApi> {
    d.get("index")
        .and_then(Value::as_u64)
        .map(|i| i as usize)
        .ok_or_else(|| ErreurApi::new("flux", "Flux de réponse incohérent (bloc sans index)."))
}

fn ajouter(bloc: &mut Value, cle: &str, morceau: &str) {
    match bloc.get_mut(cle) {
        Some(Value::String(s)) => s.push_str(morceau),
        _ => bloc[cle] = json!(morceau),
    }
}
