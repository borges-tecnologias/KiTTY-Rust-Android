//! O que só existe na tela de toque: gaveta de sessões, fileira de teclas e o
//! gesto de voltar.

use super::widgets::H;
use crate::android::{self, In};
use crate::app::{App, Dialog, View};
use crate::i18n::{t, tf};
use crate::tab::State;
use crate::{icons, theme, win};
use egui::{pos2, vec2, Align2, Area, Color32, FontId, Id, Key, Order, Rect, Sense, Stroke, StrokeKind, Ui, WidgetInfo, Role};

impl App {
    /// O terminal é quem recebe o teclado agora?
    pub fn terminal_active(&self) -> bool {
        let Some(id) = self.active_id() else { return false };
        self.dialog.is_none() && !self.drawer && self.tabs.iter().any(|t| t.id == id && !t.needs_attention() && !t.show_log && !t.files.open)
    }

    /// Gesto de voltar. `true` pede a tecla Esc, que fecha os diálogos.
    pub fn back(&mut self, ctx: &egui::Context) -> bool {
        if self.menu_at.take().is_some() || egui::Popup::is_any_open(ctx) {
            egui::Popup::close_all(ctx);
            return false;
        }
        let id = self.active_id();
        if self.dialog.is_some() || id.and_then(|id| self.tab(id)).is_some_and(|t| t.needs_attention() || t.show_log || t.files.delete.is_some()) {
            return true;
        }
        if self.drawer {
            self.drawer = false;
        } else if self.fullscreen {
            self.toggle_fullscreen(ctx);
        } else if let Some(t) = id.and_then(|id| self.tab(id)).filter(|t| t.files.open) {
            t.files.open = false;
        } else if let View::Editor(e) = &mut self.view {
            if e.back() {
                self.view = View::Home;
            }
        } else if matches!(self.view, View::Home) {
            self.to_tray();
        } else {
            self.view = View::Home;
        }
        false
    }

    /// Depois de cada quadro: teclado virtual, barras do sistema e notificação.
    pub fn after_frame(&mut self, ctx: &egui::Context, out: &mut egui::FullOutput) {
        // Daqui para a frente quem manda no teclado é `KeyView`, e não o winit.
        let field = out.platform_output.ime.take().is_some();
        for c in std::mem::take(&mut out.platform_output.commands) {
            match c {
                egui::OutputCommand::CopyText(s) => self.copy(s),
                egui::OutputCommand::OpenUrl(u) => {
                    win::open(u.url);
                }
                _ => {}
            }
        }

        let shown = android::keyboard_visible();
        if self.keyboard.seen && !shown {
            // Durante a animação o sistema chega a dizer "oculto" por um instante.
            let gone = self.keyboard.gone.get_or_insert_with(std::time::Instant::now);
            if gone.elapsed().as_millis() > 350 {
                // A pessoa recolheu o teclado; volta com um toque.
                self.keyboard.seen = false;
                self.keyboard.terminal = false;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(400));
            }
        } else {
            self.keyboard.gone = None;
        }
        self.keyboard.seen |= shown;
        let want = !android::pip() && (field || (self.terminal_active() && self.keyboard.terminal && !self.locked));
        let again = want && !shown && ctx.input(|i| i.pointer.any_click());
        // O sistema às vezes abre o teclado por conta própria, ao voltar para o programa.
        let uninvited = shown && !want && self.keyboard.hidden.is_none_or(|h| h.elapsed().as_millis() > 500);
        if uninvited {
            self.keyboard.hidden = Some(std::time::Instant::now());
            ctx.request_repaint_after(std::time::Duration::from_millis(600));
        }
        if want != self.keyboard.on || again || uninvited {
            self.keyboard.on = want;
            self.keyboard.seen = false;
            android::show_keyboard(want);
        }

        let bars = (self.settings.theme == crate::config::Theme::Light, self.fullscreen);
        if self.bars != Some(bars) {
            self.bars = Some(bars);
            android::bars(bars.0, bars.1);
        }

        let open: Vec<String> = self.tabs.iter().filter(|t| !matches!(t.state, State::Ended(_)) || t.reconnect_at.is_some()).map(|t| t.label()).collect();
        if open != self.announced {
            let title = if open.len() == 1 { t("1 sessão aberta", "1 open session").to_string() } else { tf("{} sessões abertas", "{} open sessions", open.len()) };
            android::sessions(open.len(), &title, &open.join(", "));
            self.announced = open;
        }
    }
}

/// Teclado virtual: o que foi pedido e o que está na tela.
#[derive(Default)]
pub struct Keyboard {
    on: bool,
    seen: bool,
    hidden: Option<std::time::Instant>,
    gone: Option<std::time::Instant>,
    /// O terminal quer o teclado (a pessoa pode ter recolhido).
    pub terminal: bool,
}

