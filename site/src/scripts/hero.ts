// La animación del inicio, con GSAP. Un solo momento orquestado: aparece el logo, el título entra
// por líneas, después el resto, y abajo aparece el orquestador y recorre el flujo real de Orion:
// se escribe la tarea, se arma el plan, se revisa en el tablero, se lanzan los agentes, cada uno
// pasa por «Por revisar», se aprueba y queda el plan terminado, listo para integrar. Corre una sola
// vez, cuando el orquestador entra en pantalla.
//
// El HTML trae el orquestador terminado (es lo que se ve sin JavaScript o con «reducir
// movimiento»); acá cada vuelta empieza poniéndolo en cero.
import { gsap } from "gsap";
import { DrawSVGPlugin } from "gsap/DrawSVGPlugin";
import { ScrollTrigger } from "gsap/ScrollTrigger";
import { SplitText } from "gsap/SplitText";
import { TextPlugin } from "gsap/TextPlugin";

gsap.registerPlugin(DrawSVGPlugin, ScrollTrigger, SplitText, TextPlugin);

const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

const nav = document.querySelector<HTMLElement>(".nav");
const logo = document.querySelector<HTMLElement>(".hero-logo");
const title = document.querySelector<HTMLElement>(".hero-title");
const side = document.querySelector<HTMLElement>(".hero-side");
const stage = document.querySelector<HTMLElement>(".hero-demo");
const orc = document.querySelector<HTMLElement>("[data-orc]");

// La cabecera toma fondo apenas la página se mueve. Con un listener y no con ScrollTrigger: uno
// con `end: "max"` se apagaba al llegar al final de la página y la cabecera quedaba transparente.
if (nav) {
  const scrolled = () => nav.classList.toggle("scrolled", window.scrollY > 8);
  scrolled();
  window.addEventListener("scroll", scrolled, { passive: true });
  // El botón Descargar de la cabecera aparece cuando el del inicio queda arriba, fuera de la vista.
  const primary = document.getElementById("primary-download");
  if (primary) {
    new IntersectionObserver(([entry]) => {
      nav.classList.toggle("has-cta", !entry.isIntersecting && entry.boundingClientRect.top < 0);
    }, { rootMargin: "-60px 0px 0px 0px" }).observe(primary);
  } else {
    nav.classList.add("has-cta");
  }
}

if (logo && title && side && stage && orc) {
  // Fuera de macOS el atajo es Ctrl, como en la app.
  if (!/Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent)) {
    orc.querySelectorAll("[data-mod]").forEach((k) => (k.textContent = (k.textContent ?? "").replace("⌘", "Ctrl")));
  }
  const lines = graphLines(orc);
  const loop = orchestrator(orc, lines);
  if (reduce) {
    gsap.set([logo, title, side, stage], { autoAlpha: 1 });
    loop.seek("settled", false);
    // Sin animación, el cuerpo vuelve a medir lo que su contenido.
    gsap.set(orc.querySelector(".orc-body"), { clearProps: "height" });
    lines();
  } else {
    // Desde acá los pasos van uno encima del otro y el alto del cuerpo lo maneja la animación, que
    // se pone en cero antes de que aparezca la ventana para no mostrar primero el final.
    orc.classList.add("is-live");
    loop.seek(0.001, false);
    // Partir en líneas con la fuente ya cargada: con la de reemplazo los cortes caen en otro lado.
    document.fonts.ready.then(() => {
      lines();
      intro(logo, title, side, stage, loop);
    });
  }
}

