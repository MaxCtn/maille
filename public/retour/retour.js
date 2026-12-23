// Le code de la banque est dans l'adresse de cette page. Il est repassé à l'app tel quel, et n'est envoyé nulle part.
// Il ne sert qu'une fois, et à rien sans la clé gardée dans Maille : l'adresse peut donc rester affichée, pour être copiée.
"use strict";
{
  const el = (id) => document.getElementById(id);
  const adresse = location.href;
  const recu = new URLSearchParams(location.search);
  if (recu.has("state") || recu.has("code") || recu.has("error")) {
    const refus = recu.has("error");
    el("titre").textContent = refus ? "Ta banque n'a pas donné son accord" : "Ta banque a dit oui";
    el("texte").textContent = refus ? "Reviens dans Maille pour réessayer." : "Il reste un clic pour que Maille lise tes comptes.";
    const lien = el("ouvrir");
    lien.href = `maille://retour${location.search}`;
    lien.hidden = false;
    el("secours").hidden = false;
    el("copier").addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(adresse);
        el("fait").textContent = "Adresse copiée.";
      } catch {
        el("fait").textContent = adresse;
      }
    });
  }
}
