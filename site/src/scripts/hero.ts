// La animación del inicio, con GSAP. Un solo momento orquestado: aparece el logo, el título entra
// por líneas, después el resto, y abajo se abre el orquestador y recorre el flujo real de Orion:
// se escribe la tarea, Claude Code arma el plan, se revisa por rondas, se lanzan los agentes, cada
// uno pasa por «Por revisar», se aprueba y, al final, se integra. Corre una sola vez, cuando el
// orquestador entra en pantalla, y queda en el plan terminado.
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
    orc.querySelectorAll("[data-mod]").forEach((k) => (k.textContent = "Ctrl Enter"));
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

/// Las líneas del grafo de dependencias, como `path` en view.rs: salen del borde izquierdo del
/// círculo de una tarjeta, bajan por el carril (a 6 px del borde, el centro del primero) con las
/// esquinas curvas y entran al círculo de la otra. Devuelve la función que las vuelve a trazar.
function graphLines(orc: HTMLElement) {
  const draw = () => {
    orc.querySelectorAll<HTMLElement>("[data-graph]").forEach((graph) => {
      const box = graph.getBoundingClientRect();
      graph.querySelectorAll<SVGPathElement>("path[data-edge]").forEach((path) => {
        const [from, to] = (path.dataset.edge ?? "").split("-");
        const node = (i: string) => graph.querySelector(`[data-i="${i}"] [data-node]`)?.getBoundingClientRect();
        const a = node(from);
        const b = node(to);
        if (!a || !b) return;
        const ay = a.top + a.height / 2 - box.top;
        const by = b.top + b.height / 2 - box.top;
        const ax = a.left - box.left;
        const bx = b.left - box.left;
        const x = 6;
        const r = Math.min(7, Math.abs(by - ay) / 2);
        path.setAttribute(
          "d",
          `M ${ax} ${ay} H ${x + r} Q ${x} ${ay} ${x} ${ay + r} V ${by - r} Q ${x} ${by} ${x + r} ${by} H ${bx}`,
        );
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
  const steps = q(".orc-step");
  const fills = q(".orc-step-fill");
  const typed = one("[data-typed]");
  const clock = one("[data-clock]");
  const review = one('[data-screen="review"]');
  const track = one('[data-screen="track"]');
  const reviewItems = gsap.utils.toArray<HTMLElement>(review.querySelectorAll(".orc-section, .orc-card"));
  const reviewEdge = review.querySelector<SVGPathElement>("path")!;
  const trackEdge = track.querySelector<SVGPathElement>("path")!;
  const cards = gsap.utils.toArray<HTMLElement>(track.querySelectorAll(".orc-card"));
  const progress = one("[data-progress]");
  const bar = one("[data-bar]");
  const usage = one("[data-usage]");
  const next = one("[data-next]");
  const round = (n: number) => track.querySelector<HTMLElement>(`[data-round="${n}"] em`)!;
  // Lo que dice cada ronda al lado de su título («en curso», «a continuación», «terminada»).
  const words = {
    inProgress: track.dataset.inProgress ?? "",
    upNext: track.dataset.upNext ?? "",
    finished: track.dataset.finished ?? "",
  };

  const body = one(".orc-body");

  // El alto fijo del cuerpo: el mayor que alcanzan el plan, la planificación y el seguimiento en
  // cada uno de sus estados (la tarjeta que está «Por revisar» es la que más ocupa). Se mide
  // cambiando los estados un momento, sin pintar, y se vuelve a medir si cambia el ancho.
  const states = [
    ["working", "working", "waiting"],
    ["working", "review", "waiting"],
    ["review", "done", "waiting"],
    ["done", "done", "review"],
    ["done", "done", "done"],
  ];
  const fit = () => {
    const before = cards.map((c) => c.dataset.run ?? "");
    const heights = states.map((st) => {
      st.forEach((run, i) => (cards[i].dataset.run = run));
      return track.scrollHeight;
    });
    before.forEach((run, i) => (cards[i].dataset.run = run));
    body.style.height = `${Math.max(...heights, screens.review.scrollHeight, screens.planning.scrollHeight)}px`;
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

  // Cambiar de paso: el cuerpo y el pie del anterior se van y entran los del nuevo.
  const screen = (from: string, to: string, footFrom: string, footTo: string, at: gsap.Position) => {
    tl.to([screens[from], foots[footFrom]], { autoAlpha: 0, duration: 0.18, ease: "power1.in" }, at)
      .fromTo(screens[to], { autoAlpha: 0, y: 8 }, { autoAlpha: 1, y: 0, duration: 0.45, ease: "expo.out" }, ">")
      .fromTo(foots[footTo], { autoAlpha: 0 }, { autoAlpha: 1, duration: 0.3 }, "<");
  };
  // El paso actual del indicador: como en `stepper`, se llena la barra de cada paso hasta el actual.
  const stepper = (current: number, at: gsap.Position) => {
    tl.call(() => setStepper(current), undefined, at).to(
      fills,
      { scaleX: (i: number) => (i <= current ? 1 : 0), duration: 0.5, ease: "power2.inOut" },
      at,
    );
  };
  const setStepper = (current: number) =>
    steps.forEach((s, i) => {
      s.classList.toggle("is-done", i < current);
      s.classList.toggle("is-current", i === current);
    });
  const press = (el: Element, at: gsap.Position) =>
    tl.to(el, { scale: 0.95, duration: 0.09, yoyo: true, repeat: 1, ease: "power2.inOut" }, at);

  // Un cambio de estado de una tarjeta. Al pasar a «Por revisar» se abre con sus commits y botones
  // y al aprobarla se cierra: se anima su alto, las de abajo se corren solas dentro del cuerpo (que
  // no cambia de alto) y la línea del grafo las sigue.
  const setRun = (states: (string | null)[]) =>
    states.forEach((s, i) => {
      const card = cards[i];
      if (!s || card.dataset.run === s) return;
      const from = card.offsetHeight;
      card.dataset.run = s;
      const to = card.offsetHeight;
      gsap.fromTo(
        card,
        { height: from },
        {
          height: to,
          duration: 0.5,
          ease: "expo.out",
          clearProps: "height",
          onUpdate: lines,
          onComplete: lines,
        },
      );
    });
  const edge = (style: "moving" | "review" | "solid") => {
    trackEdge.classList.toggle("moving", style === "moving");
    trackEdge.classList.toggle("solid", style === "solid");
    trackEdge.style.stroke = style === "review" ? "var(--o-yellow)" : "";
  };
  const setProgress = (n: number) => (progress.textContent = (progress.dataset.progress ?? "").replace("{n}", String(n)));

  // —— En cero ——
  // Son `set` y `call` dentro de la línea de tiempo (no cambios sueltos) para que GSAP los rehaga
  // en cada vuelta.
  tl.set([...Object.values(screens), ...Object.values(foots)], { autoAlpha: 0, y: 0 }, 0)
    .set([screens.task, foots.task], { autoAlpha: 1 }, 0)
    .set(typed, { text: "" }, 0)
    .set(fills, { scaleX: (i: number) => (i === 0 ? 1 : 0) }, 0)
    .set(reviewItems, { autoAlpha: 0, y: 6 }, 0)
    // Oculta hasta que se trace (con un largo cualquiera: todavía no está medida).
    .set(reviewEdge, { strokeDasharray: "0 9999" }, 0)
    .set(bar, { scaleX: 0 }, 0)
    .set(next, { autoAlpha: 1 }, 0)
    .call(
      () => {
        setStepper(0);
        clock.textContent = "0:00";
        gsap.set(cards, { clearProps: "height" });
        cards.forEach((c, i) => (c.dataset.run = i < 2 ? "working" : "waiting"));
        cards[2].dataset.dep = "working";
        edge("moving");
        setProgress(0);
        usage.textContent = (usage.dataset.usage ?? "").replace("{u}", "0 tokens · $0.00");
        round(1).textContent = words.inProgress;
        round(2).textContent = words.upNext;
        lines();
      },
      undefined,
      0,
    );

  // —— 1. La tarea ——
  const task = typed.dataset.text ?? "";
  tl.to(typed, { text: { value: task }, duration: task.length * 0.028, ease: "none" }, 0.6);
  press(foots.task.querySelector("[data-press]")!, "+=0.4");

  // —— 2. Claude Code arma el plan ——
  screen("task", "planning", "task", "planning", "+=0.1");
  const clockState = { s: 0 };
  tl.fromTo(
    clockState,
    { s: 0 },
    { s: 48, duration: 2.6, ease: "none", onUpdate: () => (clock.textContent = `0:${String(Math.floor(clockState.s)).padStart(2, "0")}`) },
    "<",
  );

  // —— 3. El plan, por rondas ——
  screen("planning", "review", "planning", "review", ">");
  stepper(1, "<");
  // La línea se traza recién con las tarjetas en su lugar: DrawSVG mide el largo al empezar, y al
  // terminar suelta el trazo para que la línea siga a las tarjetas si cambia el ancho.
  tl.to(reviewItems, { autoAlpha: 1, y: 0, duration: 0.5, stagger: 0.08, ease: "expo.out" }, ">-0.2")
    .call(lines, undefined, ">-0.1")
    .fromTo(
      reviewEdge,
      { drawSVG: "0%" },
      {
        drawSVG: "100%",
        duration: 0.6,
        immediateRender: false,
        ease: "power2.inOut",
        onComplete: () => gsap.set(reviewEdge, { clearProps: "strokeDasharray,strokeDashoffset" }),
      },
      ">",
    );
  press(foots.review.querySelector("[data-press]")!, "+=1.6");

  // —— 4. Seguimiento ——
  screen("review", "track", "review", "track", "+=0.1");
  stepper(2, "<");
  tl.addLabel("work", ">");
  const spend = { k: 0 };
  tl.to(
    spend,
    {
      k: 182,
      duration: 9,
      ease: "none",
      onUpdate: () => {
        const k = Math.round(spend.k);
        const u = `${k}k tokens · $${(k * 0.00231).toFixed(2)}`;
        usage.textContent = (usage.dataset.usage ?? "").replace("{u}", u);
      },
    },
    "work",
  );

  // La documentación termina primero: pasa a revisión, se aprueba.
  tl.call(() => setRun([null, "review"]), undefined, "work+=1.8");
  press(cards[1].querySelector("[data-approve]")!, "work+=3");
  tl.call(() => setRun([null, "done"]), undefined, "work+=3.25")
    .call(() => setProgress(1), undefined, "work+=3.25")
    .to(bar, { scaleX: 1 / 3, duration: 0.4, ease: "power2.out" }, "work+=3.25");

  // El endpoint: al pasar a revisión, la línea hacia los tests deja de moverse.
  tl.call(() => (setRun(["review"]), edge("review"), (cards[2].dataset.dep = "review")), undefined, "work+=4");
  press(cards[0].querySelector("[data-approve]")!, "work+=5.2");
  tl.call(
    () => {
      setRun(["done", null, "working"]);
      edge("solid");
      setProgress(2);
      round(1).textContent = words.finished;
      round(2).textContent = words.inProgress;
    },
    undefined,
    "work+=5.45",
  )
    .to(bar, { scaleX: 2 / 3, duration: 0.4, ease: "power2.out" }, "work+=5.45")
    .to(next, { autoAlpha: 0, duration: 0.3 }, "work+=5.45");

  // Los tests, en la ronda 2.
  tl.call(() => setRun([null, null, "review"]), undefined, "work+=7.6");
  press(cards[2].querySelector("[data-approve]")!, "work+=8.8");
  tl.call(
    () => {
      setRun([null, null, "done"]);
      setProgress(3);
      round(2).textContent = words.finished;
    },
    undefined,
    "work+=9.05",
  )
    .to(bar, { scaleX: 1, duration: 0.4, ease: "power2.out" }, "work+=9.05")
    .to(foots.track, { autoAlpha: 0, duration: 0.18 }, "work+=9.3")
    .fromTo(foots.done, { autoAlpha: 0 }, { autoAlpha: 1, duration: 0.3 }, ">")
    .addLabel("settled", ">+0.2");

  return tl;
}
