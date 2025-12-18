use super::Component;
use crate::components::audio_player::AudioPlayer;
use crate::{action::Action, config::Config};
use easy_msr_api::MSRApiClient;
use easy_msr_api::dto::AllSongsData;
use ratatui::{
    prelude::*,
    style::palette::tailwind::{BLUE, GREEN, SLATE},
    symbols,
    text::Line,
    widgets::*,
};
use tokio::sync::mpsc::UnboundedSender;
use tracing::{error, info};

#[derive(Default, Clone)]
pub struct Home {
    command_tx: Option<UnboundedSender<Action>>,
    config: Config,
    song_data: AllSongsData,
    data_loaded: bool,
    selected_idx: Option<usize>,

    audio_player: AudioPlayer,
}

impl Home {
    pub fn new() -> Self {
        let cache_dir = crate::config::get_cache_dir().join("song_cache");
        if !cache_dir.exists() {
            let _ = std::fs::create_dir_all(&cache_dir);
        }

        let audio_player = AudioPlayer::new();
        Self {
            audio_player,
            ..Self::default()
        }
    }

    async fn get_data() -> AllSongsData {
        let msr_api_client = MSRApiClient::new();
        match msr_api_client.get_all_songs().await {
            Ok(resp) => {
                if resp.code != 0 {
                    error!("获取失败，HTTP code:{}", resp.code);
                    AllSongsData::default()
                } else {
                    info!("成功获取{}首歌曲", resp.data.list.len());
                    info!("{:?}", resp.data);
                    resp.data
                }
            }
            Err(e) => {
                error!("获取失败:{}", e);
                AllSongsData::default()
            }
        }
    }
}

impl Component for Home {
    fn register_action_handler(&mut self, tx: UnboundedSender<Action>) -> color_eyre::Result<()> {
        self.command_tx = Some(tx.clone());
        self.audio_player.register_action_handler(tx)?;
        Ok(())
    }

    fn register_config_handler(&mut self, config: Config) -> color_eyre::Result<()> {
        self.config = config.clone();
        self.audio_player.register_config_handler(config)?;
        Ok(())
    }

    fn init(&mut self, area: Size) -> color_eyre::Result<()> {
        if !self.data_loaded {
            self.data_loaded = true;
            let tx = self.command_tx.clone();
            tokio::spawn(async move {
                let data = Home::get_data().await;
                if let Some(tx) = tx {
                    let _ = tx.send(Action::SongsDataLoaded(data));
                }
            });
        }
        self.audio_player.init(area)?;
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
            Action::SongsDataLoaded(data) => {
                self.song_data = data;
                if !self.song_data.list.is_empty() {
                    self.selected_idx = Some(0); // 默认选中第一首
                }
            }
            // ===== 播放相关Action =====
            Action::SelectNext => {
                let len = self.song_data.list.len();
                if len == 0 {
                    return Ok(None);
                }
                self.selected_idx = match self.selected_idx {
                    None => Some(0),
                    Some(i) => Some((i + 1) % len),
                }
            }
            Action::SelectPrevious => {
                let len = self.song_data.list.len();
                if len == 0 {
                    return Ok(None);
                }
                self.selected_idx = match self.selected_idx {
                    None => Some(len - 1),
                    Some(0) => Some(len - 1),
                    Some(i) => Some(i - 1),
                };
            }
            Action::SelectFirst => {
                if !self.song_data.list.is_empty() {
                    self.selected_idx = Some(0);
                }
            }
            Action::SelectLast => {
                let len = self.song_data.list.len();
                if len > 0 {
                    self.selected_idx = Some(len - 1);
                }
            }
            Action::SelectNone => {
                self.selected_idx = None;
            }
            Action::Play => {
                if let Some(idx) = self.selected_idx {
                    let home = self.clone();
                    let player = self.audio_player.clone();
                    tokio::spawn(async move {
                        if let Some(song) = home.song_data.list.get(idx) {
                            let _ = player.play_song(song).await;
                        }
                    });
                }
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
        self.audio_player.update(action)?;
        Ok(None)
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) -> color_eyre::Result<()> {
        let [list_area, status_area] =
            Layout::vertical([Constraint::Percentage(80), Constraint::Percentage(20)]).areas(area);

        const TODO_HEADER_STYLE: Style = Style::new().fg(SLATE.c100).bg(BLUE.c800);
        const NORMAL_ROW_BG: Color = SLATE.c950;
        const ALT_ROW_BG_COLOR: Color = SLATE.c900;
        const SELECTED_STYLE: Style = Style::new().bg(SLATE.c800).add_modifier(Modifier::BOLD);
        const TEXT_FG_COLOR: Color = SLATE.c200;
        const PLAYING_STYLE: Style = Style::new().fg(GREEN.c500).add_modifier(Modifier::BOLD);

        let block = Block::new()
            .title(Line::raw("Song List").centered())
            .borders(Borders::ALL)
            .border_set(symbols::border::EMPTY)
            .border_style(TODO_HEADER_STYLE)
            .bg(NORMAL_ROW_BG);

        let song_items: Vec<ListItem> = self
            .song_data
            .list
            .iter()
            .enumerate()
            .map(|(idx, song)| {
                // 奇偶行不同色
                let bg_color = if idx % 2 == 0 {
                    NORMAL_ROW_BG
                } else {
                    ALT_ROW_BG_COLOR
                };

                let line = match self
                    .audio_player
                    .get_playback_state()
                    .current_song_id
                    .try_lock()
                {
                    Ok(guard) => {
                        if let Some(current_id) = &*guard {
                            if current_id == &song.id {
                                Line::styled(format!("▶ {}", song.name), PLAYING_STYLE)
                            } else {
                                Line::styled(song.name.clone(), TEXT_FG_COLOR)
                            }
                        } else {
                            Line::styled(song.name.clone(), TEXT_FG_COLOR)
                        }
                    }
                    Err(_) => Line::styled(song.name.clone(), TEXT_FG_COLOR),
                };

                ListItem::new(line).bg(bg_color)
            })
            .collect();

        let mut list_state = ListState::default();
        if let Some(idx) = self.selected_idx {
            list_state.select(Some(idx)); //
        }

        let song_list = List::new(song_items)
            .block(block)
            .highlight_style(SELECTED_STYLE)
            .highlight_symbol("> ")
            .highlight_spacing(HighlightSpacing::Always);

        StatefulWidget::render(song_list, list_area, frame.buffer_mut(), &mut list_state);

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
                    if let Some(song) = self.song_data.list.iter().find(|s| s.id == current_id) {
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
