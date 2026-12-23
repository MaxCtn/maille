// La liste vient du cœur de l'app : les sites où Claude a le droit de chercher sont aussi les seuls qu'il peut faire ouvrir.
import SITES from "../../core/src/conseiller/sites.json";

/** Un lien écrit par Claude peut lui avoir été soufflé par une page piégée, avec tes chiffres dans l'adresse : hors de ces sites, il ne s'ouvre pas. */
export function siteSur(url: string): boolean {
  try {
    const { protocol, hostname, port, username } = new URL(url);
    return protocol === "https:" && !port && !username && SITES.some((s) => hostname === s || hostname.endsWith(`.${s}`));
  } catch {
    return false;
  }
}
