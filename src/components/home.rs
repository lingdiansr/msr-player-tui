use super::Component;
use crate::components::audio_player::AudioPlayer;
use crate::components::play_bar::PlayBar;
use crate::components::song_list::SongList;
use crate::{action::Action, config::Config};
use ratatui::prelude::*;
use tokio::sync::mpsc::UnboundedSender;
use tracing::error;

#[derive(Default, Clone)]
pub struct Home {
    command_tx: Option<UnboundedSender<Action>>,
    config: Config,
    audio_player: AudioPlayer,
    song_list: SongList,
    play_bar: PlayBar,
}

impl Home {
    pub fn new() -> Self {
        let audio_player = AudioPlayer::new();
        let song_list = SongList::new(audio_player.clone());
        let play_bar = PlayBar::new(audio_player.clone(), song_list.clone());
        Self {
            audio_player,
            song_list,
            play_bar,
            ..Self::default()
        }
    }
}

impl Component for Home {
    fn register_action_handler(&mut self, tx: UnboundedSender<Action>) -> color_eyre::Result<()> {
        self.command_tx = Some(tx.clone());
        self.audio_player.register_action_handler(tx.clone())?;
        self.song_list.register_action_handler(tx.clone())?;
        self.play_bar.register_action_handler(tx)?;
        Ok(())
    }

    fn register_config_handler(&mut self, config: Config) -> color_eyre::Result<()> {
        self.config = config.clone();
        self.audio_player.register_config_handler(config.clone())?;
        self.song_list.register_config_handler(config.clone())?;
        self.play_bar.register_config_handler(config)?;
        Ok(())
    }

    fn init(&mut self, area: Size) -> color_eyre::Result<()> {
        self.audio_player.init(area)?;
        self.song_list.init(area)?;
        self.play_bar.init(area)?;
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
        self.song_list.update(action.clone())?;
        self.play_bar.update(action)?;
        Ok(None)
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) -> color_eyre::Result<()> {
        let [list_area, status_area] =
            Layout::vertical([Constraint::Percentage(80), Constraint::Percentage(20)]).areas(area);

        self.song_list.draw(frame, list_area)?;

        self.play_bar.draw(frame, status_area)?;

        Ok(())
    }
}
