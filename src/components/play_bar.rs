use crate::action::{Action, PlayAction};
use crate::components::Component;
use crate::components::home::PlaybackState;
use crate::config::Config;
use crossterm::event::{KeyCode, KeyEvent, MouseEvent};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::{
    prelude::*,
    style::palette::tailwind::{BLUE, SLATE},
    text::Line,
    widgets::*,
};
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::{Mutex, MutexGuard, TryLockError};
use tracing::{debug, info};

#[derive(Default, Clone)]
pub struct PlayBar {
    command_tx: Option<UnboundedSender<Action>>,
    config: Config,
    // audio_player: AudioPlayer,
    // song_list: SongList,
    playback_state: Arc<Mutex<PlaybackState>>,
}

impl PlayBar {
    pub fn new(playback_state: Arc<Mutex<PlaybackState>>) -> Self {
        Self {
            playback_state,
            // audio_player,
            // song_list,
            ..Self::default()
        }
    }
}

impl Component for PlayBar {
    fn register_action_handler(&mut self, tx: UnboundedSender<Action>) -> color_eyre::Result<()> {
        self.command_tx = Some(tx);
        Ok(())
    }

    fn register_config_handler(&mut self, config: Config) -> color_eyre::Result<()> {
        self.config = config;
        Ok(())
    }

    // fn init(&mut self, area: Size) -> color_eyre::Result<()> {
    //     todo!()
    // }

    fn handle_key_event(&mut self, key: KeyEvent) -> color_eyre::Result<Option<Action>> {
        match key.code {
            // KeyCode::Enter => Ok(Some(Action::Play)),
            KeyCode::Char(' ') => {
                // info!("play_bar");
                debug!("Go Action:{}", Action::PlayAction(PlayAction::TogglePlay));
                Ok(Some(Action::PlayAction(PlayAction::TogglePlay)))
            }
            // KeyCode::Char('p') => Ok(Some(Action::Pause)),
            KeyCode::Char('s') => Ok(Some(Action::PlayAction(PlayAction::Stop))),
            _ => Ok(None),
        }
    }

    fn handle_mouse_event(&mut self, mouse: MouseEvent) -> color_eyre::Result<Option<Action>> {
        todo!()
    }

    fn update(&mut self, action: Action) -> color_eyre::Result<Option<Action>> {
        match action {
            _ => {}
        }
        // self.audio_player.update(action.clone())?;
        // self.song_list.update(action)?;
        Ok(None)
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) -> color_eyre::Result<()> {
        const TODO_HEADER_STYLE: Style = Style::new().fg(SLATE.c100).bg(BLUE.c800);
        const NORMAL_ROW_BG: Color = SLATE.c950;
        const TEXT_FG_COLOR: Color = SLATE.c200;

        let status_text = {
            let (current_song, is_playing) = match self.playback_state.try_lock() {
                Ok(playback_guard) => {
                    let current_song = playback_guard
                        .current_song
                        .try_lock()
                        .ok()
                        .and_then(|guard| guard.clone());
                    let is_playing = playback_guard
                        .is_playing
                        .try_lock()
                        .ok()
                        .map(|guard| *guard)
                        .unwrap_or(false);
                    (current_song, is_playing)
                }
                Err(_) => (None, false),
            };

            // let current_id = self
            //     .audio_player
            //     .get_playback_state()
            //     .current_song_id
            //     .try_lock()
            //     .ok()
            //     .and_then(|guard| guard.clone());
            // let is_playing = self
            //     .audio_player
            //     .get_playback_state()
            //     .is_playing
            //     .try_lock()
            //     .ok()
            //     .map(|guard| *guard)
            //     .unwrap_or(false);

            // info!("{:?}", current_song);
            // info!("{:?}", self.song_list.get_song_data());
            match (current_song, is_playing) {
                // 直接从 current_song 读取信息，无需遍历 SongList
                (Some(song), true) => {
                    let artists = song.artists.join(", ");
                    format!("正在播放\n{} - {}", song.name, artists)
                }
                (Some(song), false) => {
                    let artists = song.artists.join(", ");
                    format!("已暂停\n{} - {}", song.name, artists)
                }
                (None, _) => "未播放".to_string(),
                // (Some(current_song), is_playing) => {
                //
                //     if let Some(song) = self.song_list.get_song_data().list.iter().find(|s| {
                //         info!("{}", s.id);
                //         info!("{:?}", current_song);
                //         s.id == current_song
                //     }) {
                //         let play_status = if is_playing { "正在播放" } else { "暂停" };
                //         let artists = song.artists.join(", ");
                //         format!("{}\n{} - {}", play_status, song.name, artists)
                //     } else {
                //         "播放失败".to_string()
                //     }
                // }
                // (None, _) => "未播放".to_string(),
            }
        };

        let status_block = Block::new()
            .title(Line::raw("播放").centered())
            .borders(Borders::ALL)
            .border_style(TODO_HEADER_STYLE)
            .bg(NORMAL_ROW_BG);
        frame.render_widget(
            Paragraph::new(status_text)
                .block(status_block)
                .fg(TEXT_FG_COLOR)
                .centered()
                .wrap(Wrap { trim: false }),
            area,
        );
        Ok(())
    }
}
