//! ssh and the other programs that run inside a block, on the made-up machine: a login whose remote prompt waits on its last line, the
//! console's repaint after a resize, the remote shell's `clear` and long output, a program that clears its screen, one that draws as a
//! full-screen program without the alternate screen, and where the wheel goes. The streams are what the pseudo console passes on for a
//! real session of Windows' `ssh` (recorded against a Linux sshd), with made-up hosts.
use winrust_ui::frame::Cx;
use winrust_ui::gfx::Rect;

use super::flow::{Row, State};
use super::input::VK_RETURN;
use super::layout::{Metrics, PAD_BOTTOM, layout};
use super::model::OutArea;
use super::states::ssh_login;
use super::tests::{BEL, REPO, T};

const SSH: &str = "ssh root@example.com";
/// The remote prompt, and the column the cursor waits at after it.
const REMOTE: &str = "root@example:~# ";

impl T {
    /// The composer sends `ssh root@example.com`, the shell echoes it and starts it (C), and the server's login comes, ending with the
    /// remote prompt that waits.
    fn login(&mut self) {
        self.enter(SSH);
        self.out(0, &format!("{SSH}\r\n\x1b]133;C{BEL}"));
        let row = self.t.tabs[0].term.lock().unwrap().grid().cursor().0;
        self.out(0, &ssh_login(row));
    }

    /// The last block as it is shown.
    fn last(&self) -> Row {
        self.t.rows_now().pop().unwrap()
    }

    /// The text of a line of the terminal.
    fn line(&self, l: u64) -> String {
        self.t.tabs[0].term.lock().unwrap().line_text(l).unwrap_or_default()
    }

    /// The live screen's rows as text, and the cursor's row.
    fn screen(&self) -> (Vec<String>, usize) {
        let t = self.t.tabs[0].term.lock().unwrap();
        ((0..t.grid().rows()).map(|r| t.grid().row_text(r)).collect(), t.grid().cursor().0)
    }
}

/// What the pseudo console sends to repaint a screen of `rows` rows for `cols` columns after a resize: the size, then every row from
/// the top (the ones under the text erased), then the cursor put back after the remote prompt on `cursor`.
fn repaint(cols: usize, rows: usize, text: &[String], cursor: usize) -> String {
    let mut s = format!("\x1b[?25l\x1b[8;{rows};{cols}t\x1b[H");
    for i in 0..rows {
        s += text.get(i).map_or("", String::as_str);
        s += "\x1b[K";
        if i + 1 < rows {
            s += "\r\n";
        }
    }
    s + &format!("\x1b[{};{}H\x1b[?25h", cursor + 1, REMOTE.len() + 1)
}

#[test]
fn an_ssh_login_ends_its_block_at_the_remote_prompt_without_the_screen_s_untouched_rows_under_it() {
    let mut w = T::blocks();
    w.grid(100, 40);
    w.prompt(REPO);
    w.login();
    assert!(w.t.tabs[0].takeover && !w.t.live_now(), "ssh is used by typing to it, in its block");
    let r = w.last();
    assert_eq!((r.command.as_str(), r.state), (SSH, State::Running));
    assert_eq!(r.lines(), 16, "the login's sixteen lines: none of the twenty-odd blank rows of the screen under the prompt");
    assert!(w.line(r.first).starts_with("Welcome to Ubuntu"));
    assert_eq!(w.line(r.end - 1), REMOTE.trim_end());
    assert_eq!(r.cursor, Some((r.end - 1, REMOTE.len())), "the cursor waits after the remote prompt, on the block's last line");
    // the view that follows the end shows that line: the layout ends with it
    let (items, total) = layout(&w.t.rows_now(), &Metrics { lh: 20.0, cmd_cols: 80 });
    let it = items.last().unwrap();
    assert_eq!(it.shown, 16);
    assert_eq!(total, it.top + it.h + PAD_BOTTOM, "nothing under the block but the view's padding");
    w.t.type_text("apt update", &mut Cx::default());
    assert!(w.written(0).ends_with("apt update"), "what is typed goes to ssh");
}