function intro(logo: HTMLElement, title: HTMLElement, side: HTMLElement, stage: HTMLElement, loop: gsap.core.Timeline) {
  // Cada pieza queda en su punto de partida antes de empezar: un from() puesto más adelante en la
  // línea de tiempo no se aplica hasta que le toca, y mientras tanto se veía entero y daba un salto.
  // autoAlpha deja a los hijos en `visibility: inherit`: el contenedor tiene que verse primero.
  gsap.set(side.children, { autoAlpha: 0, y: 14 });
  gsap.set(side, { autoAlpha: 1 });
  gsap.set(stage, { autoAlpha: 0, y: 64, rotateX: 10 });
  gsap.set(logo, { autoAlpha: 0, scale: 0.6, rotate: -10, filter: "blur(10px)" });

  const tl = gsap.timeline({ defaults: { ease: "expo.out" } });
  tl.to(logo, { autoAlpha: 1, scale: 1, rotate: 0, filter: "blur(0px)", duration: 1.3 }, 0);
  SplitText.create(title, {
    type: "lines",
    mask: "lines",
    linesClass: "line",
    // Si cambia el ancho, vuelve a partir y la animación sigue donde iba.
    autoSplit: true,
    onSplit(self) {
      gsap.set(self.lines, { yPercent: 110 });
      gsap.set(title, { autoAlpha: 1 });
      return tl.to(self.lines, { yPercent: 0, duration: 1.2, stagger: 0.09 }, 0.3);
    },
  });
  tl.to(side.children, { autoAlpha: 1, y: 0, duration: 1, stagger: 0.08 }, 0.7)
    .to(stage, { autoAlpha: 1, y: 0, rotateX: 0, duration: 1.6 }, 0.9)
    .add(() => {
      // Arranca cuando el orquestador ya se ve bien, no apenas asoma abajo.
      ScrollTrigger.create({ trigger: stage, start: "top 75%", once: true, onEnter: () => loop.play() });
    }, 1.2);
}

/// Las líneas del grafo de dependencias, como `Board::lines` en view.rs: en el carril 0, rectas de
/// un círculo al de abajo; en los demás, salen por la izquierda, bajan por su carril (20 px cada
/// uno) con las esquinas curvas y entran al otro círculo. Las dos terminan en una punta. Devuelve
/// la función que las vuelve a trazar.
function graphLines(orc: HTMLElement) {
  const draw = () => {
    orc.querySelectorAll<HTMLElement>("[data-graph]").forEach((graph) => {
      const box = graph.getBoundingClientRect();
      graph.querySelectorAll<SVGGElement>("g[data-edge]").forEach((edge) => {
        const node = (i: string) => {
          const r = graph.querySelector(`[data-i="${i}"] [data-node]`)!.getBoundingClientRect();
          return { x: r.left + r.width / 2 - box.left, y: r.top + r.height / 2 - box.top };
        };
        const [a, b] = (edge.dataset.edge ?? "").split("-").map(node);
        const lane = Number(edge.dataset.lane);
        const [line, head] = edge.querySelectorAll("path");
        if (!lane) {
          line.setAttribute("d", `M ${a.x} ${a.y + 11} V ${b.y - 18}`);
          head.setAttribute("d", `M ${b.x} ${b.y - 12} l -4.5 -7 h 9 Z`);
          return;
        }
        // En angosto los carriles se juntan: que la línea no se salga del tablero.
        const x = Math.max(1, a.x - 4 - lane * 20);
        const r = Math.min(7, Math.abs(b.y - a.y) / 2);
        line.setAttribute(
          "d",
          `M ${a.x - 11} ${a.y} H ${x + r} Q ${x} ${a.y} ${x} ${a.y + r} V ${b.y - r} Q ${x} ${b.y} ${x + r} ${b.y} H ${b.x - 18}`,
        );
        head.setAttribute("d", `M ${b.x - 12} ${b.y} l -7 -4.5 v 9 Z`);
      });
    });
  };
  new ResizeObserver(draw).observe(orc);
  return draw;
}

