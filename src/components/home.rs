use super::Component;
use crate::{action::Action, config::Config};
use easy_msr_api::MSRApiClient;
use easy_msr_api::dto::{AllSongsData, AllSongsItem};
use ratatui::{
    prelude::*,
    style::palette::tailwind::{BLUE, GREEN, SLATE},
    symbols,
    text::Line,
    widgets::*,
};
use rodio::{Decoder, OutputStream, OutputStreamBuilder, Sink};
use std::io::BufReader;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tokio::fs;
use tokio::io::AsyncWriteExt;
use tokio::sync::Mutex;
use tokio::sync::mpsc::UnboundedSender;
use tracing::{error, info, warn};

const CACHE_MAX_SIZE_MB: u64 = 500; // 缓存最大500MB
const CACHE_MAX_AGE_DAYS: u32 = 7; // 缓存最长保存7天
#[derive(Clone, Default)]
struct PlaybackState {
    stream: Arc<Mutex<Option<OutputStream>>>,    // 音频输出流
    sink: Arc<Mutex<Option<Sink>>>,              // 播放槽
    current_song_id: Arc<Mutex<Option<String>>>, // 当前播放歌曲id
    is_playing: Arc<Mutex<bool>>,                // 是否正在播放
}

#[derive(Default, Clone)]
pub struct Home {
    command_tx: Option<UnboundedSender<Action>>,
    config: Config,
    song_data: AllSongsData,
    data_loaded: bool,
    selected_idx: Option<usize>,
    playback_state: PlaybackState,
    cache_dir: PathBuf, // 歌曲缓存目录
}