#[test]
fn a_repaint_for_a_taller_console_read_before_the_grid_grows_leaves_no_blank_rows_in_the_block() {
    // the owner's case: the window grows while ssh waits, and the console's repaint for the new size is read before the window has
    // resized the grid; drawn into the old size it scrolled the screen's blank rows into the history and left the cursor under them
    let mut w = T::blocks();
    w.prompt(REPO);
    w.login();
    let before = (w.last(), w.texts());
    let (text, cursor) = w.screen();
    w.fake.made.lock().unwrap()[0].term.lock().unwrap().asked(100, 45);
    w.out(0, &repaint(100, 45, &text, cursor));
    w.grid(100, 45);
    let after = w.last();
    assert_eq!((after.first, after.end, after.cursor), (before.0.first, before.0.end, before.0.cursor), "the same lines, the cursor after the prompt");
    assert_eq!(w.texts(), before.1);
    assert_eq!(w.line(after.end - 1), REMOTE.trim_end());
}

#[test]
fn the_remote_shell_s_clear_keeps_the_ssh_block_and_what_follows_shows_in_it_until_exit() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.enter("git status");
    w.answer("git status", "On branch main\r\n", 0);
    w.login();
    // `clear` on the server: bash clears the screen and the history, the console passes that on and repaints the screen
    w.t.type_text("clear", &mut Cx::default());
    assert!(w.key(VK_RETURN, false, false));
    w.out(0, "clear\r\n");
    let mut frame = format!("\x1b[?25l\x1b[H\x1b[?25h\x1b[2J\x1b[3J\x1b[?25l{REMOTE}\x1b[K\r\n");
    for i in 1..30 {
        frame += if i + 1 < 30 { "\x1b[K\r\n" } else { "\x1b[K" };
    }
    frame += &format!("\x1b[1;{}H\x1b[?25h", REMOTE.len() + 1);
    w.out(0, &frame);
    let rows = w.t.rows_now();
    assert_eq!(rows.len(), 1, "the blocks before it went, as with `clear` at the shell's prompt");
    assert_eq!((rows[0].command.as_str(), rows[0].state, rows[0].lines()), (SSH, State::Running, 1), "ssh's block stays, cleared");
    assert_eq!(w.line(rows[0].first), REMOTE.trim_end());
    assert!(!w.t.live_now() && w.t.tabs[0].takeover, "still a block that has the keys");
    // a long listing runs through the block, which the view follows down to the prompt after it
    let mut ls = String::from("ls -la /etc\r\ntotal 936\r\n");
    for i in 0..80 {
        ls += &format!("-rw-r--r--   1 root root  {i:4} Nov 28 09:00 file-{i:02}.conf\r\n");
    }
    w.out(0, &format!("{ls}{REMOTE}"));
    let r = w.last();
    assert_eq!(r.lines(), 83, "the prompt and the command, the total, eighty entries, the prompt after them");
    assert_eq!((w.line(r.end - 1), r.cursor), (REMOTE.trim_end().to_owned(), Some((r.end - 1, REMOTE.len()))));
    assert!(w.t.tabs[0].flow.follow);
    // `exit` ends the session: the shell's prompt comes back, and the block keeps what the session showed since the clear
    w.out(0, &format!("exit\r\nlogout\r\n\x1b]0;Windows PowerShell{BEL}\x1b]133;D;0{BEL}"));
    w.prompt(REPO);
    assert!(w.t.tabs[0].ready() && !w.t.live_now());
    let (cmd, text) = w.texts().pop().unwrap();
    assert_eq!((cmd.as_str(), w.last().state), (SSH, State::Ok));
    assert!(text.starts_with("root@example:~# ls -la /etc\ntotal 936\n") && text.ends_with("file-79.conf\nroot@example:~# exit\nlogout"), "{text}");
}

