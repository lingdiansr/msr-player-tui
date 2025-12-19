use crate::action::Action;
use crate::components::Component;
use crate::components::audio_player::AudioPlayer;
use crate::components::song_list::SongList;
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
use tokio::sync::mpsc::UnboundedSender;
use tracing::info;

#[derive(Default, Clone)]
pub struct PlayBar {
    command_tx: Option<UnboundedSender<Action>>,
    config: Config,
    audio_player: AudioPlayer,
    song_list: SongList,
}

impl PlayBar {
    pub fn new(audio_player: AudioPlayer, song_list: SongList) -> Self {
        Self {
            audio_player,
            song_list,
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
            KeyCode::Enter => Ok(Some(Action::Play)),
            KeyCode::Char(' ') => {
                info!("play_bar");
                Ok(Some(Action::TogglePlay))
            }
            KeyCode::Char('p') => Ok(Some(Action::Pause)),
            KeyCode::Char('s') => Ok(Some(Action::Stop)),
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
            let current_id = self
                .audio_player
                .get_playback_state()
                .current_song_id
                .try_lock()
                .ok()
                .and_then(|guard| guard.clone());

            let is_playing = self
                .audio_player
                .get_playback_state()
                .is_playing
                .try_lock()
                .ok()
                .map(|guard| *guard)
                .unwrap_or(false);
            info!("{:?}", current_id);
            info!("{:?}", self.song_list.get_song_data());
            match (current_id, is_playing) {
                (Some(current_id), is_playing) => {
                    if let Some(song) = self.song_list.get_song_data().list.iter().find(|s| {
                        info!("{}", s.id);
                        info!("{}", current_id);
                        s.id == current_id
                    }) {
                        let play_status = if is_playing { "正在播放" } else { "暂停" };
                        let artists = song.artists.join(", ");
                        format!("{}\n{} - {}", play_status, song.name, artists)
                    } else {
                        "播放失败".to_string()
                    }
                }
                (None, _) => "未播放".to_string(),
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
