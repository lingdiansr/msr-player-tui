use crate::action::Action;
use crate::components::Component;
use easy_msr_api::MSRApiClient;
use easy_msr_api::dto::AllSongsItem;
use ratatui::Frame;
use ratatui::layout::Rect;
use rodio::{Decoder, OutputStream, OutputStreamBuilder, Sink};
use std::io::BufReader;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::fs;
use tokio::io::AsyncWriteExt;
use tokio::sync::Mutex;
use tokio::sync::mpsc::UnboundedSender;
use tracing::{error, info};

#[derive(Clone, Default)]
pub struct PlaybackState {
    stream: Arc<Mutex<Option<OutputStream>>>, // 音频输出流
    sink: Arc<Mutex<Option<Sink>>>,           // 播放槽
    pub current_song_id: Arc<Mutex<Option<String>>>, // 当前播放歌曲id
    pub(crate) is_playing: Arc<Mutex<bool>>,  // 是否正在播放
}

#[derive(Clone, Default)]
pub struct AudioPlayer {
    command_tx: Option<UnboundedSender<Action>>,
    playback_state: PlaybackState, // 播放设备
    cache_dir: PathBuf,            // 歌曲缓存目录
}

impl AudioPlayer {
    pub fn new() -> Self {
        let cache_dir = crate::config::get_cache_dir().join("song_cache");
        if !cache_dir.exists() {
            let _ = std::fs::create_dir_all(&cache_dir);
        }

        Self {
            cache_dir,
            playback_state: PlaybackState::default(),
            ..Self::default()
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
                // 100KB即可播放
                info!("歌曲{}缓存已存在，无需重新下载", song_id);
                return Ok(cache_path);
            }
        }

        info!("开始缓存歌曲{}到{:?}", song_id, cache_path);
        let mut response = reqwest::get(url).await?;
        let mut file = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&cache_path)
            .await?;

        let mut buffer = Vec::with_capacity(8 * 1024);
        // let mut downloaded_size = 0u64;

        while let Some(chunk) = response.chunk().await? {
            // let chunk_size = chunk.len() as u64;
            buffer.extend_from_slice(&chunk);
            // downloaded_size += chunk_size;

            if buffer.len() >= 8 * 1024 {
                file.write_all(&buffer).await?;
                buffer.clear();
            }
        }

        if !buffer.is_empty() {
            file.write_all(&buffer).await?;
        }

        file.flush().await?;
        drop(file);

        info!("歌曲{}缓存完成或达到播放阈值", song_id);
        Ok(cache_path)
    }

    async fn init_playback(&self) -> color_eyre::Result<()> {
        let playback = self.playback_state.clone();
        let mut stream_guard = playback.stream.lock().await;
        let mut sink_guard = playback.sink.lock().await;

        if stream_guard.is_none() || sink_guard.is_none() {
            let stream = OutputStreamBuilder::open_default_stream()?;
            let sink = Sink::connect_new(stream.mixer());

            *stream_guard = Some(stream);
            *sink_guard = Some(sink);

            info!("连接播放设备成功");
        }

        Ok(())
    }

    pub async fn play_song(&self, song: &AllSongsItem) -> color_eyre::Result<()> {
        self.stop_playback().await?;

        let song_id = &song.id;
        let url = Self::get_source_url(song_id.clone()).await;
        if url.is_empty() {
            error!("{}播放链接为空", song_id);
            return Err(color_eyre::eyre::eyre!("无播放链接"));
        }

        let cache_path = self.download_song(song_id, &url).await?;

        self.init_playback().await?;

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

    // async fn resumes_playback(&self) -> color_eyre::Result<()> {
    //     let mut sink_guard = self.playback_state.sink.lock().await;
    //     let mut is_playing_guard = self.playback_state.is_playing.lock().await;
    //
    //     if let Some(sink) = sink_guard.as_mut() {
    //         if !*is_playing_guard {
    //             sink.play();
    //             *is_playing_guard = true;
    //             info!("恢复播放");
    //         }
    //     }
    //
    //     Ok(())
    // }

    async fn stop_playback(&self) -> color_eyre::Result<()> {
        let mut sink_guard = self.playback_state.sink.lock().await;
        let mut current_id_guard = self.playback_state.current_song_id.lock().await;
        let mut is_playing_guard = self.playback_state.is_playing.lock().await;

        if let Some(sink) = sink_guard.as_mut() {
            sink.stop();
            sink.clear();
        }

        *current_id_guard = None;
        *is_playing_guard = false;
        info!("暂停播放");

        Ok(())
    }

    async fn toggle_playback(&self) -> color_eyre::Result<()> {
        let mut sink_guard = self.playback_state.sink.lock().await;
        let mut is_playing_guard = self.playback_state.is_playing.lock().await;

        if let Some(sink) = sink_guard.as_mut() {
            if *is_playing_guard {
                sink.pause();
                *is_playing_guard = false;
                info!("暂停播放");
            } else {
                sink.play();
                *is_playing_guard = true;
                info!("继续播放");
            }
        }
        // if is_playing {
        //     self.pause_playback().await?;
        // } else {
        //     self.resumes_playback().await?;
        // }

        Ok(())
    }

    pub fn get_playback_state(&self) -> &PlaybackState {
        &self.playback_state
    }

    pub async fn close(&self) -> color_eyre::Result<()> {
        // self.playback_state.sink.drop()
        let mut guard = self.playback_state.sink.lock().await;
        *guard = None;
        let mut stream = self.playback_state.stream.lock().await;
        *stream = None;
        Ok(())
    }
}

impl Component for AudioPlayer {
    fn register_action_handler(&mut self, tx: UnboundedSender<Action>) -> color_eyre::Result<()> {
        self.command_tx = Some(tx);
        Ok(())
    }

    fn update(&mut self, action: Action) -> color_eyre::Result<Option<Action>> {
        match action {
            // Action::Play => {
            //     if let Some(idx) = self.selected_idx {
            //         let home = self.clone();
            //         let player = self.audio_player;
            //         tokio::spawn(async move {
            //             if let Some(song) = home.song_data.list.get(idx) {
            //                 if let Err(e) = player.play {
            //                     error!("播放失败{}", e);
            //                 }
            //             }
            //         });
            //     }
            // }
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
            Action::Quit => {
                let player = self.clone();
                tokio::spawn(async move {
                    let _ = player.close().await;
                });
                return Ok(Some(Action::Quit));
            }
            _ => {}
        }
        Ok(None)
    }

    fn draw(&mut self, _frame: &mut Frame, _area: Rect) -> color_eyre::Result<()> {
        Ok(())
    }
}
