use super::Component;
use crate::components::audio_player::AudioPlayer;
use crate::components::song_list::SongList;
use crate::{action::Action, config::Config};
use ratatui::{
    prelude::*,
    style::palette::tailwind::{BLUE, SLATE},
    text::Line,
    widgets::*,
};
use tokio::sync::mpsc::UnboundedSender;
use tracing::error;

#[derive(Default, Clone)]
pub struct Home {
    command_tx: Option<UnboundedSender<Action>>,
    config: Config,
    audio_player: AudioPlayer,
    song_list: SongList,
}

impl Home {
    pub fn new() -> Self {
        let audio_player = AudioPlayer::new();
        let song_list = SongList::new(audio_player.clone());
        Self {
            audio_player,
            song_list,
            ..Self::default()
        }
    }
}

impl Component for Home {
    fn register_action_handler(&mut self, tx: UnboundedSender<Action>) -> color_eyre::Result<()> {
        self.command_tx = Some(tx.clone());
        self.audio_player.register_action_handler(tx.clone())?;
        self.song_list.register_action_handler(tx)?;
        Ok(())
    }

    fn register_config_handler(&mut self, config: Config) -> color_eyre::Result<()> {
        self.config = config.clone();
        self.audio_player.register_config_handler(config.clone())?;
        self.song_list.register_config_handler(config)?;
        Ok(())
    }

    fn init(&mut self, area: Size) -> color_eyre::Result<()> {
        self.audio_player.init(area)?;
        self.song_list.init(area)?;
        Ok(())
    }

    fn update(&mut self, action: Action) -> color_eyre::Result<Option<Action>> {
        match action.clone() {
            Action::Tick => {
                // add any logic here that should run on every tick
            }
            Action::Render => {
                // add any logic here that should run on every render
            }
            // ===== 播放相关Action =====
            Action::Play => {
                let song_list = self.song_list.clone();
                let player = self.audio_player.clone();
                tokio::spawn(async move {
                    if let Some(song) = song_list.get_selected_song() {
                        let _ = player.play_song(song).await;
                    }
                });
            }
            Action::Quit => {
                let player = self.audio_player.clone();
                // 如果一定要用异步，需要确保应用主循环等待这个任务
                tokio::spawn(async move {
                    if let Err(e) = player.close().await {
                        error!("清理音频资源失败: {}", e);
                    }
                });
                // return Ok(Some(Action::Quit))
            }
            _ => {}
        }
        self.audio_player.update(action.clone())?;
        self.song_list.update(action)?;
        Ok(None)
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) -> color_eyre::Result<()> {
        let [list_area, status_area] =
            Layout::vertical([Constraint::Percentage(80), Constraint::Percentage(20)]).areas(area);

        self.song_list.draw(frame, list_area)?;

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

            match (current_id, is_playing) {
                (Some(current_id), is_playing) => {
                    if let Some(song) = self
                        .song_list
                        .get_song_data()
                        .list
                        .iter()
                        .find(|s| s.id == current_id)
                    {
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
            status_area,
        );

        Ok(())
    }
}