impl Home {
    pub fn new() -> Self {
        let cache_dir = crate::config::get_data_dir().join("song_cache");
        if !cache_dir.exists() {
            let _ = std::fs::create_dir_all(&cache_dir);
        }

        Self {
            cache_dir,
            playback_state: PlaybackState::default(),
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
    async fn get_source_url(id: String) -> String {
        let msr_api_client = MSRApiClient::new();
        match msr_api_client.get_song(id.clone()).await {
            Ok(resp) => {
                if resp.code != 0 {
                    error!("获取{}播放链接失败{}", id, resp.code);
                    String::new()
                } else {
                    let source_url = resp.data.source_url.unwrap_or_default();
                    info!("获取{}播放链接成功:{}", id, source_url);
                    source_url
                }
            }
            Err(e) => {
                error!("获取失败{}", e);
                String::new()
            }
        }
    }

    fn get_song_cache_path(&self, song_id: &str) -> PathBuf {
        self.cache_dir.join(format!("{}.cache", song_id))
    }
    async fn download_song(&self, song_id: &str, url: &str) -> color_eyre::Result<PathBuf> {
        let cache_path = self.get_song_cache_path(song_id);

        if let Ok(metadata) = fs::metadata(&cache_path).await {
            if metadata.len() > 1024 * 100 {
                // 100KB\u4ee5\u4e0a
                info!("歌曲{}缓存已存在，无需重新下载", song_id);
                return Ok(cache_path);
            }
        }

        info!("开始缓存歌曲{}到{:?}", song_id, cache_path);
        let mut response = reqwest::get(url).await?;
        let mut file = tokio::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&cache_path)
            .await?;

        let mut buffer = Vec::with_capacity(8 * 1024);
        let mut downloaded_size = 0u64;

        while let Some(chunk) = response.chunk().await? {
            let chunk_size = chunk.len() as u64;
            buffer.extend_from_slice(&chunk);
            downloaded_size += chunk_size;

            // \u7f13\u51b2\u5199\u5165
            if buffer.len() >= 8 * 1024 {
                file.write_all(&buffer).await?;
                buffer.clear();
            }
        }

        // \u5199\u5165\u5269\u4f59\u6570\u636e
        if !buffer.is_empty() {
            file.write_all(&buffer).await?;
        }

        // \u786e\u4fdd\u6570\u636e\u5b8c\u5168\u843d\u76d8\u5e76\u5173\u95ed\u6587\u4ef6
        file.flush().await?;
        drop(file);

        info!("歌曲{}缓存完成或达到播放阈值", song_id);
        Ok(cache_path)
    }
    async fn init_playback(&self) -> color_eyre::Result<()> {
        let playback = self.playback_state.clone();
        let mut stream_guard = playback.stream.lock().await;
        let mut sink_guard = playback.sink.lock().await;

        // \u5982\u679c\u672a\u521d\u59cb\u5316\u64ad\u653e\u7ec4\u4ef6\uff0c\u521b\u5efa\u65b0\u7684
        if stream_guard.is_none() || sink_guard.is_none() {
            let stream = OutputStreamBuilder::open_default_stream()?;
            let sink = Sink::connect_new(stream.mixer());

            *stream_guard = Some(stream);
            *sink_guard = Some(sink);

            info!("连接播放设备成功");
        }

        Ok(())
    }
    async fn play_song(&self, song: &AllSongsItem) -> color_eyre::Result<()> {
        // 1. \u505c\u6b62\u5f53\u524d\u64ad\u653e\uff08\u5982\u679c\u6709\uff09
        self.stop_playback().await?;

        // 2. \u83b7\u53d6\u64ad\u653e\u94fe\u63a5
        let song_id = &song.id;
        let url = Home::get_source_url(song_id.clone()).await;
        if url.is_empty() {
            error!("{}播放链接为空", song_id);
            return Err(color_eyre::eyre::eyre!("无播放链接"));
        }

        // 3. \u4e0b\u8f7d\u7f13\u5b58
        let cache_path = self.download_song(song_id, &url).await?;

        // 4. \u521d\u59cb\u5316\u64ad\u653e\u7ec4\u4ef6
        self.init_playback().await?;

        // 5. \u52a0\u8f7d\u5e76\u64ad\u653e
        let cache_path_clone = cache_path.clone();
        let source = tokio::task::spawn_blocking(move || {
            let file = std::fs::File::open(&cache_path_clone).unwrap();
            let reader = BufReader::new(file);
            Decoder::new(reader)
        })
        .await??;

        let mut sink_guard = self.playback_state.sink.lock().await;
        let mut current_id_guard = self.playback_state.current_song_id.lock().await;
        let mut is_playing_guard = self.playback_state.is_playing.lock().await;

        if let Some(sink) = sink_guard.as_mut() {
            sink.append(source);
            sink.play();
            *current_id_guard = Some(song_id.clone());
            *is_playing_guard = true;
            info!("正在播放{} - {:?}", song.name, song.artists);
        } else {
            return Err(color_eyre::eyre::eyre!("播放失败！"));
        }

        Ok(())
    }
    // \u65b0\u589e\uff1a\u6682\u505c\u64ad\u653e
    async fn pause_playback(&self) -> color_eyre::Result<()> {
        let mut sink_guard = self.playback_state.sink.lock().await;
        let mut is_playing_guard = self.playback_state.is_playing.lock().await;

        if let Some(sink) = sink_guard.as_mut() {
            if *is_playing_guard {
                sink.pause();
                *is_playing_guard = false;
                info!("暂停播放");
            }
        }

        Ok(())
    }

    // \u65b0\u589e\uff1a\u505c\u6b62\u64ad\u653e
    async fn stop_playback(&self) -> color_eyre::Result<()> {
        let mut sink_guard = self.playback_state.sink.lock().await;
        let mut current_id_guard = self.playback_state.current_song_id.lock().await;
        let mut is_playing_guard = self.playback_state.is_playing.lock().await;

        if let Some(sink) = sink_guard.as_mut() {
            sink.stop();
            sink.clear(); // \u6e05\u7a7a\u64ad\u653e\u961f\u5217
        }

        *current_id_guard = None;
        *is_playing_guard = false;
        info!("暂停播放");

        Ok(())
    }

    // \u65b0\u589e\uff1a\u5207\u6362\u64ad\u653e/\u6682\u505c
    async fn toggle_playback(&self) -> color_eyre::Result<()> {
        let is_playing = *self.playback_state.is_playing.lock().await;

        if is_playing {
            self.pause_playback().await?;
        } else {
            // \u5982\u679c\u5f53\u524d\u6709\u9009\u4e2d\u6b4c\u66f2\u4e14\u672a\u64ad\u653e\uff0c\u5f00\u59cb\u64ad\u653e
            if let Some(idx) = self.selected_idx {
                if let Some(song) = self.song_data.list.get(idx) {
                    self.play_song(song).await?;
                }
            }
        }

        Ok(())
    }
}

impl Component for Home {
    fn register_action_handler(&mut self, tx: UnboundedSender<Action>) -> color_eyre::Result<()> {
        self.command_tx = Some(tx);
        Ok(())
    }

    fn register_config_handler(&mut self, config: Config) -> color_eyre::Result<()> {
        self.config = config;
        Ok(())
    }

    fn init(&mut self, _area: Size) -> color_eyre::Result<()> {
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
        Ok(())
    }

