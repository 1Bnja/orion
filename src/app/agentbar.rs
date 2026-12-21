//! La banda del agente: una franja arriba de cada panel de agente (y de la terminal de un repo
//! donde trabajan agentes), para que de un vistazo se vea qué panel es cuál. Las terminales
//! sueltas no la llevan: ahí no hay nada que distinguir.
//!
//! La división que importa es de dónde salió el panel. La **terminal padre** corre en la carpeta
//! del repo, con la banda en gris; un **worktree** corre en su propia rama, con la banda, la
//! barra del costado y el borde en el color de acento.
//!
//! Se lee de izquierda a derecha, en el mismo orden que su fila de la barra lateral: quién
//! trabaja, cómo va, dónde (la rama o la carpeta), con qué modelo y desde cuándo; debajo, lo que
//! se le pidió. Mientras el agente trabaja, un destello recorre ese texto (`chrome::shimmer`); en
//! cuanto te contesta, se queda quieto. Lo que muestra su terminal no se repite acá: está justo
//! debajo.

use super::chrome::{self, Icon, LOGO_SPACE, draw_icon_size, draw_logo, elapsed, label, medium};
use super::session::AgentStatus;
use crate::colors::{surface, theme};
use crate::i18n::{t, tf};
use crate::logo::Logo;
use eframe::egui::{self, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, pos2, vec2};
use std::time::Duration;

/// Una vuelta del destello.
const SWEEP: f32 = 1.6;
/// Cada cuánto se repinta mientras el destello corre. Repintar es rehacer la ventana entera
/// (todas las terminales visibles) y con agentes trabajando dura horas: 12 fps alcanzan para
/// un destello suave.
pub(super) const FRAME: Duration = Duration::from_millis(80);
/// Alto de la línea de arriba (quién, cómo, dónde) y de la de la tarea.
const HEAD: f32 = 26.0;
const TEXT: f32 = 18.0;
/// Aire arriba y abajo.
const PAD: f32 = 5.0;
/// Desde dónde empieza el contenido, desde el borde del panel.
const LEFT: f32 = 12.0;
/// Entre una pieza y la siguiente de la línea de arriba.
const GAP: f32 = 8.0;
/// Debajo de esto, la banda se come la terminal: mejor no dibujarla.
const MIN_PANE: f32 = 150.0;

/// De dónde salió el panel: la carpeta del repo o un worktree con su rama.
pub(super) enum Place {
    /// La terminal padre, con el nombre de su carpeta.
    Parent(String),
    /// Un worktree, con su rama (`orion/arreglar-test-1`).
    Worktree(String),
}

impl Place {
    /// El color que la identifica: el acento para un worktree, un gris para la terminal padre.
    fn color(&self) -> Color32 {
        match self {
            Place::Parent(_) => theme().muted(),
            Place::Worktree(_) => theme().accent(),
        }
    }

    fn icon(&self) -> Icon {
        match self {
            Place::Parent(_) => Icon::Folder,
            Place::Worktree(_) => Icon::GitBranch,
        }
    }

    fn text(&self) -> &str {
        match self {
            Place::Parent(folder) | Place::Worktree(folder) => folder,
        }
    }

    fn hint(&self) -> &'static str {
        match self {
            Place::Parent(_) => {
                t("La carpeta de siempre, no un worktree: lo que pase acá toca tu copia de trabajo")
            }
            Place::Worktree(_) => t("Un worktree aparte, en su propia rama: el repo no se toca"),
        }
    }
}

/// Qué está haciendo un agente que sigue abierto (`Tab::agent_activity`). Su comando corre
/// igual en los tres casos, así que las marcas de la shell no los separan: lo que los separa es
/// si su terminal sigue escribiendo y si en pantalla te está pidiendo algo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Activity {
    /// Sigue escribiendo: está pensando o trabajando.
    Working,
    /// Te pide algo: un permiso, un sí o no (`Session::asks_for_action`).
    Asking,
    /// Se calló sin pedirte nada: terminó de contestar.
    Answered,
}

