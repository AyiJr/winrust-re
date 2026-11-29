//! The Bluetooth pairing dialog and the device's row while it runs (design/bt-pairing: sizes in DIPs).

use super::*;

const PAIR_W: f32 = 400.0;
const PAIR_PAD: f32 = 22.0;
const PAIR_GAP: f32 = 12.0;
const PAIR_TITLE: Font = Font::new(15.0, 600);
const INFO_ICON: &str = "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 11v6M12 7.5h.01";

/// What a device's row says while it is being paired, or after: the line under the name, its tone, and the button.
pub(super) struct PairRow {
    pub(super) text: String,
    pub(super) tone: Tone,
    btn: PairBtn,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PairBtn {
    /// "Pairing" with a spinner, not to be pressed.
    Busy,
    /// "Pair" as on every row.
    Pair,
    /// "Try again".
    Retry,
    /// "Open" Windows' own Bluetooth settings.
    Open,
    None,
}

/// How a failure reads on the row.
fn fail_row_text(f: Fail) -> String {
    match f {
        Fail::Declined => t!("Не удалось сопрячь · устройство отклонило", "Couldn\u{2019}t pair \u{b7} the device declined", ja: "ペアリングできませんでした · デバイスが拒否しました", pt: "Não foi possível parear · o dispositivo recusou", zh: "无法配对 · 设备已拒绝").into(),
        Fail::TimedOut => t!("Не удалось сопрячь · время истекло", "Couldn\u{2019}t pair \u{b7} time ran out", ja: "ペアリングできませんでした · 時間切れです", pt: "Não foi possível parear · o tempo esgotou", zh: "无法配对 · 已超时").into(),
        Fail::Other => t!("Не удалось сопрячь", "Couldn\u{2019}t pair", ja: "ペアリングできませんでした", pt: "Não foi possível parear", zh: "无法配对").into(),
    }
}

/// What a row says once the dialog is gone.
fn left_row(l: Left) -> PairRow {
    match l {
        Left::Cancelled => PairRow { text: t!("Сопряжение отменено", "Pairing cancelled", ja: "ペアリングをキャンセルしました", pt: "Pareamento cancelado", zh: "已取消配对").into(), tone: Tone::Dim, btn: PairBtn::Pair },
        Left::Failed(f) => PairRow { text: fail_row_text(f), tone: Tone::Warn, btn: PairBtn::Retry },
        Left::Unsupported => PairRow { text: t!("Сопрягается в параметрах Windows", "Pair it in Windows Settings", ja: "Windows の設定でペアリングしてください", pt: "Pareie nas Configurações do Windows", zh: "请在 Windows 设置中配对").into(), tone: Tone::Dim, btn: PairBtn::Open },
        Left::Connected => PairRow { text: t!("Подключено", "Connected", ja: "接続済み", pt: "Conectado", zh: "已连接").into(), tone: Tone::Good, btn: PairBtn::None },
    }
}

/// The reason, the explanation and the status name of a failure (the dialog's red block).
fn fail_texts(f: Fail, name: &str) -> (String, String) {
    match f {
        Fail::Declined => (
            t!("Устройство отклонило сопряжение", "The device declined pairing", ja: "デバイスがペアリングを拒否しました", pt: "O dispositivo recusou o pareamento", zh: "设备拒绝了配对").into(),
            tf!("Возможно, сопряжение отменили на {}.", "Pairing may have been cancelled on {}.", ja: "{} 側でペアリングがキャンセルされた可能性があります。", pt: "O pareamento pode ter sido cancelado em {}.", zh: "可能是在 {} 上取消了配对。", name),
        ),
        Fail::TimedOut => (
            t!("Время истекло", "Time ran out", ja: "時間切れになりました", pt: "O tempo esgotou", zh: "已超时").into(),
            t!("Код не подтвердили вовремя.", "The code wasn\u{2019}t confirmed in time.", ja: "コードが時間内に確認されませんでした。", pt: "O código não foi confirmado a tempo.", zh: "未在规定时间内确认代码。").into(),
        ),
        Fail::Other => (
            t!("Windows не удалось завершить сопряжение", "Windows couldn\u{2019}t finish pairing", ja: "Windows がペアリングを完了できませんでした", pt: "O Windows não conseguiu concluir o pareamento", zh: "Windows 无法完成配对").into(),
            t!("Попробуйте ещё раз. Если не выходит — выключите и включите Bluetooth на обоих устройствах.", "Try again. If it keeps failing, turn Bluetooth off and on on both devices.", ja: "もう一度お試しください。うまくいかない場合は、両方のデバイスで Bluetooth をオフにしてからオンにしてください。", pt: "Tente novamente. Se continuar falhando, desligue e ligue o Bluetooth nos dois dispositivos.", zh: "请重试。如果仍然失败，请在两台设备上关闭再打开蓝牙。").into(),
        ),
    }
}

/// The two groups of the code (a 6-digit one is 3 + 3).
fn code_groups(code: &str) -> (String, String) {
    let n = code.chars().count();
    if n <= 3 {
        return (code.to_string(), String::new());
    }
    let k = n.div_ceil(2);
    (code.chars().take(k).collect(), code.chars().skip(k).collect())
}

/// What a stage says: the title, the line under it, what is under the header, the waiting text, "Cancel"/"Close" and the main button (with its
/// key and whether it can be pressed).
type PairWords = (String, String, Vec<PairItem>, Option<String>, Option<(String, &'static str)>, Option<(String, &'static str, bool)>);

/// What the dialog holds under its header, top to bottom.
enum PairItem {
    Code(String),
    /// A paragraph of 13 px, and the note of 12 px under it.
    Text(String, Option<String>),
    /// The PIN's label, the field, and the hint (or the error) under it.
    Pin(String, bool),
    Bar,
    /// The red block: reason, explanation, status name.
    Fail(String, String, String),
}

impl Settings {
    /// The row of the device `id` while a pairing of it runs or when it has ended (None: a row like any other).
    pub(super) fn pair_row(&self, id: &str) -> Option<PairRow> {
        if let Some(d) = self.pair.as_ref().filter(|d| d.id == id) {
            if let Some(l) = d.left() {
                return Some(left_row(l));
            }
            let (text, tone) = match d.stage {
                Stage::Starting | Stage::Connecting => (t!("Подключаемся…", "Connecting…", ja: "接続しています…", pt: "Conectando…", zh: "正在连接…").to_string(), Tone::Dim),
                Stage::Compare => (t!("Ждём подтверждения кода", "Waiting for code confirmation", ja: "コードの確認を待っています", pt: "Aguardando a confirmação do código", zh: "正在等待确认代码").to_string(), Tone::Accent),
                Stage::TypeOnDevice => (t!("Ждём ввода кода на клавиатуре", "Waiting for the code on the keyboard", ja: "キーボードでのコード入力を待っています", pt: "Aguardando o código no teclado", zh: "正在等待在键盘上输入代码").to_string(), Tone::Accent),
                Stage::EnterPin => (t!("Ждём PIN", "Waiting for PIN", ja: "PIN を待っています", pt: "Aguardando o PIN", zh: "正在等待 PIN").to_string(), Tone::Accent),
                Stage::Connected => return Some(left_row(Left::Connected)),
                Stage::Failed(f) => return Some(PairRow { btn: PairBtn::Retry, ..left_row(Left::Failed(f)) }),
            };
            return Some(PairRow { text, tone, btn: PairBtn::Busy });
        }
        self.pair_note.as_ref().filter(|(n, _)| n == id).map(|(_, l)| left_row(*l))
    }