#[test]
fn a_command_that_clears_the_screen_keeps_the_blocks_above_and_shows_what_it_wrote_after() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.enter("git status");
    w.answer("git status", "On branch main\r\nnothing to commit\r\n", 0);
    w.enter("cargo watch -c");
    w.out(0, &format!("cargo watch -c\r\n\x1b]133;C{BEL}[Running 'cargo check']\r\n"));
    // `-c` clears the screen before each run, without the alternate screen; the cursor stays where it was, below the blank rows
    w.out(0, "\x1b[2J    Finished `dev` profile in 0.4s\r\n");
    let t = w.texts();
    assert_eq!(t[0].1, "On branch main\nnothing to commit", "its lines went to the history with the screen, not blank");
    assert_eq!(t[1].1, "    Finished `dev` profile in 0.4s", "the running block shows what came after its clear, not the rows the clear left above it");
    assert!(!w.t.live_now());
}

#[test]
fn a_program_that_draws_above_its_output_takes_the_pane_and_its_last_screen_stays_as_its_block() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.enter("git status");
    w.answer("git status", "On branch main\r\n", 0);
    w.enter("menu.cmd");
    w.out(0, &format!("menu.cmd\r\n\x1b]133;C{BEL}"));
    // what the console sends for a program that clears with the console's API (`cls`) and writes a menu at the top
    let mut frame = String::from("\x1b[?25l\x1b[H");
    for i in 0..30 {
        frame += if i + 1 < 30 { "\x1b[K\r\n" } else { "\x1b[K" };
    }
    frame += "\x1b[1;1H1) Build\r\n2) Quit\r\nChoice: \x1b[?25h";
    w.out(0, &frame);
    assert!(w.t.live_now(), "the screen it draws is shown as the live grid, with the strip that says what runs");
    assert_eq!((w.t.tabs[0].live_floor(), w.t.top_line()), (0, 0), "the whole screen, from its top");
    assert_eq!(w.t.tabs[0].running().as_deref(), Some("menu.cmd"));
    w.t.type_text("2", &mut Cx::default());
    assert!(w.written(0).ends_with("menu.cmd\r2"), "what is typed is the program's");
    // it ends: the blocks come back, its own the screen it left, the block above without the lines the menu drew over
    w.out(0, &format!("\r\n\x1b]133;D;0{BEL}"));
    w.prompt(REPO);
    assert!(!w.t.live_now() && w.t.tabs[0].ready());
    let t = w.texts();
    assert_eq!(t[1], ("menu.cmd".to_owned(), "1) Build\n2) Quit\nChoice:".to_owned()));
    assert_eq!(t[0], ("git status".to_owned(), String::new()), "its line was drawn over: not shown twice");
}

#[test]
fn a_scroll_region_takes_the_pane_as_the_live_grid_until_the_program_ends() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.enter("status-tail");
    w.out(0, &format!("status-tail\r\n\x1b]133;C{BEL}\x1b[1;29r\x1b[30;1Hstatus: ok\x1b[29;1Hline 1\r\n"));
    assert!(w.t.live_now(), "a status line that stays while the rest scrolls is a screen's layout");
    w.out(0, &format!("\x1b[r\x1b[30;1H\r\n\x1b]133;D;0{BEL}"));
    w.prompt(REPO);
    assert!(!w.t.live_now() && w.t.tabs[0].ready());
    assert!(w.texts()[0].1.contains("status: ok"));
}

#[test]
fn a_repl_that_writes_line_by_line_stays_in_its_block() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.enter("python");
    w.out(0, &format!("python\r\n\x1b]133;C{BEL}Python 3.12.1\r\n>>> "));
    w.t.type_text("print(1)", &mut Cx::default());
    w.out(0, "print(1)\r\n1\r\n>>> ");
    assert!(!w.t.live_now() && w.t.tabs[0].takeover);
    let r = w.last();
    assert_eq!((w.texts()[0].1.as_str(), r.cursor), ("Python 3.12.1\n>>> print(1)\n1\n>>>", Some((r.end - 1, 4))));
}

