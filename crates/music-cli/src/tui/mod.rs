//! 交互式终端播放器。

mod app;
mod ui;

use crate::app::platforms_for;
use anyhow::Result;
use app::{App, AppEvent};
use crossterm::event::{self, Event, KeyEventKind};
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use crossterm::{cursor, execute};
use music_core::{PlatformId, Quality};
use music_player::play::AudioPlayer;
use music_store::persist as session_store;
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use std::io::{self, Stdout};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tokio::sync::mpsc;

/// TUI 启动参数。
pub struct TuiOptions {
    pub initial_query: Option<String>,
    pub quality: Quality,
    pub order: Vec<PlatformId>,
    /// `--only` 指定的硬过滤平台；同时用于锁定 TUI 的全局作用域。
    pub only: Option<PlatformId>,
    pub kugou_live: bool,
}

/// 打开 TUI 并运行到用户退出。
pub async fn run(options: TuiOptions) -> Result<()> {
    let platforms = Arc::new(platforms_for(options.kugou_live)?);

    let mut terminal = init_terminal()?;
    let _guard = TerminalGuard;

    let player = AudioPlayer::new();
    let (tx, mut rx) = mpsc::unbounded_channel();
    spawn_input(tx.clone());

    let session_path = session_store::default_session_path();
    let mut app = App::new(platforms, player, options);
    app.set_session_path(session_path.clone());
    if let Some(path) = &session_path {
        match session_store::load_from(path) {
            Ok(Some(session)) => app.restore_session(session, &tx),
            Ok(None) => {}
            Err(error) => app.log(format!("读取上次播放失败: {error:#}")),
        }
    }
    app.bootstrap(&tx);

    let mut ticker = tokio::time::interval(Duration::from_millis(80));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    let result = loop {
        tokio::select! {
            event = rx.recv() => {
                let Some(event) = event else { break Ok(()) };
                app.handle_event(event, &tx);
            }
            _ = ticker.tick() => app.tick(&tx),
        }

        if app.should_quit() {
            break Ok(());
        }
        if app.needs_redraw() {
            if let Err(error) = terminal.draw(|frame| ui::draw(frame, &app)) {
                break Err(error.into());
            }
            app.mark_drawn();
        }
    };

    app.persist_session();
    let _ = terminal.show_cursor();
    result
}

type Backend = CrosstermBackend<Stdout>;

fn init_terminal() -> Result<Terminal<Backend>> {
    enable_raw_mode()?;
    execute!(io::stdout(), EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;
    terminal.hide_cursor()?;
    Ok(terminal)
}

/// 保证 panic 或提前返回时终端能恢复。
struct TerminalGuard;

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        // 连光标一起恢复：panic 路径不会走到 `run` 末尾的 `show_cursor`。
        let _ = execute!(io::stdout(), LeaveAlternateScreen, cursor::Show);
    }
}

fn spawn_input(tx: mpsc::UnboundedSender<AppEvent>) {
    thread::Builder::new()
        .name("music-tui-input".into())
        .spawn(move || loop {
            match event::poll(Duration::from_millis(200)) {
                Ok(true) => match event::read() {
                    Ok(Event::Key(key)) if key.kind == KeyEventKind::Press => {
                        if tx.send(AppEvent::Key(key)).is_err() {
                            break;
                        }
                    }
                    Ok(Event::Resize(_, _)) => {
                        if tx.send(AppEvent::Resize).is_err() {
                            break;
                        }
                    }
                    Ok(_) => {}
                    Err(_) => break,
                },
                Ok(false) => {}
                Err(_) => break,
            }
        })
        .expect("创建终端输入线程失败");
}
