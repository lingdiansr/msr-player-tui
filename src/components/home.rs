use super::Component;
use crate::components::audio_player::AudioPlayer;
use crate::components::play_bar::PlayBar;
use crate::components::song_list::SongList;
use crate::{action::Action, config::Config};
use crossterm::event::KeyEvent;
use easy_msr_api::dto::AllSongsItem;
use ratatui::prelude::*;
use rodio::{OutputStream, Sink};
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio::sync::mpsc::UnboundedSender;

#[derive(Clone, Default)]
pub struct PlaybackState {
    pub stream: Arc<Mutex<Option<OutputStream>>>, // 音频输出流
    pub sink: Arc<Mutex<Option<Sink>>>,           // 播放槽
    pub current_song: Arc<Mutex<Option<AllSongsItem>>>, // 当前播放歌曲id
    pub is_playing: Arc<Mutex<bool>>,             // 是否正在播放
}

#[derive(Default, Clone)]
pub struct Home {
    command_tx: Option<UnboundedSender<Action>>,
    config: Config,
    #[allow(dead_code)]
    playback_state: Arc<Mutex<PlaybackState>>,
    audio_player: AudioPlayer,
    song_list: SongList,
    play_bar: PlayBar,
}

impl Home {
    pub fn new() -> Self {
        let playback_state = Arc::new(Mutex::new(PlaybackState::default()));
        let audio_player = AudioPlayer::new(playback_state.clone());
        let song_list = SongList::new(playback_state.clone());
        let play_bar = PlayBar::new(playback_state.clone());
        Self {
            playback_state,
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

    fn handle_key_event(&mut self, key: KeyEvent) -> color_eyre::Result<Option<Action>> {
        // 1. 优先传递给 PlayBar（播放控制快捷键：空格/s/Enter 等）
        if let Some(action) = self.play_bar.handle_key_event(key.clone())? {
            return Ok(Some(action));
        }

        // 2. PlayBar 未处理，传递给 SongList（列表操作快捷键：上下/j/k/PageUp 等）
        if let Some(action) = self.song_list.handle_key_event(key.clone())? {
            return Ok(Some(action));
        }

        // 3. SongList 未处理，传递给 AudioPlayer（若有音频专属快捷键）
        if let Some(action) = self.audio_player.handle_key_event(key)? {
            return Ok(Some(action));
        }

        // 4. 所有子组件都未处理，返回 None
        Ok(None)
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
            Action::ListAction(sub_action) => {
                self.song_list.update(Action::ListAction(sub_action))?;
                return Ok(None);
            }
            // Action::Quit => {
            //     let player = self.audio_player.clone();
            //     // 如果一定要用异步，需要确保应用主循环等待这个任务
            //     tokio::spawn(async move {
            //         if let Err(e) = player.close().await {
            //             error!("清理音频资源失败: {}", e);
            //         }
            //     });
            //     // return Ok(Some(Action::Quit))
            // }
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
