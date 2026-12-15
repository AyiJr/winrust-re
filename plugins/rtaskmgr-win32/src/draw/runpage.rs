//! The "Run new task" dialog over the dimmed page, as TaskManager.html draws it (`.dlg`, `.runf`, `.runh`).
use super::*;
use crate::run::Look;
use winrust_common::style;
use winrust_ui::widgets::look::{MENU_SOLID, ON_ACCENT};

/// The mockup's width; a language whose buttons need more gets more.
const W: f32 = 560.0;
const H: f32 = 221.0;
const PAD: f32 = 20.0;
const ROW: f32 = 32.0;

const K_APP: &str = "M5 7l5 5-5 5M12.5 17H19";
const K_DIR: &str = "M3.5 7.5V18h17V9h-9l-2-2h-6z";
const K_WEB: &str = "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM3 12h18M12 3c3 3.2 3 14.8 0 18M12 3c-3 3.2-3 14.8 0 18";
const K_DOC: &str = "M7 3h7l4 4v14H7zM14 3v4h4";
const K_WARN: &str = "M12 8v5M12 16.5h.01M10.3 3.9L2.5 17.5a2 2 0 0 0 1.7 3h15.6a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z";
const K_SHIELD: &str = "M12 3l7 3v5.5c0 4.2-2.9 7.6-7 9-4.1-1.4-7-4.8-7-9V6z";

fn icon_of(l: Option<&Look>) -> &'static str {
    match l {
        Some(Look::Dir) => K_DIR,
        Some(Look::Web(_)) => K_WEB,
        Some(Look::Doc) => K_DOC,
        _ => K_APP,
    }
}

/// What the line under the field says the typed line will do.
fn promise(l: &Look) -> String {
    match l {
        Look::App(n) if n.is_empty() => String::new(),
        Look::App(n) => tf!("Запустит: {n}", "Starts {n}", ja: "{n} を起動します", pt: "Inicia {n}", zh: "将启动 {n}"),
        Look::Dir => t!("Откроет папку в файловом менеджере", "Opens the folder in File manager", ja: "フォルダーをファイル マネージャーで開きます", pt: "Abre a pasta no Gerenciador de arquivos", zh: "将在文件管理器中打开文件夹").to_string(),
        Look::Web(n) if n.is_empty() => t!("Откроется в браузере", "Opens in the browser", ja: "ブラウザーで開きます", pt: "Abre no navegador", zh: "将在浏览器中打开").to_string(),
        Look::Web(n) => tf!("Откроется в {n}", "Opens in {n}", ja: "{n} で開きます", pt: "Abre no {n}", zh: "将在 {n} 中打开"),
        Look::Doc => t!("Откроется в приложении по умолчанию", "Opens with the default app", ja: "既定のアプリで開きます", pt: "Abre com o app padrão", zh: "将用默认应用打开").to_string(),
    }
}

/// The word at the right of a history row.
fn note(l: Option<&Look>) -> &str {
    match l {
        Some(Look::App(n)) => n,
        Some(Look::Dir) => t!("Папка", "Folder", ja: "フォルダー", pt: "Pasta", zh: "文件夹"),
        Some(Look::Web(_)) => t!("Сайт", "Web", ja: "Web", pt: "Web", zh: "网页"),
        Some(Look::Doc) => t!("Документ", "Document", ja: "ドキュメント", pt: "Documento", zh: "文档"),
        None => "",
    }
}

/// The plate of the dialog and of its list: `--menu` with the two hairlines and the shadow of the mockup.
fn plate(c: &mut Canvas<'_>, r: Rect, radius: f32, dy: f32, blur: f32, shade: f32) {
    c.outside(r, radius, |c| c.shadow(r, radius, dy, blur, Rgba::css(0, 0, 0, shade)));
    c.fill(r, radius, MENU_SOLID);
    c.ring(r.inset(-1.0), radius + 1.0, 1.0, Rgba::css(0, 0, 0, if style::light() { 0.18 } else { 0.6 }));
    c.ring(r, radius, 1.0, ink(0.09));
}

/// A `.btn.ghost` with nothing on it yet: the plate under the pointer and the focus ring.
fn bare(c: &mut Canvas<'_>, f: &mut Frame<'_>, id: Id, r: Rect, radius: f32, rest: f32) -> Hot {
    let hot = f.focusable(id, r);
    f.hand();
    c.fill(r, radius, ink(rest).mix(ink(0.1), hot.hover));
    if hot.focus {
        c.ring(r.inset(-3.0), radius + 3.0, 2.0, focus_ring().fade(0.9));
    }
    hot
}

