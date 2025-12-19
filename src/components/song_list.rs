use crate::action::Action;
use crate::components::Component;
use crate::components::audio_player::AudioPlayer;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent};
use easy_msr_api::MSRApiClient;
use easy_msr_api::dto::{AllSongsData, AllSongsItem};
use ratatui::Frame;
use ratatui::layout::{Rect, Size};
use ratatui::style::{Color, Modifier, Style};
use ratatui::{
    prelude::*,
    style::palette::tailwind::{BLUE, GREEN, SLATE},
    symbols,
    text::Line,
    widgets::*,
};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::UnboundedSender;
use tracing::{error, info};

#[derive(Clone, Default)]
pub struct SongList {
    command_tx: Option<UnboundedSender<Action>>,
    song_data: AllSongsData,
    data_loaded: bool,
    selected_idx: Option<usize>,
    audio_player: AudioPlayer,
}

impl SongList {
    pub fn new(audio_player: AudioPlayer) -> Self {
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
                    // info!("{:?}", resp.data);
                    resp.data
                }
            }
            Err(e) => {
                error!("获取失败:{}", e);
                AllSongsData::default()
            }
        }
    }

    pub fn get_selected_song(&self) -> Option<&AllSongsItem> {
        self.selected_idx
            .and_then(|idx| self.song_data.list.get(idx))
    }

    pub fn get_song_data(&self) -> &AllSongsData {
        &self.song_data
    }
}

impl Component for SongList {
    fn register_action_handler(&mut self, tx: UnboundedSender<Action>) -> color_eyre::Result<()> {
        self.command_tx = Some(tx);
        Ok(())
    }

    fn init(&mut self, _area: Size) -> color_eyre::Result<()> {
        if !self.data_loaded {
            self.data_loaded = true;
            let tx = self.command_tx.clone();
            tokio::spawn(async move {
                let data = Self::get_data().await;
                if let Some(tx) = tx {
                    let _ = tx.send(Action::SongsDataLoaded(data));
                }
            });
        }
        Ok(())
    }

    fn handle_key_event(&mut self, key: KeyEvent) -> color_eyre::Result<Option<Action>> {
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => Ok(Some(Action::SelectPrevious)),
            KeyCode::Down | KeyCode::Char('j') => Ok(Some(Action::SelectNext)),
            KeyCode::Home | KeyCode::Char('g') => Ok(Some(Action::SelectFirst)),
            KeyCode::End | KeyCode::Char('G') if key.modifiers.contains(KeyModifiers::SHIFT) => {
                Ok(Some(Action::SelectLast))
            }
            KeyCode::PageUp => {
                todo!()
            }
            KeyCode::PageDown => {
                todo!()
            }
            _ => Ok(None),
        }
    }

    fn handle_mouse_event(&mut self, _mouse: MouseEvent) -> color_eyre::Result<Option<Action>> {
        todo!()
    }

    fn update(&mut self, action: Action) -> color_eyre::Result<Option<Action>> {
        match action.clone() {
            Action::SongsDataLoaded(data) => {
                self.song_data = data;
                if !self.song_data.list.is_empty() {
                    self.selected_idx = Some(0);
                }
            }
            Action::SelectNext => {
                let len = self.song_data.list.len();
                if len == 0 {
                    return Ok(None);
                }
                self.selected_idx = match self.selected_idx {
                    None => Some(0),
                    Some(i) => Some((i + 1) % len),
                };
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
            _ => {}
        }
        // self.audio_player.update(action)?;
        Ok(None)
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) -> color_eyre::Result<()> {
        const TODO_HEADER_STYLE: Style = Style::new().fg(SLATE.c100).bg(BLUE.c800);
        const NORMAL_ROW_BG: Color = SLATE.c950;
        const ALT_ROW_BG_COLOR: Color = SLATE.c900;
        const SELECTED_STYLE: Style = Style::new().bg(SLATE.c800).add_modifier(Modifier::BOLD);
        const TEXT_FG_COLOR: Color = SLATE.c200;
        const PLAYING_STYLE: Style = Style::new().fg(GREEN.c500).add_modifier(Modifier::BOLD);

        let block = Block::new()
            .title(Line::raw("所有歌曲").centered())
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

        StatefulWidget::render(song_list, area, frame.buffer_mut(), &mut list_state);
        Ok(())
    }
}