#[test]
fn the_wheel_scrolls_the_blocks_over_a_running_block_and_goes_to_the_program_only_when_it_asked_for_the_mouse() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.login();
    w.t.geo.bcell = (8.0, 20.0);
    {
        // what the last frame left: the blocks taller than the view, and the view at their end
        let f = &mut w.t.tabs[0].flow;
        f.scroll.set_extent(2_000.0, 500.0);
        f.scroll.area = Rect::new(0.0, 46.0, 1_000.0, 500.0);
        f.scroll.scroll_to(f32::MAX, 0);
        f.scroll.settle();
    }
    let sent = w.written(0);
    let end = w.t.tabs[0].flow.scroll.target();
    w.t.wheel(300.0, 300.0, 1.0, false, false, &mut Cx::default());
    assert!(w.t.tabs[0].flow.scroll.target() < end && !w.t.tabs[0].flow.follow, "the view goes up, and stays there while ssh writes");
    assert_eq!(w.written(0), sent, "ssh got nothing");
    // a program in the session asks for the mouse: over its output the wheel is its own, at the cell of its screen
    w.out(0, "\x1b[?1000h\x1b[?1006h");
    let r = w.last();
    w.t.geo.keys = vec![r.key];
    w.t.geo.outs = vec![Some(OutArea { r: Rect::new(46.0, 100.0, 800.0, r.lines() as f32 * 20.0), first: r.first, lines: r.lines() })];
    let (x, y) = (46.0 + 4.0 * 8.0 + 1.0, 100.0 + (r.lines() - 1) as f32 * 20.0 + 5.0);
    let row = w.screen().1;
    w.t.wheel(x, y, 1.0, false, false, &mut Cx::default());
    assert!(w.written(0).ends_with(&format!("\x1b[<64;5;{}M", row + 1)), "{:?}", w.written(0));
    // with Shift held, or off its output, the blocks scroll as ever
    let at = w.t.tabs[0].flow.scroll.target();
    w.t.wheel(x, y, 1.0, false, true, &mut Cx::default());
    w.t.wheel(300.0, 60.0, 1.0, false, false, &mut Cx::default());
    assert!(w.t.tabs[0].flow.scroll.target() < at);
}

#[test]
fn the_wheel_scrolls_the_history_above_a_screen_program_s_grid_unless_it_asked_for_the_mouse() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.enter("seq 60");
    w.answer("seq 60", &(0..60).map(|i| format!("{i}\r\n")).collect::<String>(), 0);
    w.enter("menu.cmd");
    w.out(0, &format!("menu.cmd\r\n\x1b]133;C{BEL}\x1b[1;1H1) Build\x1b[K\r\n2) Quit\x1b[K\r\nChoice: "));
    assert!(w.t.live_now());
    let sent = w.written(0);
    w.t.wheel(100.0, 100.0, 1.0, false, false, &mut Cx::default());
    assert_eq!((w.t.tabs[0].scroll, w.written(0)), (3, sent), "back into the history above the screen; the program got nothing");
    w.t.wheel(100.0, 100.0, -1.0, false, false, &mut Cx::default());
    assert_eq!(w.t.tabs[0].scroll, 0);
    w.out(0, "\x1b[?1000h\x1b[?1006h");
    w.t.wheel(100.0, 100.0, 1.0, false, false, &mut Cx::default());
    assert!(w.written(0).ends_with("M") && w.written(0).contains("\x1b[<64;"), "now the program has the wheel");
    assert_eq!(w.t.tabs[0].scroll, 0);
}

#[test]
fn the_ssh_state_of_the_render_waits_at_the_remote_prompt_with_no_blank_rows() {
    let mut t = super::demo::build("ssh");
    t.fit(120, 36);
    let script = t.script.take().unwrap();
    script(&mut t);
    let tab = t.tab().unwrap();
    assert!(tab.takeover && !t.live_now());
    let r = t.rows_now().pop().unwrap();
    let term = tab.term.lock().unwrap();
    assert_eq!((r.command.as_str(), r.lines()), (SSH, 18), "the login and `uptime`");
    assert_eq!(term.line_text(r.end - 1).as_deref(), Some(REMOTE.trim_end()));
    assert_eq!(r.cursor, Some((r.end - 1, REMOTE.len())));
}