function orchestrator(orc: HTMLElement, lines: () => void): gsap.core.Timeline {
  const q = gsap.utils.selector(orc);
  const one = <T extends Element = HTMLElement>(sel: string) => q(sel)[0] as T;

  const screens = Object.fromEntries(q("[data-screen]").map((el) => [el.dataset.screen, el]));
  const foots = Object.fromEntries(q("[data-foot]").map((el) => [el.dataset.foot, el]));
  const typed = one("[data-typed]");
  const clock = one("[data-clock]");
  const review = screens.review;
  const track = screens.track;
  const reviewItems = gsap.utils.toArray<HTMLElement>(review.querySelectorAll("[data-reveal]"));
  const reviewLine = review.querySelector<SVGPathElement>(".orc-lines .l")!;
  const reviewHead = review.querySelector<SVGPathElement>(".orc-lines .h")!;
  const trackEdge = track.querySelector<SVGGElement>("g[data-edge]")!;
  const items = gsap.utils.toArray<HTMLElement>(track.querySelectorAll(".orc-item"));
  const panes = gsap.utils.toArray<HTMLElement>(track.querySelectorAll("[data-pane]"));
  const progress = one("[data-progress]");
  const bar = one("[data-bar]");
  const usage = one("[data-usage]");
  const round = (n: number) => track.querySelector<HTMLElement>(`[data-round="${n}"]`)!;
  // Lo que dice cada ronda bajo su título («en curso», «a continuación», «terminada»).
  const words = {
    inProgress: track.dataset.inProgress ?? "",
    upNext: track.dataset.upNext ?? "",
    finished: track.dataset.finished ?? "",
  };

  const body = one(".orc-body");

  // El alto fijo del cuerpo: el del paso más alto. Las tarjetas miden siempre igual y el aviso
  // ocupa su lugar aunque no se vea, así que alcanza con medir cada paso una vez (con el cuerpo en
  // cero, para que ninguno se estire), y otra si cambia el ancho.
  const fit = () => {
    body.style.height = "0";
    const heights = Object.values(screens).map((s) => s.scrollHeight);
    body.style.height = `${Math.max(...heights)}px`;
    lines();
  };
  let width = 0;
  new ResizeObserver(() => {
    if (orc.offsetWidth !== width && orc.classList.contains("is-live")) {
      width = orc.offsetWidth;
      fit();
    }
  }).observe(orc);
  document.fonts.ready.then(() => orc.classList.contains("is-live") && fit());

  const tl = gsap.timeline({ paused: true });

  // Cambiar de paso: el anterior se va y entra el nuevo.
  const screen = (from: string, to: string, at: gsap.Position) => {
    tl.to(screens[from], { autoAlpha: 0, duration: 0.18, ease: "power1.in" }, at)
      .fromTo(screens[to], { autoAlpha: 0, y: 8 }, { autoAlpha: 1, y: 0, duration: 0.45, ease: "expo.out" }, ">");
  };
  const press = (el: Element, at: gsap.Position) =>
    tl.to(el, { scale: 0.95, duration: 0.09, yoyo: true, repeat: 1, ease: "power2.inOut" }, at);

  // Cómo se ve el seguimiento en un momento: el estado de cada subtarea (en su tarjeta y en su
  // panel), la línea del grafo (se mueve mientras trabaja la que se espera, punteada si falta,
  // sólida si ya está), cuál está elegida y a quién señala el aviso de arriba.
  let runs: string[] = [];
  let selected = 0;
  const show = (next: string[], sel: number, done: number) => {
    runs = next;
    selected = sel;
    runs.forEach((run, i) => (items[i].dataset.run = panes[i].dataset.run = run));
    items[2].dataset.dep = runs[0] === "review" ? "review" : "working";
    const style = runs[0] === "working" ? "moving" : runs[0] === "done" ? "solid" : "dashed";
    trackEdge.setAttribute("class", `${style} ${sel === 0 || sel === 2 ? "lit" : ""}`);
    track.dataset.sel = String(sel);
    const waiting = runs.indexOf("review");
    track.dataset.attention = waiting < 0 ? "" : String(waiting);
    progress.textContent = (progress.dataset.progress ?? "").replace("{n}", String(done));
    const first = runs[0] === "done" && runs[1] === "done";
    round(1).textContent = first ? words.finished : words.inProgress;
    round(2).textContent = runs[2] === "done" ? words.finished : first ? words.inProgress : words.upNext;
  };

  // —— En cero ——
  // Son `set` y `call` dentro de la línea de tiempo (no cambios sueltos) para que GSAP los rehaga
  // en cada vuelta.
  tl.set([...Object.values(screens), ...Object.values(foots)], { autoAlpha: 0, y: 0 }, 0)
    .set(screens.task, { autoAlpha: 1 }, 0)
    .set(typed, { text: "" }, 0)
    .set(reviewItems, { autoAlpha: 0, y: 6 }, 0)
    // Ocultas hasta que se tracen (con un largo cualquiera: todavía no está medida).
    .set(reviewLine, { strokeDasharray: "0 9999" }, 0)
    .set(reviewHead, { autoAlpha: 0 }, 0)
    .set(foots.track, { autoAlpha: 1 }, 0)
    .set(bar, { scaleX: 0 }, 0)
    .call(
      () => {
        screens.task.classList.remove("has-text");
        clock.textContent = "0:00";
        show(["working", "working", "waiting"], 0, 0);
        usage.textContent = (usage.dataset.usage ?? "").replace("{u}", "0 tokens · $0.00");
        lines();
      },
      undefined,
      0,
    );

  // —— 1. La tarea ——
  const task = typed.dataset.text ?? "";
  tl.call(() => screens.task.classList.add("has-text"), undefined, 0.6)
    .to(typed, { text: { value: task }, duration: task.length * 0.028, ease: "none" }, 0.6);
  press(screens.task.querySelector("[data-press]")!, "+=0.4");

  // —— 2. Se arma el plan ——
  screen("task", "planning", "+=0.1");
  const clockState = { s: 0 };
  tl.fromTo(
    clockState,
    { s: 0 },
    { s: 48, duration: 2.6, ease: "none", onUpdate: () => (clock.textContent = `0:${String(Math.floor(clockState.s)).padStart(2, "0")}`) },
    "<",
  );

  // —— 3. El plan, por rondas ——
  screen("planning", "review", ">");
  // La línea se traza recién con las tarjetas en su lugar: DrawSVG mide el largo al empezar, y al
  // terminar suelta el trazo para que la línea siga a las tarjetas si cambia el ancho.
  tl.to(reviewItems, { autoAlpha: 1, y: 0, duration: 0.5, stagger: 0.08, ease: "expo.out" }, ">-0.2")
    .call(lines, undefined, ">-0.1")
    .fromTo(
      reviewLine,
      { drawSVG: "0%" },
      {
        drawSVG: "100%",
        duration: 0.6,
        immediateRender: false,
        ease: "power2.inOut",
        onComplete: () => gsap.set(reviewLine, { clearProps: "strokeDasharray,strokeDashoffset" }),
      },
      ">",
    )
    .to(reviewHead, { autoAlpha: 1, duration: 0.2 }, ">");
  press(review.querySelector("[data-press]")!, "+=1.6");

  // —— 4. Seguimiento ——
  screen("review", "track", "+=0.1");
  tl.addLabel("work", ">").call(lines, undefined, "work");
  const spend = { k: 0 };
  tl.to(
    spend,
    {
      k: 182,
      duration: 11,
      ease: "none",
      onUpdate: () => {
        const k = Math.round(spend.k);
        const u = `${k}k tokens · $${(k * 0.00231).toFixed(2)}`;
        usage.textContent = (usage.dataset.usage ?? "").replace("{u}", u);
      },
    },
    "work",
  );

  // Cada una que termina: pasa a revisión y sale el aviso; con «Revisar cambios» se abre y se aprueba.
  const turn = (i: number, at: number, inReview: string[], approved: string[], done: number) => {
    tl.call(() => show(inReview, selected, done - 1), undefined, `work+=${at}`);
    press(track.querySelector("[data-inspect]")!, `work+=${at + 0.9}`);
    tl.call(() => show(inReview, i, done - 1), undefined, `work+=${at + 1.1}`);
    press(panes[i].querySelector("[data-approve]")!, `work+=${at + 2}`);
    tl.call(() => show(approved, i, done), undefined, `work+=${at + 2.25}`)
      .to(bar, { scaleX: done / 3, duration: 0.4, ease: "power2.out" }, `work+=${at + 2.25}`);
  };
  // La documentación termina primero; después el endpoint, y con él arrancan los tests (ronda 2).
  turn(1, 1.6, ["working", "review", "waiting"], ["working", "done", "waiting"], 1);
  turn(0, 4.8, ["review", "done", "waiting"], ["done", "done", "working"], 2);
  turn(2, 8.6, ["done", "done", "review"], ["done", "done", "done"], 3);

  tl.to(foots.track, { autoAlpha: 0, duration: 0.18 }, "work+=11.1")
    .fromTo(foots.done, { autoAlpha: 0 }, { autoAlpha: 1, duration: 0.3 }, ">")
    .addLabel("settled", ">+0.2");

  return tl;
}