/// A key cap (`.runk`) at `x`, centred on `cy`; where what follows it begins.
fn cap(c: &mut Canvas<'_>, x: f32, cy: f32, key: &str) -> f32 {
    let cell = c.mono_cell(11.0, 1.0);
    let r = Rect::new(x, cy - 10.0, 12.0 + cell.0 * key.len() as f32, 20.0);
    c.fill(r, 5.0, ink(0.08));
    c.ring(r, 5.0, 1.0, ink(0.08));
    c.mono_text(key, r.x + 6.0, cy - cell.1 / 2.0, cell, 11.0, false, false, T2);
    r.x + r.w + 6.0
}

impl Tm {
    pub(super) fn draw_run(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, w: f32, h: f32) {
        let open = self.run.as_ref().is_some_and(|r| !r.out);
        // named in every frame, so that an opening glides from nothing
        let t = f.tween(ID_RUN, 2, f32::from(open), if open { 220 } else { 160 }, LINEAR);
        let Some(mut r) = self.run.take() else { return };
        if !open && t <= 0.0 {
            return; // it has faded: gone
        }
        let (k, scale) = if open { (SPRING.ease(t), 0.95 + 0.05 * SPRING.ease(t)) } else { (1.0 - EASE.ease(1.0 - t), 1.0 - 0.03 * EASE.ease(1.0 - t)) };
        let all = Rect::new(0.0, 0.0, w, h);
        f.item(ID_RUN, all); // takes every click beside the dialog
        c.fill(all, 0.0, Rgba::css(0, 0, 0, 0.45 * EASE.ease(t)));

        let (admin_l, browse_l, cancel_l, ok_l) = (
            t!("От имени администратора", "Run as administrator", ja: "管理者として実行", pt: "Executar como administrador", zh: "以管理员身份运行"),
            t!("Обзор…", "Browse…", ja: "参照…", pt: "Procurar…", zh: "浏览…"),
            t!("Отмена", "Cancel", ja: "キャンセル", pt: "Cancelar", zh: "取消"),
            t!("Запустить", "Run", ja: "実行", pt: "Executar", zh: "运行"),
        );
        let ok_f = Font::new(13.0, 600);
        let admin_w = 8.0 + 18.0 + 8.0 + 14.0 + 8.0 + c.measure(admin_l, F13).ceil() + 12.0;
        let (browse_w, cancel_w, ok_w) = (28.0 + c.measure(browse_l, F13M).ceil(), 28.0 + c.measure(cancel_l, F13M).ceil(), (32.0 + c.measure(ok_l, ok_f).ceil()).max(72.0));
        let dw = W.max(2.0 * PAD - 8.0 + admin_w + browse_w + cancel_w + ok_w + 4.0 * 8.0).min(w - 32.0);
        let p = Rect::new(((w - dw) / 2.0).round(), ((h - H) / 2.0).round(), dw, H);
        let (x, right) = (p.x + PAD, p.x + p.w - PAD);
        let rows = self.run_rows(&r);
        let ready = !r.line().is_empty() && r.busy.is_none();

        c.faded(k, |c| {
            c.transformed(p.cx(), p.cy(), scale, 0.0, 0.0, |c| {
                f.item(ID_RUN_PLATE, p);
                plate(c, p, 18.0, 30.0, 80.0, 0.5);
                // the title, what can be typed, the cross
                let b = Rect::new(right - 30.0, p.y + PAD, 30.0, 30.0);
                c.text(t!("Запустить новую задачу", "Run new task", ja: "新しいタスクの実行", pt: "Executar nova tarefa", zh: "运行新任务"), Rect::new(x, p.y + PAD, b.x - x - 12.0, 19.0), Font::new(16.0, 600).tracking(-0.01), T1, Align::Start);
                c.text_fit(t!("Программа, папка, документ или веб-адрес", "Program, folder, document or web address", ja: "プログラム、フォルダー、ドキュメント、または Web アドレス", pt: "Programa, pasta, documento ou endereço web", zh: "程序、文件夹、文档或网址"), Rect::new(x, p.y + PAD + 23.0, b.x - x - 12.0, 16.0), Font::new(12.5, 400), T2, Align::Start);
                bare(c, f, ID_RUN_CLOSE, b, 9.0, 0.0);
                f.tip(t!("Закрыть", "Close", ja: "閉じる", pt: "Fechar", zh: "关闭"));
                c.icon(I_END, (b.cx(), b.cy()), 14.0, 2.2, T2, 0.0);

                // the field: what it is, the text, the history's chevron
                let fr = Rect::new(x, p.y + PAD + 39.0 + 16.0, right - x, 44.0);
                let on = f.tween(ID_RUN_FIELD, 4, f32::from(f.focused(ID_RUN_FIELD)), 160, EASE);
                c.fill(fr, 10.0, ink(0.06));
                if r.err.is_empty() {
                    c.ring(fr, 10.0, 1.0, ink(0.1 * (1.0 - on)));
                    c.ring(fr, 10.0, 1.5, accent().fade(on));
                } else {
                    c.ring(fr, 10.0, 1.5, RED);
                }
                let col = if !r.err.is_empty() { RED } else if r.look().is_some() { T1 } else { T3 };
                c.icon(icon_of(r.look()), (fr.x + 12.0 + 8.5, fr.cy()), 17.0, 1.9, col, 0.0);
                let inner = Rect::new(fr.x + 12.0 + 17.0 + 8.0, fr.y, fr.w - 12.0 - 17.0 - 8.0 - 8.0 - 30.0 - 8.0, fr.h);
                let style = FieldStyle { font: Font::new(14.0, 400), bare: true, pad: 0.0, ..FieldStyle::INPUT };
                if r.field.text.is_empty() {
                    // the field's own hint is a step brighter than this one
                    c.text(t!("например: notepad.exe", "e.g. notepad.exe", ja: "例: notepad.exe", pt: "por exemplo: notepad.exe", zh: "例如：notepad.exe"), inner, style.font, T4, Align::Start);
                }
                field_with(c, f, ID_RUN_FIELD, inner, &mut r.field, "", &style);
                let b = Rect::new(fr.x + fr.w - 8.0 - 30.0, fr.cy() - 15.0, 30.0, 30.0);
                bare(c, f, ID_RUN_HIST, b, 8.0, if r.hist { 0.1 } else { 0.0 });
                f.tip(t!("Недавние команды", "Recent commands", ja: "最近使ったコマンド", pt: "Comandos recentes", zh: "最近的命令"));
                let turn = f.tween(ID_RUN_HIST, 3, f32::from(r.hist), 200, EASE);
                c.icon(I_CHEV_DOWN, (b.cx(), b.cy()), 14.0, 2.2, T2, 180.0 * turn);

                // the line under it: an error, what the line will open, or the keys
                let (mut tx, ty) = (x + 4.0, fr.y + 44.0 + 8.0);
                let cy = ty + 10.0;
                let f125 = Font::new(12.5, 400);
                let says = if r.err.is_empty() { r.look().map(promise).unwrap_or_default() } else { r.err.clone() };
                if !r.err.is_empty() {
                    c.icon(K_WARN, (tx + 6.5, cy), 13.0, 2.2, RED, 0.0);
                    tx += 13.0 + 6.0;
                }
                if says.is_empty() {
                    for (key, what) in [("Enter", t!("запускает", "runs", ja: "実行", pt: "executa", zh: "运行")), ("Esc", t!("закрывает", "closes", ja: "閉じる", pt: "fecha", zh: "关闭"))] {
                        tx = cap(c, tx, cy, key);
                        let tw = c.measure(what, f125).ceil();
                        c.text(what, Rect::new(tx, ty, tw + 2.0, 20.0), f125, T3, Align::Start);
                        tx += tw + 18.0;
                    }
                } else {
                    c.text_fit(&says, Rect::new(tx, ty, right - 4.0 - tx, 20.0), f125, if r.err.is_empty() { T2 } else { RED }, Align::Start);
                }

                // the rights, and the buttons
                let by = p.y + p.h - PAD - 34.0;
                let a = Rect::new(x - 8.0, by, admin_w, 34.0);
                let hot = bare(c, f, ID_RUN_ADMIN, a, 10.0, 0.0);
                c.transformed(a.cx(), a.cy(), 1.0 - 0.03 * hot.press, 0.0, 0.0, |c| {
                    let on = f.tween(ID_RUN_ADMIN, 3, f32::from(r.admin), 150, EASE);
                    let bx = Rect::new(a.x + 8.0, a.cy() - 9.0, 18.0, 18.0);
                    c.fill(bx, 6.0, accent().fade(on));
                    c.ring(bx, 6.0, 1.5, ink(0.3 * (1.0 - on)));
                    c.icon(I_CHECK, (bx.cx(), bx.cy()), 12.0, 3.0, ON_ACCENT.fade(on), 0.0);
                    c.icon(K_SHIELD, (bx.x + 18.0 + 8.0 + 7.0, a.cy()), 14.0, 1.9, T2, 0.0);
                    let tx = bx.x + 18.0 + 8.0 + 14.0 + 8.0;
                    c.text(admin_l, Rect::new(tx, a.y, a.x + a.w - tx, a.h), F13, T1, Align::Start);
                });
                let ok = Rect::new(right - ok_w, by, ok_w, 34.0);
                let cancel = Rect::new(ok.x - 8.0 - cancel_w, by, cancel_w, 34.0);
                let browse = Rect::new(cancel.x - 8.0 - browse_w, by, browse_w, 34.0);
                for (id, b, l) in [(ID_RUN_BROWSE, browse, browse_l), (ID_RUN_CANCEL, cancel, cancel_l)] {
                    let hot = bare(c, f, id, b, 10.0, 0.08);
                    c.transformed(b.cx(), b.cy(), 1.0 - 0.03 * hot.press, 0.0, 0.0, |c| c.text(l, b, F13M, T1, Align::Center));
                }
                let hot = f.focusable(ID_RUN_OK, ok);
                f.hand();
                let op = f.tween(ID_RUN_OK, 3, if ready { 1.0 } else { 0.5 }, 160, EASE);
                c.transformed(ok.cx(), ok.cy(), 1.0 - 0.03 * hot.press, 0.0, 0.0, |c| {
                    c.faded(op, |c| {
                        c.fill(ok, 10.0, accent());
                        c.fill(ok, 10.0, Rgba::pure_white(0.12 * hot.hover));
                        c.text(ok_l, ok, ok_f, ON_ACCENT, Align::Center);
                    });
                });
                if hot.focus {
                    c.ring(ok.inset(-3.0), 13.0, 2.0, focus_ring().fade(0.9));
                }

                // the history hangs from the field, over the rest
                let t = f.tween(ID_RUN_LIST, 2, f32::from(r.hist), 160, EASE);
                if r.hist {
                    let n = rows.len() as f32;
                    let l = Rect::new(fr.x, fr.y + 48.0, fr.w, 8.0 + if rows.is_empty() { 35.0 } else { ROW * n });
                    f.item(ID_RUN_LIST, l);
                    c.faded(t, |c| {
                        c.transformed(l.cx(), l.cy(), 1.0, 0.0, -4.0 * (1.0 - t), |c| {
                            plate(c, l, 10.0, 16.0, 40.0, 0.4);
                            if rows.is_empty() {
                                c.text(t!("В истории нет ничего похожего", "Nothing in the history matches", ja: "一致する履歴はありません", pt: "Nada no histórico corresponde", zh: "历史记录中没有匹配项"), Rect::new(l.x + 16.0, l.y, l.w - 32.0, l.h), f125, T3, Align::Start);
                            }
                            for (i, cmd) in rows.iter().enumerate() {
                                let b = Rect::new(l.x + 4.0, l.y + 4.0 + ROW * i as f32, l.w - 8.0, ROW);
                                let hot = f.focusable(ID_RUN_ROW + i as Id, b);
                                f.hand();
                                c.fill(b, 6.0, ink(0.08 * hot.hover.max(f32::from(r.cur == Some(i)))));
                                let look = r.looks.get(cmd);
                                c.icon(icon_of(look), (b.x + 8.0 + 7.5, b.cy()), 15.0, 1.9, T3, 0.0);
                                let n = note(look);
                                let nw = c.measure(n, F12).ceil();
                                c.text(n, Rect::new(b.x, b.y, b.w - 8.0, b.h), F12, T3, Align::End);
                                let tx = b.x + 8.0 + 15.0 + 8.0;
                                c.text_fit(cmd, Rect::new(tx, b.y, b.x + b.w - 8.0 - nw - 8.0 - tx, b.h), F13, T1, Align::Start);
                                if hot.focus {
                                    c.ring(b, 6.0, 2.0, focus_ring().fade(0.9));
                                }
                            }
                        });
                    });
                }
            });
        });
        self.run = Some(r);
    }
}