    /// The buttons at the right of a device's row.
    pub(super) fn pair_buttons(&self, id: &str, val: &str) -> Vec<RBtn> {
        let others = self.pair.is_some();
        let btn = |label: String, kind: BKind, busy: bool, dis: bool| vec![RBtn { label, kind, busy, dis }];
        match self.pair_row(id).map(|r| r.btn) {
            Some(PairBtn::Busy) => btn(t!("Сопряжение", "Pairing", ja: "ペアリング中", pt: "Pareando", zh: "正在配对").into(), BKind::Primary, true, true),
            Some(PairBtn::Retry) => btn(t!("Повторить", "Try again", ja: "再試行", pt: "Tentar novamente", zh: "重试").into(), BKind::Primary, false, others),
            Some(PairBtn::Open) => btn(t!("Открыть", "Open", ja: "開く", pt: "Abrir", zh: "打开").into(), BKind::Quiet, false, others),
            Some(PairBtn::None) => Vec::new(),
            Some(PairBtn::Pair) | None => btn(val.to_string(), BKind::Primary, false, others),
        }
    }

    /// The dialog: a scrim over the window, and the card with what the stage asks.
    pub(crate) fn paint_pair(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        let now = winrust_ui::anim::now_ms();
        let Some(d) = self.pair.clone().filter(|d| d.visible(now)) else { return };
        let (w, h) = f.size;
        let win = Rect::new(0.0, 0.0, w, h);
        let age = match d.leaving {
            Some((t, _)) => {
                f.due(f.now + 16);
                1.0 - (now.saturating_sub(t) as f32 / pair::LEAVE_MS as f32).clamp(0.0, 1.0)
            }
            None => f.tween(ID_PAIR_SCRIM + 300_000, 21, 1.0, 220, SPRING),
        };
        f.item(ID_PAIR_SCRIM, win); // takes every click behind the dialog
        c.fill(win, 0.0, Rgba::css(0, 0, 0, 0.35 * age));

        // what the stage says
        let name = d.name.clone();
        let kind = crate::device_kind(&name);
        let cw = PAIR_W - 2.0 * PAIR_PAD;
        let pin_text = self.fields.pin.text.trim().to_string();
        let (title, sub, items, wait, sec, pri): PairWords = {
            let cancel = || Some((t!("Отмена", "Cancel", ja: "キャンセル", pt: "Cancelar", zh: "取消").to_string(), "Esc"));
            match d.stage {
                Stage::Compare => (
                    tf!("Сопрячь с {}?", "Pair with {}?", ja: "{} とペアリングしますか？", pt: "Parear com {}?", zh: "与 {} 配对？", name),
                    kind.to_string(),
                    vec![
                        PairItem::Code(d.code.clone()),
                        PairItem::Text(
                            tf!("Убедитесь, что на {} показан этот же код.", "Make sure {} shows the same code.", ja: "{} に同じコードが表示されていることを確認してください。", pt: "Confirme que {} mostra o mesmo código.", zh: "请确认 {} 上显示的是同一个代码。", name),
                            Some(t!("Если коды разные, нажмите «Отмена».", "If the codes are different, press Cancel.", ja: "コードが異なる場合は［キャンセル］を押してください。", pt: "Se os códigos forem diferentes, pressione Cancelar.", zh: "如果代码不一致，请按“取消”。").to_string()),
                        ),
                    ],
                    None,
                    cancel(),
                    Some((t!("Коды совпадают", "Codes match", ja: "コードが一致", pt: "Os códigos coincidem", zh: "代码一致").to_string(), "", true)),
                ),
                Stage::TypeOnDevice => (
                    tf!("Сопряжение с {}", "Pair with {}", ja: "{} とのペアリング", pt: "Pareamento com {}", zh: "与 {} 配对", name),
                    kind.to_string(),
                    vec![
                        PairItem::Code(d.code.clone()),
                        PairItem::Text(tf!("Наберите этот код на клавиатуре {} и нажмите Enter.", "Type this code on the {} keyboard, then press Enter.", ja: "{} のキーボードでこのコードを入力し、Enter を押してください。", pt: "Digite este código no teclado de {} e pressione Enter.", zh: "请在 {} 的键盘上输入此代码，然后按 Enter。", name), None),
                    ],
                    Some(t!("Ждём ввода с клавиатуры…", "Waiting for the keyboard…", ja: "キーボードの入力を待っています…", pt: "Aguardando o teclado…", zh: "正在等待键盘输入…").to_string()),
                    cancel(),
                    None,
                ),
                Stage::EnterPin => (
                    tf!("Введите PIN для {}", "Enter the PIN for {}", ja: "{} の PIN を入力", pt: "Digite o PIN de {}", zh: "输入 {} 的 PIN", name),
                    kind.to_string(),
                    vec![PairItem::Pin(
                        if d.wrong_pin { t!("Неверный PIN. Сверьтесь с инструкцией и попробуйте ещё раз.", "Wrong PIN. Check the manual and try again.", ja: "PIN が正しくありません。説明書を確認してもう一度お試しください。", pt: "PIN incorreto. Confira o manual e tente novamente.", zh: "PIN 错误。请对照说明书后重试。").to_string() } else { t!("Обычно 0000 или 1234 — смотрите инструкцию устройства.", "Usually 0000 or 1234 \u{2014} see the device\u{2019}s manual.", ja: "通常は 0000 または 1234 です。デバイスの説明書をご覧ください。", pt: "Geralmente 0000 ou 1234 — veja o manual do dispositivo.", zh: "通常为 0000 或 1234，请参阅设备说明书。").to_string() },
                        d.wrong_pin,
                    )],
                    None,
                    cancel(),
                    Some((t!("Подключить", "Connect", ja: "接続", pt: "Conectar", zh: "连接").to_string(), "Enter", !pin_text.is_empty())),
                ),
                Stage::Starting | Stage::Connecting => (
                    tf!("Подключаемся к {}…", "Connecting to {}…", ja: "{} に接続しています…", pt: "Conectando a {}…", zh: "正在连接 {}…", name),
                    kind.to_string(),
                    vec![PairItem::Bar, PairItem::Text(t!("Завершаем сопряжение. Обычно это занимает несколько секунд.", "Finishing pairing. This usually takes a few seconds.", ja: "ペアリングを完了しています。通常は数秒かかります。", pt: "Concluindo o pareamento. Normalmente leva alguns segundos.", zh: "正在完成配对，通常需要几秒钟。").to_string(), None)],
                    None,
                    cancel(),
                    None,
                ),
                Stage::Connected => (
                    tf!("{} подключено", "{} connected", ja: "{} に接続しました", pt: "{} conectado", zh: "{} 已连接", name),
                    t!("Можно пользоваться", "Ready to use", ja: "使用できます", pt: "Pronto para usar", zh: "可以使用了").to_string(),
                    Vec::new(),
                    None,
                    None,
                    None,
                ),
                Stage::Failed(fl) => {
                    let (reason, explain) = fail_texts(fl, &name);
                    (
                        tf!("Не удалось сопрячь {}", "Couldn\u{2019}t pair with {}", ja: "{} とペアリングできませんでした", pt: "Não foi possível parear com {}", zh: "无法与 {} 配对", name),
                        kind.to_string(),
                        vec![PairItem::Fail(reason, explain, d.status.clone())],
                        None,
                        Some((t!("Закрыть", "Close", ja: "閉じる", pt: "Fechar", zh: "关闭").to_string(), "Esc")),
                        Some((t!("Повторить", "Try again", ja: "再試行", pt: "Tentar novamente", zh: "重试").to_string(), "Enter", true)),
                    )
                }
            }
        };

        // the heights: the header (a title takes up to two lines), each item, the row of buttons
        let tw = cw - 58.0;
        let title_lines = c.lines(&title, PAIR_TITLE, tw).clamp(1, 2);
        let head_h = if title_lines == 1 { 44.0 } else { (title_lines as f32 * 19.5 + 18.0).max(44.0) };
        let body_font = BODY;
        let mut heights = Vec::new();
        for it in &items {
            heights.push(match it {
                PairItem::Code(_) => 76.0,
                PairItem::Text(t, note) => 19.5 * c.lines(t, body_font, cw) as f32 + note.as_ref().map_or(0.0, |n| 6.0 + 17.4 * c.lines(n, SMALL, cw) as f32),
                PairItem::Pin(hint, _) => 17.0 + 6.0 + 36.0 + 6.0 + 17.4 * c.lines(hint, SMALL, cw - 19.0) as f32,
                PairItem::Bar => 4.0,
                PairItem::Fail(reason, explain, status) => {
                    let iw = cw - 28.0;
                    12.0 + 19.5 * c.lines(reason, Font::new(13.0, 600), iw) as f32 + 4.0 + 19.5 * c.lines(explain, body_font, iw) as f32 + if status.is_empty() { 0.0 } else { 4.0 + 17.0 } + 12.0
                }
            });
        }
        let btns = sec.is_some() || pri.is_some();
        let dh = PAIR_PAD + head_h + heights.iter().map(|h| PAIR_GAP + h).sum::<f32>() + if btns { 6.0 + PAIR_GAP + 32.0 } else { 0.0 } + PAIR_PAD;
        let r = Rect::new(((w - PAIR_W) / 2.0).round(), ((h - dh) / 2.0).round(), PAIR_W, dh);
        let shift = 4.0 * (1.0 - f.tween(ID_PAIR_DLG + 600_000 + (d.stage_no % 100) as i32 * 1000, 22, 1.0, 240, EASE).clamp(0.0, 1.0));
        let ring = d.ring(now);
        let late = ring.is_some_and(|k| k < 0.25);
        let icon_ink = if late { AMBER } else { T1 };
        let arc_ink = if late { AMBER } else { acc().accent_fill() };
        if ring.is_some() {
            f.due(f.now + 100); // the ring runs down
        }
        let x = r.x + PAIR_PAD;

        c.faded(age, |c| {
            c.transformed(r.cx(), r.cy(), 0.95 + 0.05 * age, 0.0, 0.0, |c| {
                c.outside(r, 16.0, |c| c.shadow(r, 16.0, 30.0, 80.0, Rgba::css(0, 0, 0, 0.5)));
                c.fill(r, 16.0, winrust_ui::widgets::look::MENU);
                c.ring(r.inset(-1.0), 17.0, 1.0, Rgba::css(0, 0, 0, 0.6));
                c.ring(r, 16.0, 1.0, ink(0.09));
                f.focusable(ID_PAIR_DLG, r); // the dialog itself: where the focus rests when nothing is to be typed or pressed
                c.transformed(r.cx(), r.cy(), 1.0, 0.0, shift, |c| {
                    // the header: the ring (or the spinner, or the result) with the device in it, the title, the kind
                    let mut y = r.y + PAIR_PAD;
                    let (cx, cy) = (x + 22.0, y + head_h / 2.0);
                    match d.stage {
                        Stage::Connected => {
                            c.circle(cx, cy, 22.0, GREEN.alpha(0.18));
                            c.icon(look::CHECK, (cx, cy), 22.0, 2.4, GREEN, 0.0);
                        }
                        Stage::Failed(_) => {
                            let t = Rect::new(x, cy - 22.0, 44.0, 44.0);
                            c.fill(t, 12.0, RED.alpha(0.15));
                            c.icon(look::WARN, (cx, cy), 22.0, 2.0, RED, 0.0);
                        }
                        _ => {
                            c.arc((cx, cy), 19.0, 0.0, 360.0, 3.0, Rgba::css(127, 127, 127, 0.2));
                            match ring {
                                Some(k) => c.arc((cx, cy), 19.0, -90.0, 360.0 * k.clamp(0.0, 1.0), 3.0, arc_ink),
                                None => {
                                    c.arc((cx, cy), 19.0, -90.0 + (f.now % 1000) as f32 / 1000.0 * 360.0, 90.0, 3.0, arc_ink);
                                    f.due(f.now + 16);
                                }
                            }
                            c.icon(crate::device_icon(&name), (cx, cy), 20.0, 1.9, icon_ink, 0.0);
                        }
                    }
                    let tx = x + 58.0;
                    if title_lines == 1 {
                        c.text(&title, Rect::new(tx, y + 1.0, tw, 20.0), PAIR_TITLE, T1, Align::Start);
                        c.text_fit(&sub, Rect::new(tx, y + 24.0, tw, 16.0), BODY, T3, Align::Start);
                    } else {
                        c.text_wrapped(&title, Rect::new(tx, y, tw, 39.0), PAIR_TITLE, T1, 19.5, 2);
                        c.text_fit(&sub, Rect::new(tx, y + 41.0, tw, 16.0), BODY, T3, Align::Start);
                    }
                    y += head_h;
                    // the items
                    for (it, ih) in items.iter().zip(&heights) {
                        y += PAIR_GAP;
                        match it {
                            PairItem::Code(code) => {
                                let well = Rect::new(x, y, cw, 76.0);
                                c.fill(well, 12.0, winrust_ui::widgets::look::WELL);
                                c.ring(well, 12.0, 1.0, ink(0.07));
                                let font = Font::new(36.0, 600).tracking(0.06).tabular();
                                let (a, b) = code_groups(code);
                                let (wa, wb) = (c.measure(&a, font).ceil(), c.measure(&b, font).ceil());
                                let total = wa + if b.is_empty() { 0.0 } else { 20.0 + wb };
                                let x0 = well.x + ((well.w - total) / 2.0).round();
                                c.text(&a, Rect::new(x0, well.y, wa + 4.0, well.h), font, T1, Align::Start);
                                if !b.is_empty() {
                                    c.text(&b, Rect::new(x0 + wa + 20.0, well.y, wb + 4.0, well.h), font, T1, Align::Start);
                                }
                            }
                            PairItem::Text(t, note) => {
                                let n1 = c.lines(t, body_font, cw);
                                c.text_wrapped(t, Rect::new(x, y, cw, 19.5 * n1 as f32), body_font, T2, 19.5, n1);
                                if let Some(n) = note {
                                    let n2 = c.lines(n, SMALL, cw);
                                    c.text_wrapped(n, Rect::new(x, y + 19.5 * n1 as f32 + 6.0, cw, 17.4 * n2 as f32), SMALL, T3, 17.4, n2);
                                }
                            }
                            PairItem::Pin(hint, err) => {
                                c.text("PIN", Rect::new(x, y, cw, 17.0), Font::new(12.0, 500), T2, Align::Start);
                                let fr = Rect::new(x, y + 17.0 + 6.0, cw, 36.0);
                                let st = winrust_ui::widgets::field::FieldStyle { font: Font::new(16.0, 500).tracking(0.14), radius: 9.0, pad: 12.0, ..winrust_ui::widgets::field::FieldStyle::INPUT };
                                field_with(c, f, ID_PAIR_PIN, fr, &mut self.fields.pin, "", &st);
                                if *err {
                                    c.ring(fr, 9.0, 1.5, RED);
                                }
                                let hy = fr.y + 36.0 + 6.0;
                                let n = c.lines(hint, SMALL, cw - 19.0);
                                c.icon(if *err { look::WARN } else { INFO_ICON }, (x + 6.5, hy + 8.0), 13.0, 2.0, if *err { RED } else { T3 }, 0.0);
                                c.text_wrapped(hint, Rect::new(x + 19.0, hy, cw - 19.0, 17.4 * n as f32), SMALL, if *err { RED } else { T3 }, 17.4, n);
                            }
                            PairItem::Bar => {
                                let b = Rect::new(x, y, cw, 4.0);
                                c.fill(b, 2.0, Rgba::css(127, 127, 127, 0.2));
                                // the runner is 35 % of the width and goes once across in 1.2 s
                                let run = b.w * 0.35;
                                let at = (f.now % 1200) as f32 / 1200.0;
                                let x0 = b.x - run + (b.w + run) * at;
                                let (l, rr) = (x0.max(b.x), (x0 + run).min(b.x + b.w));
                                if rr > l {
                                    c.fill(Rect::new(l, b.y, rr - l, 4.0), 2.0, acc().accent_fill());
                                }
                                f.due(f.now + 16);
                            }
                            PairItem::Fail(reason, explain, status) => {
                                let blk = Rect::new(x, y, cw, *ih);
                                c.fill(blk, 12.0, RED.alpha(0.09));
                                c.ring(blk, 12.0, 1.0, RED.alpha(0.22));
                                let iw = cw - 28.0;
                                let mut by = blk.y + 12.0;
                                let n = c.lines(reason, Font::new(13.0, 600), iw);
                                c.text_wrapped(reason, Rect::new(blk.x + 14.0, by, iw, 19.5 * n as f32), Font::new(13.0, 600), T1, 19.5, n);
                                by += 19.5 * n as f32 + 4.0;
                                let n = c.lines(explain, body_font, iw);
                                c.text_wrapped(explain, Rect::new(blk.x + 14.0, by, iw, 19.5 * n as f32), body_font, T2, 19.5, n);
                                by += 19.5 * n as f32 + 4.0;
                                if !status.is_empty() {
                                    c.text_fit(status, Rect::new(blk.x + 14.0, by, iw, 17.0), Font::new(12.0, 400), T3, Align::Start);
                                }
                            }
                        }
                        y += ih;
                    }
                    // the buttons
                    if btns {
                        y += 6.0 + PAIR_GAP;
                        let kf = Font::new(11.0, 400);
                        let width = |c: &mut Canvas<'_>, label: &str, hint: &str, primary: bool| c.measure(label, Font::new(13.0, if primary { 600 } else { 500 })).ceil() + 28.0 + if hint.is_empty() { 0.0 } else { 6.0 + c.measure(hint, kf).ceil() };
                        let mut right = x + cw;
                        let mut drawn: Vec<(Id, Rect, String, &str, bool, bool)> = Vec::new();
                        if let Some((label, hint, on)) = &pri {
                            let bw = width(c, label, hint, true);
                            drawn.push((ID_PAIR_PRI, Rect::new(right - bw, y, bw, 32.0), label.clone(), hint, true, *on));
                            right -= bw + 8.0;
                        }
                        if let Some((label, hint)) = &sec {
                            let bw = width(c, label, hint, false);
                            drawn.push((ID_PAIR_SEC, Rect::new(right - bw, y, bw, 32.0), label.clone(), hint, false, true));
                        }
                        if let Some(wt) = &wait {
                            c.text_fit(wt, Rect::new(x, y, (right - x - 8.0).max(0.0), 32.0), BODY, T3, Align::Start);
                        }
                        for (id, b, label, hint, primary, on) in drawn {
                            let hot = if on { f.focusable(id, b) } else { f.item(id, b) };
                            if on {
                                f.hand();
                            }
                            c.faded(if on { 1.0 } else { 0.45 }, |c| {
                                c.transformed(b.cx(), b.cy(), 1.0 - if on { 0.03 * hot.press } else { 0.0 }, 0.0, 0.0, |c| {
                                    c.fill(b, 9.0, if primary { acc().accent_fill() } else { ink(0.08) });
                                    if hot.hover > 0.0 && on {
                                        c.fill(b, 9.0, Rgba::pure_white(0.1 * hot.hover));
                                    }
                                    let (fg, hint_ink) = if primary { (Rgba::pure_white(1.0), Rgba::pure_white(0.75)) } else { (T1, T3) };
                                    let font = Font::new(13.0, if primary { 600 } else { 500 });
                                    let lw = c.measure(&label, font).ceil();
                                    c.text(&label, Rect::new(b.x + 14.0, b.y, lw + 2.0, 32.0), font, fg, Align::Start);
                                    if !hint.is_empty() {
                                        c.text(hint, Rect::new(b.x + 14.0 + lw + 6.0, b.y, 60.0, 32.0), kf, hint_ink, Align::Start);
                                    }
                                });
                            });
                            if hot.focus {
                                c.ring(b.inset(-2.0), 11.0, 2.0, winrust_ui::widgets::look::focus_ring().fade(0.9));
                            }
                        }
                    }
                });
            });
        });
    }
}
