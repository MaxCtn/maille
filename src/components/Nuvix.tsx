// Signature du studio, au premier lancement seulement (2 s, un clic la passe) : le nom s'allume en points, le courant
// saute, et le point orange file jusqu'à la demi-maille framboise du logo, qu'il allume. Même trame que la carte de
// visite de Nuvix (Geist Black échantillonnée).
import { useEffect, useRef } from "react";
import { useReducedMotion } from "motion/react";

const LED =
  "oooo.....oooo..oooo....oooo..oooo......oooo.oooo..oooo.....ooooo|ooooo....oooo..oooo....oooo..oooo......oooo.oooo..ooooo....oooo.|ooooo....oooo..oooo....oooo..oooo......oooo.oooo...oooo...ooooo.|ooooo....oooo..oooo....oooo...oooo.....oooo.oooo...ooooo..oooo..|oooooo...oooo..oooo....oooo...oooo....oooo..oooo....oooo.ooooo..|oooooo...oooo..oooo....oooo...oooo....oooo..oooo....ooooooooo...|ooooooo..oooo..oooo....oooo...oooo....oooo..oooo.....oooooooo...|ooooooo..oooo..oooo....oooo....oooo...oooo..oooo.....ooooooo....|oooooooo.oooo..oooo....oooo....oooo..oooo...oooo......oooooo....|oooooooo.oooo..oooo....oooo....oooo..oooo...oooo......ooooo.....|ooooooooooooo..oooo....oooo....oooo..oooo...oooo......ooooo.....|oooo.oooooooo..oooo....oooo.....oooo.oooo...oooo......oooooo....|oooo.oooooooo..oooo....oooo.....oooooooo....oooo.....ooooooo....|oooo..ooooooo..oooo....oooo.....oooooooo....oooo.....oooooooo...|oooo..ooooooo..oooo....oooo.....oooooooo....oooo....ooooooooo...|oooo..ooooooo..ooooo...oooo......ooooooo....oooo....oooo.ooooo..|oooo...oooooo...ooooooooooo......oooooo.....oooo...ooooo..oooo..|oooo...oooooo...ooooooooooo......oooooo.....oooo...oooo...ooooo.|oooo....ooooo...oooooooooo.......oooooo.....oooo..ooooo....oooo.|oooo....ooooo....oooooooo.........ooooo.....oooo..ooooo....ooooo|ooo......ooo.......ooooo..........oooo.......ooo..oooo......ooo.".split("|");
const COLS = LED[0].length;
const ORANGE = [255, 122, 47];
const FRAMBOISE = [255, 77, 141];
/** En ms : le nom tient, le courant saute, le point rejoint le logo. */
const TENU = 1250;
const COUPE = 1420;
const FIN = 2050;

export function Nuvix({ fin }: { fin: () => void }) {
  const toile = useRef<HTMLCanvasElement>(null);
  const boite = useRef<HTMLButtonElement>(null);
  const calme = useReducedMotion();
  const finir = useRef(fin);
  finir.current = fin;

  useEffect(() => {
    const c = toile.current!;
    const g = c.getContext("2d")!;
    const [W, H] = [innerWidth, innerHeight];
    const dpr = Math.min(3, devicePixelRatio || 1);
    c.width = W * dpr;
    c.height = H * dpr;
    g.scale(dpr, dpr);
    const pas = Math.min(W * 0.8, 420) / COLS;
    const cote = pas * 0.66;
    const [x0, y0] = [(W - pas * COLS) / 2, H * 0.47 - (pas * LED.length) / 2];
    boite.current!.style.setProperty("--y", `${y0 - 44}px`);
    const points = LED.flatMap((r, y) =>
      [...r].flatMap((ch, x) => {
        if (ch !== "o") return [];
        const n = Math.sin(x * 12.9898 + y * 78.233) * 43758.5453;
        const k = n - Math.floor(n);
        return [{ x: x0 + x * pas, y: y0 + y * pas, a: 80 + (x / COLS) * 330 + k * 180, f: 0.95 - (y / LED.length) * 0.2 - k * 0.12 }];
      }),
    );
    const depart = { x: W / 2, y: y0 + pas * LED.length + 46 };
    const logo = document.querySelector("[data-accent]")?.getBoundingClientRect();
    const but = logo ? { x: logo.x + logo.width / 2, y: logo.y + logo.height / 2 } : depart;

    let image = 0;
    const t0 = performance.now();
    const dessiner = (instant: number) => {
      const t = calme ? Math.min(instant - t0 + 620, FIN + 1) : instant - t0;
      g.clearRect(0, 0, W, H);
      const courant = calme ? Number(t < COUPE) : t < TENU ? 1 : t < TENU + 60 ? 0.15 : t < TENU + 120 ? 0.8 : t < COUPE ? 0.1 : 0;
      for (const d of courant ? points : []) {
        const age = t - d.a;
        if (age < 0) continue;
        const chaud = calme ? 0 : Math.max(0, 1 - age / 220);
        g.globalAlpha = Math.min(1, d.f + chaud * 0.3) * courant;
        g.fillStyle = chaud > 0.25 ? `rgb(${ORANGE})` : "#f6f4ef";
        const p = cote * (1 + chaud * 0.35);
        g.fillRect(d.x - (p - cote) / 2, d.y - (p - cote) / 2, p, p);
      }
      const m = Math.max(0, Math.min(1, (t - COUPE) / (FIN - COUPE)));
      const e = calme ? 0 : 1 - (1 - m) ** 3;
      g.globalAlpha = Math.max(0, Math.min(1, (t - 420) / 160));
      g.fillStyle = `rgb(${ORANGE.map((v, i) => Math.round(v + (FRAMBOISE[i] - v) * e))})`;
      g.beginPath();
      g.arc(depart.x + (but.x - depart.x) * e, depart.y + (but.y - depart.y) * e, 3.5 + e * 2.5, 0, 7);
      g.fill();
      g.globalAlpha = 1;
      boite.current?.classList.toggle("eteint", t >= TENU);
      if (t < FIN) image = requestAnimationFrame(dessiner);
      else finir.current();
    };
    image = requestAnimationFrame(dessiner);
    return () => cancelAnimationFrame(image);
  }, [calme]);

  return (
    <button ref={boite} onClick={fin} aria-label="Created by Nuvix. Passer." className="nuvix">
      <canvas ref={toile} aria-hidden />
      <span aria-hidden>Created by</span>
    </button>
  );
}
