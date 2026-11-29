//! The Users page: each user with the apps it runs, ranked by memory, CPU or disk.
use super::*;

/// An app of a user: its processes together.
#[derive(Clone, Debug)]
pub struct AppM {
    pub name: String,
    /// The file whose icon it has (a made-up one starts with `demo:`).
    pub icon: Option<String>,
    pub cpu: f32,
    pub mem: u64,
    pub disk: f64,
    pub pids: Vec<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UDot {
    Active,
    Locked,
    Other,
}

#[derive(Clone, Debug)]
pub struct UserM {
    pub key: String,
    pub name: String,
    pub sub: String,
    pub dot: UDot,
    pub procs: usize,
    pub cpu: f32,
    pub mem: u64,
    pub disk: f64,
    pub apps: Vec<AppM>,
}

/// The signed-in users of what [`Data`] knows: every account that owns processes, with its apps (the processes of one name
/// together).
pub fn users_of(d: &Data) -> Vec<UserM> {
    let me = std::env::var("USERNAME").unwrap_or_default().to_lowercase();
    let mut by: Vec<(String, Vec<&Proc>)> = Vec::new();
    for p in &d.procs {
        match by.iter_mut().find(|(u, _)| *u == p.user) {
            Some(e) => e.1.push(p),
            None => by.push((p.user.clone(), vec![p])),
        }
    }
    let mut out: Vec<UserM> = by
        .into_iter()
        .map(|(user, ps)| {
            let mut apps: Vec<AppM> = Vec::new();
            for p in &ps {
                let key = p.name.to_lowercase();
                match apps.iter_mut().find(|a| a.name.to_lowercase() == key) {
                    Some(a) => {
                        a.cpu += p.cpu;
                        a.mem += p.mem;
                        a.disk += p.disk;
                        a.pids.push(p.pid);
                    }
                    None => apps.push(AppM { name: p.name.trim_end_matches(".exe").to_string(), icon: p.exe.clone(), cpu: p.cpu, mem: p.mem, disk: p.disk, pids: vec![p.pid] }),
                }
            }
            let mine = user.to_lowercase() == me;
            UserM {
                key: user.clone(),
                sub: if mine { t!("Активен · локальная учётная запись", "Active · local account", ja: "アクティブ · ローカル アカウント", pt: "Ativo · conta local", zh: "活动 · 本地帐户").into() } else { tf!("Процессов: {}", "{} processes", ja: "プロセス: {}", pt: "{} processos", zh: "{} 个进程", ps.len()) },
                dot: if mine { UDot::Active } else { UDot::Other },
                procs: ps.len(),
                cpu: ps.iter().map(|p| p.cpu).sum(),
                mem: ps.iter().map(|p| p.mem).sum(),
                disk: ps.iter().map(|p| p.disk).sum(),
                name: user,
                apps,
            }
        })
        .collect();
    out.sort_by(|a, b| (b.dot == UDot::Active).cmp(&(a.dot == UDot::Active)).then(b.mem.cmp(&a.mem)));
    out
}

/// The number an app is ranked by on the Users page.
fn app_key(a: &AppM, metric: UMetric) -> f64 {
    match metric {
        UMetric::Mem => a.mem as f64,
        UMetric::Cpu => f64::from(a.cpu),
        UMetric::Disk => a.disk,
    }
}

/// The apps of `u` in the order the Users page lists them (biggest first). The page draws them and the click on a row's "End task"
/// looks one up in this same order, so the two must share it.
pub fn sorted_apps(u: &UserM, metric: UMetric) -> Vec<&AppM> {
    let mut apps: Vec<&AppM> = u.apps.iter().collect();
    apps.sort_by(|a, b| app_key(b, metric).total_cmp(&app_key(a, metric)));
    apps
}

impl Tm {
    // -----------------------------------------------------------------------------------------------------------------
    // Users

