// La escena del grafo de git, atada al scroll. Al llegar se fija en pantalla y cuenta tres cosas
// seguidas:
//   1. el título, sobre el grafo atenuado (la historia hasta que nace el primer agente);
//   2. el título sube y se va, el grafo se enciende y se dibuja: cada commit traza sus líneas
//      desde sus padres y aparece su burbuja, mientras la tira corre hacia la derecha (lo más
//      nuevo queda a la izquierda);
//   3. con la historia completa, el grafo se atenúa otra vez y aparece el mensaje de cierre.
//
// Va en los dos sentidos: subir lo deshace. El HTML trae todo terminado y en columna (es lo que se
// ve sin JavaScript o con «reducir movimiento»).
import { gsap } from "gsap";
import { DrawSVGPlugin } from "gsap/DrawSVGPlugin";
import { ScrollTrigger } from "gsap/ScrollTrigger";

gsap.registerPlugin(DrawSVGPlugin, ScrollTrigger);

const root = document.querySelector<HTMLElement>("[data-git]");
const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

if (root && !reduce) scene(root);

function scene(root: HTMLElement) {
  const copy = root.querySelector<HTMLElement>("[data-git-copy]")!;
  const end = root.querySelector<HTMLElement>("[data-git-end]")!;
  const ripples = [...root.querySelectorAll<SVGCircleElement>("[data-ripple]")];
  const strip = root.querySelector<SVGSVGElement>("[data-git-strip]")!;
  const nodes = [...root.querySelectorAll<SVGGElement>("[data-node]")];
  const edges = [...root.querySelectorAll<SVGPathElement>("[data-to]")];
  const xs = nodes.map((n) => Number(n.dataset.x));
  const box = strip.viewBox.baseVal;
  const last = nodes.length - 1;

  root.classList.add("is-live");

  // Dónde va la tira para que el commit `i` quede al centro, sin que sus puntas se metan en el
  // desvanecido de los bordes: lo más viejo nunca pasa del 80% del ancho y lo más nuevo, del 20%.
  const shift = (i: number) => {
    const vw = root.clientWidth;
    const scale = strip.getBoundingClientRect().height / box.height;
    const min = vw * 0.8 - xs[0] * scale;
    const max = Math.max(min, vw * 0.2 - xs[last] * scale);
    return gsap.utils.clamp(min, max, vw * 0.5 - xs[i] * scale);
  };

  // El principio: la historia hasta que nacen la feature y el primer agente, atenuada bajo el
  // título, para que el texto quede encima del grafo y no de carriles vacíos.
  const shown = 6;
  const steps = last - shown;
  gsap.set(edges.filter((e) => Number(e.dataset.to) > shown), { drawSVG: "0%" });
  gsap.set(nodes.slice(shown + 1), { scale: 0.3, opacity: 0, transformOrigin: "50% 50%" });
  gsap.set(strip, { opacity: 0.16 });
  gsap.set(end, { opacity: 0, y: 28 });
  gsap.set(ripples, { opacity: 0, scale: 1, transformOrigin: "50% 50%" });

  const tl = gsap.timeline({ paused: true, defaults: { ease: "power1.inOut" } });
  // 1 → 2: el título se va y el grafo se enciende.
  tl.to(copy, { y: -56, opacity: 0, duration: 1, ease: "power2.in" }, 0.8)
    .to(strip, { opacity: 1, duration: 1.1 }, 1);

  // 2: la historia, un commit por paso; la tira corre de un tirón, sin frenar entre commits.
  const draw = 1.6;
  tl.fromTo(
    strip,
    { x: () => shift(shown) },
    { x: () => shift(last), duration: steps + 0.4, ease: "sine.inOut", immediateRender: true },
    draw - 0.4,
  );
  for (let i = shown + 1; i <= last; i++) {
    const at = draw + (i - shown - 1);
    tl.to(edges.filter((e) => Number(e.dataset.to) === i), { drawSVG: "100%", duration: 0.75 }, at)
      .to(nodes[i], { scale: 1, opacity: 1, duration: 0.7, ease: "expo.out" }, at + 0.5)
      // La onda: sale del borde de la burbuja y se apaga.
      // (empieza y termina invisible: al volver hacia arriba no queda a medias).
      .to(ripples[i], { keyframes: { opacity: [0, 0.55, 0], scale: [1, 1.25, 2.1] }, duration: 0.9, ease: "power1.out" }, at + 0.5);
  }

  // 3: el cierre, sobre el grafo atenuado como el principio.
  tl.to(strip, { opacity: 0.16, duration: 1 }, draw + steps + 0.3)
    .to(end, { opacity: 1, y: 0, duration: 1, ease: "power2.out" }, draw + steps + 0.5)
    .to({}, { duration: 1 });

  ScrollTrigger.create({
    trigger: root,
    start: "top top",
    end: () => `+=${tl.duration() * 170}`,
    pin: true,
    scrub: 1,
    animation: tl,
    invalidateOnRefresh: true,
  });

  // Lo de arriba cambia de alto al cargar las fuentes (y el orquestador fija el suyo): se vuelven
  // a medir los puntos donde empieza y termina.
  document.fonts?.ready.then(() => requestAnimationFrame(() => ScrollTrigger.refresh()));
  window.addEventListener("load", () => ScrollTrigger.refresh(), { once: true });
}