/// Lista de sessões, deslizando da esquerda por cima da tela.
pub fn drawer(app: &mut App, ctx: &egui::Context) {
    let k = ctx.animate_bool_with_time(Id::unique("drawer"), app.drawer, 0.16);
    if k == 0.0 {
        return;
    }
    let c = theme::c();
    let full = ctx.viewport_rect();
    let safe = ctx.content_rect();
    let back = Area::new(Id::unique("drawer-back")).order(Order::Middle).fixed_pos(full.min).constrain(false).show(ctx, |ui| {
        let (r, resp) = ui.allocate_exact_size(full.size(), Sense::click());
        ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha((150.0 * k) as u8));
        resp
    });
    if back.inner.clicked() {
        app.drawer = false;
    }
    let w = (safe.width() * 0.86).min(360.0) + safe.left();
    let x = full.left() - w * (1.0 - k);
    Area::new(Id::unique("drawer-list")).order(Order::Foreground).fixed_pos(pos2(x, full.top())).constrain(false).show(ctx, |ui| {
        let r = Rect::from_min_size(pos2(x, full.top()), vec2(w, full.height()));
        ui.allocate_rect(r, Sense::hover());
        ui.painter().rect_filled(r, 0.0, c.side);
        ui.painter().vline(r.right(), r.y_range(), Stroke::new(1.0, c.line));
        let inner = Rect::from_min_max(pos2(x + safe.left() + 14.0, safe.top() + 14.0), pos2(r.right() - 14.0, safe.bottom() - 10.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)), |ui| super::sidebar::show(app, ui));
    });
    if matches!(app.dialog, Some(Dialog::DeleteSession(_))) || !app.actions.is_empty() {
        app.drawer = false;
    }
}

enum Send {
    Key(Key),
    Text(&'static str),
}

/// Teclas que o teclado virtual não tem, logo acima dele.
pub fn extras(app: &mut App, ui: &mut Ui) {
    egui::ScrollArea::horizontal().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            if cap(ui, icons::KEYBOARD, t("Mostrar ou esconder o teclado", "Show or hide the keyboard"), 40.0, 0).clicked() {
                app.keyboard.terminal = !android::keyboard_visible();
            }
            send(ui, "Esc", "Esc", Send::Key(Key::Escape));
            send(ui, "Tab", "Tab", Send::Key(Key::Tab));
            for (i, name) in ["Ctrl", "Alt"].into_iter().enumerate() {
                let r = cap(ui, name, name, 42.0, app.sticky[i]);
                if r.clicked() {
                    // Solta → próxima tecla → travada.
                    app.sticky[i] = (app.sticky[i] + 1) % 3;
                }
            }
            for (icon, tip, k) in [
                (icons::CARET_LEFT, t("Esquerda", "Left"), Key::ArrowLeft),
                (icons::CARET_DOWN, t("Baixo", "Down"), Key::ArrowDown),
                (icons::CARET_UP, t("Cima", "Up"), Key::ArrowUp),
                (icons::CARET_RIGHT, t("Direita", "Right"), Key::ArrowRight),
            ] {
                send(ui, icon, tip, Send::Key(k));
            }
            for s in ["/", "-", "|", "~", "*", "\\", "&", ">"] {
                send(ui, s, s, Send::Text(s));
            }
            for (name, k) in [("Home", Key::Home), ("End", Key::End), ("PgUp", Key::PageUp), ("PgDn", Key::PageDown), ("Ins", Key::Insert), ("Del", Key::Delete)] {
                send(ui, name, name, Send::Key(k));
            }
            const F: [(&str, Key); 12] = [
                ("F1", Key::F1), ("F2", Key::F2), ("F3", Key::F3), ("F4", Key::F4), ("F5", Key::F5), ("F6", Key::F6),
                ("F7", Key::F7), ("F8", Key::F8), ("F9", Key::F9), ("F10", Key::F10), ("F11", Key::F11), ("F12", Key::F12),
            ];
            for (name, k) in F {
                send(ui, name, name, Send::Key(k));
            }
        });
    });
}

/// Tecla que envia ao toque e repete enquanto estiver apertada.
fn send(ui: &mut Ui, label: &str, tip: &str, what: Send) {
    let r = cap(ui, label, tip, if label.len() > 3 && label.is_ascii() { 50.0 } else { 38.0 }, 0);
    let id = r.id.with("repeat");
    let now = ui.input(|i| i.time);
    let mut fire = r.clicked();
    if r.is_pointer_button_down_on() {
        let next = ui.data_mut(|d| *d.get_temp_mut_or(id, now + 0.4));
        if now >= next {
            fire = true;
            ui.data_mut(|d| d.insert_temp(id, now + 0.06));
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(30));
    } else {
        ui.data_mut(|d| d.remove::<f64>(id));
    }
    if fire {
        android::push(match what {
            Send::Key(k) => In::Key(k),
            Send::Text(s) => In::Text(s.into()),
        });
    }
}

/// `on`: 0 solta, 1 vale para a próxima tecla, 2 travada.
fn cap(ui: &mut Ui, label: &str, tip: &str, w: f32, on: u8) -> egui::Response {
    let c = theme::c();
    let (r, resp) = ui.allocate_exact_size(vec2(w, H - 6.0), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, on > 0, tip));
    let fill = if resp.is_pointer_button_down_on() || on > 0 { c.hover } else { c.raised };
    ui.painter().rect_filled(r, 8.0, fill);
    if on == 2 {
        ui.painter().rect_stroke(r, 8.0, Stroke::new(1.5, c.accent_text), StrokeKind::Inside);
    }
    let icon = !label.is_ascii();
    let font = if label.len() == 1 { FontId::monospace(16.0) } else { FontId::proportional(if icon { 18.0 } else { 13.5 }) };
    ui.painter().text(r.center(), Align2::CENTER_CENTER, label, font, if on > 0 { c.accent_text } else { c.text });
    resp
}