    pub(super) fn page_users(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, body: Rect) {
        let users = self.users();
        let inner = Rect::new(body.x + 20.0, body.y + 4.0, body.w - 40.0, body.h - 4.0 - 20.0);
        // the four tiles
        let d = &self.d;
        let (cpu_all, mem_all) = (users.iter().map(|u| u.cpu).sum::<f32>(), users.iter().map(|u| u.mem).sum::<u64>());
        let total_mem = self.mem_view().total.max(1);
        let labels = [t!("ЦП", "CPU", ja: "CPU", pt: "CPU", zh: "CPU"), t!("Память", "Memory", ja: "メモリ", pt: "Memória", zh: "内存"), t!("Диск", "Disk", ja: "ディスク", pt: "Disco", zh: "磁盘"), t!("Сеть", "Network", ja: "ネットワーク", pt: "Rede", zh: "网络")];
        let values: Vec<(String, String, f32)> = match &self.demo {
            Some(dm) if dm.tiles.len() == 4 => dm.tiles.clone(),
            _ => vec![
                (format!("{:.0}%", cpu_all.max(d.cpu_total)), t!("все пользователи", "all users", ja: "全ユーザー", pt: "todos os usuários", zh: "所有用户").to_string(), (cpu_all.max(d.cpu_total) / 100.0).clamp(0.0, 1.0)),
                (Self::gb(mem_all.max((d.mem_pct as f64 / 100.0 * total_mem as f64) as u64)), tf!("из {}", "of {}", ja: "/ {}", pt: "de {}", zh: "共 {}", Self::gb(total_mem).replace(".0 GB", " GB")), (mem_all as f32 / total_mem as f32).clamp(0.0, 1.0)),
                (format!("{:.1} MB/s", users.iter().map(|u| u.disk).sum::<f64>() / 1_048_576.0), "C:".to_string(), (d.sample.disk_active / 100.0).clamp(0.0, 1.0)),
                (format!("{:.1} Mbps", d.sample.nics.first().map_or(0.0, |n| (n.rx + n.tx) * 8.0 / 1e6)), "Wi-Fi".to_string(), (d.sample.net_util / 100.0).clamp(0.0, 1.0)),
            ],
        };
        let tw = (inner.w - 3.0 * 8.0) / 4.0;
        for (k, (v, sub, pct)) in values.iter().enumerate() {
            let label = labels[k];
            let r = Rect::new(inner.x + k as f32 * (tw + 8.0), inner.y, tw, 93.0);
            c.fill(r, 14.0, CARD);
            c.ring(r, 14.0, 1.0, ink(0.05));
            c.text(label, Rect::new(r.x + 16.0, r.y + 14.0, tw - 32.0, 16.0), F12M, T3, Align::Start);
            c.text(sub, Rect::new(r.x + 16.0, r.y + 14.0, tw - 32.0, 16.0), F12, T3, Align::End);
            c.text(v, Rect::new(r.x + 16.0, r.y + 40.0, tw - 32.0, 26.0), Font::new(22.0, 600).tracking(-0.01).tabular(), T1, Align::Start);
            let bar = Rect::new(r.x + 16.0, r.y + r.h - 18.0, tw - 32.0, 4.0);
            c.fill(bar, 2.0, ink(0.07));
            c.fill(Rect::new(bar.x, bar.y, bar.w * pct, 4.0), 2.0, accent());
        }
        // the card with the users
        let avail = inner.h - 93.0 - 12.0;
        let open = self.u_open.clone();
        let mut ys = 6.0f32;
        let mut layout = Vec::new();
        for u in &users {
            let is_open = open.contains(&u.key);
            let apps_h = if is_open { if u.apps.is_empty() { 2.0 + 2.0 + 44.0 + 8.0 } else { 2.0 + 2.0 + u.apps.len() as f32 * 40.0 + 6.0 + 30.0 + 8.0 } } else { 0.0 };
            layout.push((ys, 56.0 + apps_h));
            ys += 56.0 + apps_h + 2.0;
        }
        let content = ys + 4.0;
        let card = Rect::new(inner.x, inner.y + 93.0 + 12.0, inner.w, (52.0 + 34.0 + content).min(avail));
        c.fill(card, 16.0, CARD);
        c.ring(card, 16.0, 1.0, ink(0.05));
        c.text(t!("Вошедшие пользователи", "Signed-in users", ja: "サインイン中のユーザー", pt: "Usuários conectados", zh: "已登录用户"), Rect::new(card.x + 18.0, card.y, 220.0, 52.0), Font::new(13.0, 600), T1, Align::Start);
        let hw = c.measure(t!("Вошедшие пользователи", "Signed-in users", ja: "サインイン中のユーザー", pt: "Usuários conectados", zh: "已登录用户"), Font::new(13.0, 600)).ceil();
        c.text(&users.len().to_string(), Rect::new(card.x + 18.0 + hw + 12.0, card.y, 60.0, 52.0), F13, T3, Align::Start);
        let metrics = [t!("Память", "Memory", ja: "メモリ", pt: "Memória", zh: "内存"), t!("ЦП", "CPU", ja: "CPU", pt: "CPU", zh: "CPU"), t!("Диск", "Disk", ja: "ディスク", pt: "Disco", zh: "磁盘")];
        let sel = match self.u_metric {
            UMetric::Mem => 0,
            UMetric::Cpu => 1,
            UMetric::Disk => 2,
        };
        seg(c, f, ID_UMET, card.x + card.w - 12.0, card.y + 26.0, &metrics, sel);
        let sw: f32 = metrics.iter().map(|l| c.measure(l, F12M).ceil() + 24.0).sum::<f32>() + 4.0;
        c.text(t!("Сортировать приложения", "Sort apps by", ja: "アプリの並べ替え", pt: "Ordenar apps por", zh: "应用排序"), Rect::new(card.x, card.y, card.w - 12.0 - sw - 12.0, 52.0), F12, T3, Align::End);
        // the column heads
        let hy = card.y + 52.0;
        c.fill(Rect::new(card.x, hy, card.w, 1.0), 0.0, ink(0.05));
        c.fill(Rect::new(card.x, hy + 33.0, card.w, 1.0), 0.0, ink(0.05));
        let colw = [96.0, 96.0, 104.0, 96.0, 32.0];
        let gx = card.x + 18.0;
        let gw = card.w - 36.0;
        let mut xs = vec![gx, gx + gw - colw.iter().sum::<f32>()];
        for w in colw {
            let last = *xs.last().unwrap_or(&gx);
            xs.push(last + w);
        }
        for (k, label) in [t!("Пользователь", "User", ja: "ユーザー", pt: "Usuário", zh: "用户"), t!("Процессов", "Processes", ja: "プロセス", pt: "Processos", zh: "进程"), t!("ЦП", "CPU", ja: "CPU", pt: "CPU", zh: "CPU"), t!("Память", "Memory", ja: "メモリ", pt: "Memória", zh: "内存"), t!("Диск", "Disk", ja: "ディスク", pt: "Disco", zh: "磁盘")].into_iter().enumerate() {
            let r = Rect::new(xs[k], hy + 1.0, xs[k + 1] - xs[k], 32.0);
            c.text(label, if k == 0 { r } else { Rect::new(r.x, r.y, r.w, r.h) }, F12M, T3, if k == 0 { Align::Start } else { Align::End });
        }
        // the rows (and what they hold) scroll
        let lst = Rect::new(card.x, hy + 34.0, card.w, card.h - 52.0 - 34.0);
        let metric = self.u_metric;
        let mut sc = std::mem::take(&mut self.u_sc);
        let mut end_ix = 0;
        scroll(c, f, ID_SCROLL_USERS, lst, &mut sc, content, |c, f, v| {
            for (k, u) in users.iter().enumerate() {
                let (top, h) = layout[k];
                let is_open = open.contains(&u.key);
                let row = Rect::new(lst.x + 6.0, v.at(top), lst.w - 12.0, 56.0);
                if row.y > lst.y + lst.h || row.y + h < lst.y {
                    if is_open {
                        end_ix += u.apps.len();
                    }
                    continue;
                }
                let hot = f.focusable(ID_USER + k as Id, row);
                f.hand();
                let t = f.tween(ID_USER + k as Id, 2, f32::from(is_open), 200, EASE);
                c.fill(row, 12.0, ink(0.04 * t.max(hot.hover * 0.75)));
                let cy = row.cy();
                let av = Rect::new(row.x + 12.0, cy - 18.0, 36.0, 36.0);
                let first = k == 0;
                c.circle(av.cx(), av.cy(), 18.0, if first { accent().alpha(0.18) } else { ink(0.08) });
                let ini: String = u.name.chars().next().map(|ch| ch.to_uppercase().to_string()).unwrap_or_default();
                c.text(&ini, av, F13.tracking(0.0), if first { acc_text() } else { T2 }, Align::Center);
                let dot = match u.dot {
                    UDot::Active => look::DOT_OK,
                    UDot::Locked => look::DOT_WARN,
                    UDot::Other => T3.mix(T3, 0.0),
                };
                c.circle(av.x + 35.0, av.y + 35.0, 6.0, CARD);
                c.circle(av.x + 35.0, av.y + 35.0, 4.0, dot);
                c.text(&u.name, Rect::new(av.x + 48.0, cy - 19.0, 260.0, 18.0), Font::new(13.0, 600), T1, Align::Start);
                c.text_fit(&u.sub, Rect::new(av.x + 48.0, cy + 1.0, 360.0, 16.0), F12, T3, Align::Start);
                let nc = if u.apps.is_empty() { T3 } else { T1 };
                let cols = [(xs[1], xs[2], u.procs.to_string()), (xs[2], xs[3], format!("{:.1}%", u.cpu)), (xs[3], xs[4], fmt_mem_gb(u.mem)), (xs[4], xs[5], format!("{:.1} MB/s", u.disk / 1_048_576.0))];
                for (a, b, txt) in cols {
                    c.text(&txt, Rect::new(a, row.y, b - a, row.h), num(), nc, Align::End);
                }
                c.icon(I_CHEV_DOWN, (xs[5] + 32.0 - 7.0, cy), 14.0, 2.4, T3, 180.0 * t);
                if is_open && t > 0.0 {
                    let mut ay = row.y + 56.0 + 4.0;
                    let ax = row.x + 60.0;
                    c.clipped(Rect::new(row.x, row.y + 56.0, row.w, h - 56.0), |c| {
                        c.faded(t, |c| {
                            let key = |a: &AppM| app_key(a, metric);
                            let apps = sorted_apps(u, metric);
                            let (mx, tot) = (apps.iter().map(|a| key(a)).fold(0.0001, f64::max), apps.iter().map(|a| key(a)).sum::<f64>());
                            for (ai, a) in apps.iter().enumerate() {
                                let ar = Rect::new(ax, ay, row.x + row.w - ax, 38.0);
                                let ah = f.item(ID_UEND + 10_000 + (end_ix + ai) as Id, ar);
                                c.fill(ar, 10.0, ink(0.04 * ah.hover));
                                let acy = ar.cy();
                                self.app_icon(c, a.icon.as_deref(), Rect::new(ar.x + 10.0, acy - 9.0, 18.0, 18.0));
                                c.text_fit(&a.name, Rect::new(ar.x + 38.0, ar.y, 180.0 - 28.0, ar.h), F13M, T1, Align::Start);
                                let bx = ar.x + 10.0 + 180.0 + 14.0;
                                let bw = (ar.w - 10.0 - 180.0 - 14.0 - 14.0 - 88.0 - 14.0 - 44.0 - 14.0 - 32.0).max(20.0);
                                let bar = Rect::new(bx, acy - 2.0, bw, 4.0);
                                c.fill(bar, 2.0, ink(0.06));
                                let share = (key(a) / mx).clamp(0.0, 1.0) as f32;
                                c.fill(Rect::new(bar.x, bar.y, if key(a) > 0.0 { (bar.w * share).max(bar.w * 0.015) } else { 0.0 }, 4.0), 2.0, accent().alpha(if ai == 0 { 1.0 } else { 0.5 }));
                                let vtxt = match metric {
                                    UMetric::Mem => crate::draw::fmt_mem_mb(a.mem),
                                    UMetric::Cpu => format!("{:.1}%", a.cpu),
                                    UMetric::Disk => format!("{:.1} MB/s", a.disk / 1_048_576.0),
                                };
                                c.text(&vtxt, Rect::new(bar.x + bar.w + 14.0, ar.y, 88.0, ar.h), num(), T1, Align::End);
                                let sh = if tot > 0.0 { format!("{:.0}%", key(a) / tot * 100.0) } else { "—".into() };
                                c.text(&sh, Rect::new(bar.x + bar.w + 14.0 + 88.0 + 14.0, ar.y, 44.0, ar.h), F12.tabular(), T3, Align::End);
                                let xb = Rect::new(bx + bw + 14.0 + 88.0 + 14.0 + 44.0 + 14.0, acy - 13.0, 26.0, 26.0);
                                let xh = f.item(ID_UEND + (end_ix + ai) as Id, xb);
                                f.hand();
                                f.tip(t!("Снять задачу", "End task", ja: "タスクの終了", pt: "Finalizar tarefa", zh: "结束任务"));
                                if ah.hover > 0.0 || xh.hover > 0.0 {
                                    c.fill(xb, 8.0, look::red_soft(0.14 * xh.hover));
                                    c.icon(I_DISMISS, (xb.cx(), xb.cy()), 12.0, 2.4, look::RED.fade(ah.hover.max(xh.hover)), 0.0);
                                }
                                ay += 40.0;
                            }
                            if u.apps.is_empty() {
                                let r = Rect::new(ax, ay, row.x + row.w - ax, 44.0);
                                c.text(t!("Сеанс заблокирован · приложений нет", "Session is locked · no apps running", ja: "セッションはロックされています · 実行中のアプリはありません", pt: "Sessão bloqueada · nenhum app em execução", zh: "会话已锁定 · 没有运行的应用"), Rect::new(r.x + 10.0, r.y, r.w - 120.0, r.h), F13, T3, Align::Start);
                                let bl = t!("Выйти", "Sign out", ja: "サインアウト", pt: "Sair", zh: "注销");
                                let bw = c.measure(bl, F12M).ceil() + 24.0;
                                ghost(c, f, ID_UBTN + (k * 2) as Id, Rect::new(r.x + r.w - bw, r.cy() - 15.0, bw, 30.0), bl, ink(0.07), T1, ink(0.11));
                            } else {
                                let by = ay + 6.0;
                                let (l1, l2) = (t!("Отправить сообщение", "Send message", ja: "メッセージを送信", pt: "Enviar mensagem", zh: "发送消息"), t!("Выйти", "Sign out", ja: "サインアウト", pt: "Sair", zh: "注销"));
                                let (w1, w2) = (c.measure(l1, F12M).ceil() + 24.0, c.measure(l2, F12M).ceil() + 24.0);
                                let rr = row.x + row.w;
                                ghost(c, f, ID_UBTN + (k * 2 + 1) as Id, Rect::new(rr - w2, by, w2, 30.0), l2, ink(0.06), T1, ink(0.1));
                                ghost(c, f, ID_UBTN + (k * 2) as Id, Rect::new(rr - w2 - 8.0 - w1, by, w1, 30.0), l1, ink(0.06), T1, ink(0.1));
                            }
                        });
                    });
                    end_ix += u.apps.len();
                } else if is_open {
                    end_ix += u.apps.len();
                }
            }
        });
        self.u_sc = sc;
    }
}