/// Lo que dice la banda de un panel.
pub(super) struct Band {
    pub(super) place: Place,
    /// Quién trabaja ahí (el agente, o el modelo en las pestañas de un plan); None en una terminal.
    pub(super) agent: Option<String>,
    pub(super) logo: Option<Logo>,
    /// El modelo con que corre, ya en limpio ("Opus 5.5"), si no es ya el nombre de arriba.
    pub(super) model: Option<String>,
    /// Lo que se le pidió (el título de su subtarea, o el que puso el agente).
    pub(super) summary: Option<String>,
    /// Cómo va su agente (`Tab::shown_status`); None en una terminal o en otro panel de la
    /// misma pestaña.
    pub(super) status: Option<AgentStatus>,
    /// Qué está haciendo, si sigue abierto.
    pub(super) activity: Option<Activity>,
    /// Desde cuándo trabaja.
    pub(super) since: Option<Duration>,
    /// Si corresponde a una subtarea del orquestador en `Run::Working`: muestra «Terminar».
    pub(super) can_finish: bool,
}

impl Band {
    /// Mientras trabaja de verdad: es lo que mueve el destello y pide repintar. Un agente que
    /// ya contestó deja el texto quieto, que es la señal de que te toca a ti.
    fn working(&self) -> bool {
        self.activity == Some(Activity::Working)
    }

    /// Lo que ocupa la banda. Cero si el panel es muy chico.
    /// No depende de si el agente piensa o espera: si la banda cambiara de alto con eso, la
    /// terminal cambiaría de tamaño, el programa se redibujaría, y esa salida lo haría parecer
    /// ocupado otra vez.
    pub(super) fn height(&self, pane: f32) -> f32 {
        if pane < MIN_PANE {
            return 0.0;
        }
        let task = if self.summary.is_some() { TEXT } else { 0.0 };
        HEAD + task + PAD * 2.0
    }
}

/// La altura de la primera línea de la banda que ocupa `rect`: ahí va la × del panel.
pub(super) fn first_line_y(rect: Rect) -> f32 {
    rect.min.y + PAD + HEAD / 2.0
}

/// Cómo va un agente, en dos palabras y con su color; lo usan la banda y la barra lateral.
/// «Te espera» es solo cuando te pide algo: si contestó y no necesita nada, «Terminó», igual
/// que cuando se cierra.
/// El color de un agente que trabaja: el morado (magenta) de la paleta del tema. No el acento,
/// que en los temas monocromos es el color del texto y no se distinguiría de un nombre.
pub(super) fn working_color() -> Color32 {
    theme().ansi[5]
}

pub(super) fn status_label(status: AgentStatus, activity: Option<Activity>) -> (String, Color32) {
    match (status, activity) {
        (_, Some(Activity::Working)) => (t("Trabajando").into(), working_color()),
        (_, Some(Activity::Asking)) => (t("Te espera").into(), theme().ansi[3]),
        (_, Some(Activity::Answered)) => (t("Terminó").into(), theme().ansi[2]),
        (AgentStatus::Done(Some(code)), None) if code != 0 => (
            tf("Falló (código {codigo})", &[("codigo", &code.to_string())]),
            theme().ansi[1],
        ),
        (AgentStatus::Done(_), None) => (t("Terminó").into(), theme().ansi[2]),
        // Abierto pero sin su panel a mano (no debería pasar): no se inventa más.
        (AgentStatus::Starting | AgentStatus::Running, None) => {
            (t("En marcha").into(), theme().muted())
        }
    }
}

/// Lo que mide una etiqueta (con o sin ícono), para saber si entra antes de dibujarla.
fn chip_width(ui: &egui::Ui, icon: bool, text: &str) -> f32 {
    let galley = (ui.painter()).layout_no_wrap(text.to_string(), medium(11.0), theme().fg);
    galley.size().x + if icon { 16.0 } else { 0.0 } + 14.0
}