    fn update(&mut self, action: Action) -> color_eyre::Result<Option<Action>> {
        match action {
            Action::Tick => {
                // add any logic here that should run on every tick
            }
            Action::Render => {
                // add any logic here that should run on every render
            }
            Action::SongsDataLoaded(data) => {
                self.song_data = data;
                if !self.song_data.list.is_empty() {
                    self.selected_idx = Some(0); // \u9ed8\u8ba4\u9009\u4e2d\u7b2c\u4e00\u9996
                }
            }
            // ===== \u5904\u7406\u5217\u8868\u4ea4\u4e92Action =====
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
                    tokio::spawn(async move {
                        if let Some(song) = home.song_data.list.get(idx) {
                            if let Err(e) = home.play_song(song).await {
                                error!("播放失败{}", e);
                            }
                        }
                    });

                    // if let Some(song) = self.song_data.list.get(idx) {
                    //     let home = self.clone();
                    //     tokio::spawn(async move {
                    //         if let Err(e) = home.play_song(song).await {
                    //             error!("播放失败: {}", e);
                    //         }
                    //     });
                    // }
                }
            }

            Action::Pause => {
                let home = self.clone();
                tokio::spawn(async move {
                    let _ = home.pause_playback().await;
                });
            }
            Action::Stop => {
                let home = self.clone();
                tokio::spawn(async move {
                    let _ = home.stop_playback().await;
                });
            }
            Action::TogglePlay => {
                let home = self.clone();
                tokio::spawn(async move {
                    let _ = home.toggle_playback().await;
                });
            }
            _ => {}
        }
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
        const COMPLETED_TEXT_FG_COLOR: Color = GREEN.c500;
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
                // \u5947\u5076\u884c\u4ea4\u66ff\u80cc\u666f
                let bg_color = if idx % 2 == 0 {
                    NORMAL_ROW_BG
                } else {
                    ALT_ROW_BG_COLOR
                };

                // \u6807\u8bb0\u5f53\u524d\u64ad\u653e\u7684\u6b4c\u66f2
                let line = match self.playback_state.current_song_id.try_lock() {
                    Ok(guard) => {
                        // \u89e3\u5f15\u7528MutexGuard\u83b7\u53d6\u5185\u90e8\u7684Option<String>
                        if let Some(current_id) = &*guard {
                            if current_id == &song.id {
                                Line::styled(format!("▶️ {}", song.name), PLAYING_STYLE)
                            } else {
                                Line::styled(song.name.clone(), TEXT_FG_COLOR)
                            }
                        } else {
                            Line::styled(song.name.clone(), TEXT_FG_COLOR)
                        }
                    }
                    Err(_) => Line::styled(song.name.clone(), TEXT_FG_COLOR),
                };

                // \u4fee\u590d\uff1a\u4f7f\u7528\u6b63\u786e\u7684line\u53d8\u91cf\uff08\u4e4b\u524d\u91cd\u590d\u521b\u5efaLine\uff09
                ListItem::new(line).bg(bg_color)
            })
            .collect();
        // \u6784\u5efaList\u7ec4\u4ef6\uff08\u52a8\u6001\u521b\u5efaListState\uff0c\u907f\u514d\u5b58\u50a8\u5916\u90e8\u7c7b\u578b\uff09
        let mut list_state = ListState::default();
        if let Some(idx) = self.selected_idx {
            list_state.select(Some(idx)); // \u57fa\u4e8eselected_idx\u8bbe\u7f6e\u9009\u4e2d\u72b6\u6001
        }

        let song_list = List::new(song_items)
            .block(block)
            .highlight_style(SELECTED_STYLE)
            .highlight_symbol("> ")
            .highlight_spacing(HighlightSpacing::Always);

        StatefulWidget::render(song_list, list_area, frame.buffer_mut(), &mut list_state);

        let status_text = {
            let current_id = self
                .playback_state
                .current_song_id
                .try_lock()
                .ok()
                .and_then(|guard| guard.clone());

            let is_playing = self
                .playback_state
                .is_playing
                .try_lock()
                .ok()
                .map(|guard| *guard)
                .unwrap_or(false);

            match (current_id, is_playing) {
                (Some(current_id), is_playing) => {
                    if let Some(song) = self.song_data.list.iter().find(|s| s.id == current_id) {
                        let play_status = if is_playing { "正在播放" } else { "暂停" };
                        let artists = song.artists.join(", "); // \u4f18\u5316\u663e\u793a\uff1a\u7528\u9017\u53f7\u8fde\u63a5\u6b4c\u624b\u540d\uff08\u66f4\u53cb\u597d\uff09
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