/// Una etiqueta con su ícono (el estado, la rama, el modelo), de `at` hacia la derecha.
/// Devuelve su ancho.
fn chip(ui: &egui::Ui, at: Pos2, icon: Option<Icon>, text: &str, color: Color32) -> f32 {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), medium(11.0), color);
    let width = chip_width(ui, icon.is_some(), text);
    let rect = Rect::from_min_size(pos2(at.x, at.y - 10.0), vec2(width, 20.0));
    ui.painter()
        .rect_filled(rect, 6.0, color.gamma_multiply(0.14));
    let mut x = rect.min.x + 7.0;
    if let Some(icon) = icon {
        draw_icon_size(ui, icon, pos2(x + 6.0, at.y), color, 12.0);
        x += 16.0;
    }
    let pos = pos2(x, at.y - galley.size().y / 2.0);
    ui.painter().galley(pos, galley, color);
    width
}

/// Dibuja la banda en `rect` (la franja de arriba del panel, ya descontada de la terminal).
/// `radius` es el redondeo del panel: la banda redondea sus esquinas de arriba igual.
/// `pane` es el id del panel, para que cada banda tenga el suyo en egui. `reserve` es lo que
/// queda libre a la derecha (para la × de cerrar el panel).
/// Devuelve `true` si se hizo clic en el botón «Terminar» de la subtarea.
pub(super) fn draw(
    ui: &egui::Ui,
    rect: Rect,
    band: &Band,
    radius: f32,
    pane: u64,
    reserve: f32,
) -> bool {
    let edge = band.place.color();
    let painter = ui.painter();
    let corner = CornerRadius {
        nw: radius as u8,
        ne: radius as u8,
        sw: 0,
        se: 0,
    };
    // La terminal redondea sus cuatro esquinas: debajo de la banda, las dos de arriba dejarían
    // un hueco por donde se vería la ventana. Se tapan con su mismo fondo.
    let notch = Rect::from_min_max(
        pos2(rect.min.x, rect.max.y),
        pos2(rect.max.x, rect.max.y + radius),
    );
    painter.rect_filled(notch, 0.0, surface(theme().bg));
    // La franja, un escalón sobre la terminal y teñida con el color del lugar.
    let fill = surface(theme().bg.lerp_to_gamma(edge, 0.1));
    painter.rect_filled(rect, corner, fill);
    // Sin barra de color al costado: con la terminal del repo (gris) se veía como un recuadro
    // suelto en la esquina de cada panel. El tinte de la franja, el ícono de carpeta o rama y
    // el borde del panel (acento en un worktree) ya dicen de dónde es. Solo la línea de abajo.
    painter.hline(rect.x_range(), rect.max.y, Stroke::new(1.0, theme().line()));

    // Arriba, de izquierda a derecha y en este orden: quién, cómo va, dónde, con qué modelo y
    // desde cuándo. Lo que no entra se cae por la derecha, empezando por lo menos importante.
    let mid = first_line_y(rect);
    let mut end = rect.max.x - 10.0 - reserve;
    let finish_btn = band
        .can_finish
        .then(|| {
            let font = medium(11.5);
            let text = t("Terminar");
            let galley = ui
                .painter()
                .layout_no_wrap(text.to_string(), font.clone(), theme().fg);
            let width = galley.size().x + 30.0;
            Rect::from_min_size(pos2(end - width, mid - 10.0), vec2(width, 20.0))
        })
        .filter(|r| r.min.x > rect.min.x + LEFT + 40.0);
    if let Some(btn_rect) = finish_btn {
        end = btn_rect.min.x - GAP;
    }
    let mut x = rect.min.x + LEFT;
    if let Some(logo) = band.logo {
        draw_logo(ui, logo, pos2(x, mid), edge);
        x += LOGO_SPACE;
    }
    let name = band.agent.as_deref().unwrap_or(t("Terminal"));
    let line = Rect::from_x_y_ranges(x..=end, mid - 10.0..=mid + 10.0);
    x += label(painter, line, name, medium(13.0), theme().fg) + GAP;

    let status = band.status.map(|s| status_label(s, band.activity));
    let mut chips: Vec<(Option<Icon>, &str, Color32)> = Vec::new();
    if let Some((text, color)) = &status {
        chips.push((None, text, *color));
    }
    chips.push((Some(band.place.icon()), band.place.text(), edge));
    if let Some(model) = &band.model {
        chips.push((None, model, theme().muted()));
    }
    for (icon, text, color) in chips {
        if x + chip_width(ui, icon.is_some(), text) > end {
            break;
        }
        x += chip(ui, pos2(x, mid), icon, text, color) + GAP;
    }
    if let Some(since) = band.since {
        let font = FontId::proportional(11.0);
        let line = Rect::from_x_y_ranges(x..=end, mid - 9.0..=mid + 9.0);
        label(painter, line, elapsed(since), font, theme().muted());
    }

    // Debajo, lo que se le pidió. El destello lo recorre mientras trabaja.
    if let Some(summary) = &band.summary {
        let y = rect.min.y + PAD + HEAD;
        let at = Rect::from_x_y_ranges(rect.min.x + LEFT..=end, y..=y + TEXT);
        let font = FontId::proportional(12.5);
        if band.working() {
            let phase = chrome::sweep(ui.input(|i| i.time), SWEEP);
            let (color, glow) = (theme().secondary(), theme().fg);
            chrome::shimmer(painter, at, summary, font, color, glow, phase);
        } else {
            label(painter, at, summary, font, theme().secondary());
        }
    }
    if band.working() {
        ui.ctx().request_repaint_after(FRAME);
    }
    ui.interact(
        rect,
        ui.scope_id().with(("banda", pane)),
        egui::Sense::hover(),
    )
    .on_hover_text(format!("{}\n{}", band.place.hint(), band.place.text()));
    if let Some(btn_rect) = finish_btn {
        let id = ui.scope_id().with(("terminar-subtarea", pane));
        let response = ui.interact(btn_rect, id, egui::Sense::click());
        let hovered = response.hovered();
        let fill = if hovered {
            theme().hover()
        } else {
            theme().fg.gamma_multiply(0.06)
        };
        let color = if hovered {
            theme().fg
        } else {
            theme().secondary()
        };
        ui.painter().rect_filled(btn_rect, 6.0, fill);
        draw_icon_size(
            ui,
            Icon::Check,
            pos2(btn_rect.min.x + 12.0, mid),
            color,
            12.0,
        );
        let galley = ui
            .painter()
            .layout_no_wrap(t("Terminar").to_string(), medium(11.5), color);
        let text_pos = pos2(btn_rect.min.x + 22.0, mid - galley.size().y / 2.0);
        ui.painter().galley(text_pos, galley, color);
        let tip = t(
            "Úsalo si Orion no detectó que el agente cerró (cmd, WSL). Se comprueban sus commits.",
        );
        return response.on_hover_text(tip).clicked();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn band(status: Option<AgentStatus>, summary: Option<&str>) -> Band {
        let live = matches!(status, Some(AgentStatus::Starting | AgentStatus::Running));
        Band {
            activity: live.then_some(Activity::Working),
            place: Place::Worktree("orion/arreglar-test-1".into()),
            agent: Some("Claude Code".into()),
            logo: None,
            model: Some("Opus 5.5".into()),
            summary: summary.map(str::to_string),
            status,
            since: None,
            can_finish: false,
        }
    }

    #[test]
    fn the_band_has_a_line_for_the_task_only_if_there_is_one() {
        let alone = band(None, None).height(400.0);
        let with_task = band(None, Some("Arreglar el test")).height(400.0);
        assert!(alone < with_task);
        // En un panel muy bajo no hay banda: la terminal es lo que importa.
        assert_eq!(band(None, Some("x")).height(80.0), 0.0);
    }

    #[test]
    fn what_it_is_doing_does_not_change_its_height() {
        // Si cambiara, la terminal cambiaría de tamaño y el agente se redibujaría solo.
        let mut band = band(Some(AgentStatus::Running), Some("Arreglar"));
        let working = band.height(400.0);
        for activity in [Activity::Asking, Activity::Answered] {
            band.activity = Some(activity);
            assert_eq!(band.height(400.0), working);
        }
    }

    #[test]
    fn the_shimmer_stops_once_it_is_not_working() {
        let mut band = band(Some(AgentStatus::Running), Some("Arreglar"));
        assert!(band.working());
        for activity in [Activity::Asking, Activity::Answered] {
            band.activity = Some(activity);
            assert!(!band.working(), "sin destello: ya no está trabajando");
        }
    }

    /// La banda de verdad, dibujada: dice quién trabaja, cómo va, en qué rama, con qué modelo
    /// y en qué.
    #[test]
    fn the_band_paints_who_works_where_and_on_what() {
        let mut band = band(
            Some(AgentStatus::Running),
            Some("Arreglar el test que falla"),
        );
        band.since = Some(Duration::from_secs(90));
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(900.0, band.height(400.0)));
        let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
            draw(ui, rect, &band, 10.0, 1, 0.0);
        });
        output.textures_delta.clear(); // sin ventana no hay dónde subir las letras
        let texts: Vec<(String, f32)> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some((text.galley.text().to_string(), text.pos.x)),
                _ => None,
            })
            .collect();
        let x = |expected: &str| {
            let found = texts.iter().find(|(text, _)| text == expected);
            found
                .unwrap_or_else(|| panic!("falta «{expected}» en {texts:?}"))
                .1
        };
        // Todo en ese orden, de izquierda a derecha: el estado al lado del nombre, no perdido
        // en la otra punta de la banda.
        let order = [
            "Claude Code",
            "Trabajando",
            "orion/arreglar-test-1",
            "Opus 5.5",
            "1 min",
        ];
        let xs: Vec<f32> = order.iter().map(|text| x(text)).collect();
        assert!(xs.windows(2).all(|w| w[0] < w[1]), "{order:?} en {xs:?}");
        assert!(xs[1] < 300.0, "el estado va cerca del nombre: {}", xs[1]);
        x("Arreglar el test que falla");
    }

    #[test]
    fn the_status_says_how_it_went() {
        let label = |status, activity| status_label(status, activity).0;
        let running = AgentStatus::Running;
        assert_eq!(label(running, Some(Activity::Working)), "Trabajando");
        // «Te espera» solo si te pide algo; si contestó y no necesita nada, terminó.
        assert_eq!(label(running, Some(Activity::Asking)), "Te espera");
        assert_eq!(label(running, Some(Activity::Answered)), "Terminó");
        assert_eq!(label(AgentStatus::Done(Some(0)), None), "Terminó");
        assert_eq!(label(AgentStatus::Done(Some(2)), None), "Falló (código 2)");
    }

    #[test]
    fn finish_button_appears_on_the_right_and_respects_reserve() {
        let mut band = band(Some(AgentStatus::Running), Some("Arreglar"));
        band.can_finish = true;
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(900.0, band.height(400.0)));
        let reserve = 50.0;
        let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
            assert!(!draw(ui, rect, &band, 10.0, 1, reserve));
        });
        output.textures_delta.clear();
        let finish_x = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "Terminar" => {
                    Some(text.pos.x + text.galley.size().x)
                }
                _ => None,
            })
            .next()
            .expect("falta el botón «Terminar»");
        assert!(
            finish_x <= rect.max.x - 10.0 - reserve,
            "el botón ({finish_x}) invadió el espacio reservado"
        );
    }
}
