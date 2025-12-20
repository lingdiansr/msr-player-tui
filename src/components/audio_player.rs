use crate::action::{Action, PlayAction};
use crate::components::Component;
use crate::components::home::PlaybackState;
use easy_msr_api::MSRApiClient;
use easy_msr_api::dto::AllSongsItem;
use ratatui::Frame;
use ratatui::layout::Rect;
use rodio::{Decoder, OutputStreamBuilder, Sink};
use std::io::BufReader;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::fs;
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::{Mutex, mpsc};
use tracing::{error, info};

// 定义下载状态通知
#[derive(Debug, Clone)]
pub enum DownloadStatus {
    ReadyToPlay,    // 已达到播放阈值
    Completed,      // 下载完成
    Failed(String), // 下载失败
}

#[derive(Clone, Default)]
pub struct AudioPlayer {
    command_tx: Option<UnboundedSender<Action>>,
    playback_state: Arc<Mutex<PlaybackState>>, // 播放设备
    cache_dir: PathBuf,                        // 歌曲缓存目录
}

impl AudioPlayer {
    pub fn new(playback_state: Arc<Mutex<PlaybackState>>) -> Self {
        let cache_dir = crate::config::get_cache_dir().join("song_cache");
        if !cache_dir.exists() {
            let _ = std::fs::create_dir_all(&cache_dir);
        }

        Self {
            cache_dir,
            playback_state,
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

    // 修改 download_song 方法
    pub async fn download_song(
        &self,
        song_id: &str,
        url: &str,
    ) -> color_eyre::Result<(PathBuf, mpsc::Receiver<DownloadStatus>)> {
        let cache_path = self.get_song_cache_path(song_id);

        // 检查缓存是否已存在
        if let Ok(metadata) = fs::metadata(&cache_path).await {
            if metadata.len() > 1024 * 100 {
                info!("歌曲{}缓存已存在，无需重新下载", song_id);
                let (tx, rx) = mpsc::channel(1);
                // 立即发送完成状态
                let _ = tx.send(DownloadStatus::Completed).await;
                return Ok((cache_path, rx));
            }
        }

        info!("开始缓存歌曲{}到{:?}", song_id, cache_path);

        // 创建通信通道 (缓冲10个消息)
        let (tx, rx) = mpsc::channel(10);
        let cache_path_clone = cache_path.clone();
        let url = url.to_string();
        let song_id = song_id.to_string();
        // let tx_clone = tx.clone();

        // 启动后台下载任务
        tokio::spawn(async move {
            let _ = async {
                let mut response = reqwest::get(&url)
                    .await
                    .map_err(|e| format!("请求失败: {}", e))?;

                let mut file = fs::OpenOptions::new()
                    .create(true)
                    .write(true)
                    .truncate(true)
                    .open(&cache_path_clone)
                    .await
                    .map_err(|e| format!("打开文件失败: {}", e))?;

                let mut buffer = Vec::with_capacity(8 * 1024);
                let mut total_written = 0u64;
                let mut notified_ready = false;

                while let Some(chunk) = response
                    .chunk()
                    .await
                    .map_err(|e| format!("下载失败: {}", e))?
                {
                    buffer.extend_from_slice(&chunk);
                    total_written += chunk.len() as u64;

                    // 写入缓冲区
                    if buffer.len() >= 8 * 1024 {
                        file.write_all(&buffer)
                            .await
                            .map_err(|e| format!("写入失败: {}", e))?;
                        buffer.clear();
                    }

                    // 达到100KB阈值时发送就绪信号
                    if !notified_ready && total_written > 1024 * 100 {
                        tx.send(DownloadStatus::ReadyToPlay)
                            .await
                            .map_err(|_| "发送就绪信号失败")?;
                        notified_ready = true;
                        info!(
                            "歌曲{}已达到播放阈值 ({} KB)，可以开始播放",
                            song_id,
                            total_written / 1024
                        );
                    }
                }

                // 写入剩余数据
                if !buffer.is_empty() {
                    file.write_all(&buffer)
                        .await
                        .map_err(|e| format!("写入失败: {}", e))?;
                }

                file.flush().await.map_err(|e| format!("刷新失败: {}", e))?;

                info!(
                    "歌曲{}下载完成，总大小: {} KB",
                    song_id,
                    total_written / 1024
                );

                // 发送完成信号
                tx.send(DownloadStatus::Completed)
                    .await
                    .map_err(|_| "发送完成信号失败")?;

                Ok::<(), String>(())
            }
            .await;
        });

        // 立即返回路径和接收端，不等待下载完成
        Ok((cache_path, rx))
    }

    async fn init_playback(&self) -> color_eyre::Result<()> {
        let playback = self.playback_state.lock().await;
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

    pub async fn play_song(&self, song: AllSongsItem) -> color_eyre::Result<()> {
        self.stop_playback().await?;

        let song_id = &song.id;
        let url = Self::get_source_url(song_id.clone()).await;
        if url.is_empty() {
            error!("{}播放链接为空", song_id);
            return Err(color_eyre::eyre::eyre!("无播放链接"));
        }

        // 1. 启动后台下载，获取状态接收端
        let (cache_path, mut download_rx) = self.download_song(song_id, &url).await?;
        // 2. 等待下载达到播放阈值
        info!("等待歌曲{}达到播放阈值...", song_id);
        loop {
            match download_rx.recv().await {
                Some(DownloadStatus::ReadyToPlay) => {
                    info!("歌曲{}已达到播放阈值，开始边下边播", song_id);
                    break;
                }
                Some(DownloadStatus::Completed) => {
                    info!("歌曲{}已完整下载，开始播放", song_id);
                    break;
                }
                Some(DownloadStatus::Failed(e)) => {
                    return Err(color_eyre::eyre::eyre!("下载失败: {}", e));
                }
                None => {
                    return Err(color_eyre::eyre::eyre!("下载通道关闭"));
                }
            }
        }
        self.init_playback().await?;

        let cache_path_clone = cache_path.clone();
        let source = tokio::task::spawn_blocking(move || {
            let file = std::fs::File::open(&cache_path_clone).unwrap();
            let reader = BufReader::new(file);
            Decoder::new(reader)
        })
        .await??;

        let player = self.clone();

        let playback = self.playback_state.lock().await;
        let mut sink_guard = playback.sink.lock().await;
        // let mut song = playback.current_song.lock().await.unwrap_or_default();
        let mut current_song_guard = playback.current_song.lock().await;
        let mut is_playing_guard = playback.is_playing.lock().await;

        if let Some(sink) = sink_guard.as_mut() {
            sink.append(source);
            sink.play();
            *current_song_guard = Option::from(song.clone());
            *is_playing_guard = true;
            info!("正在播放{} - {:?}", song.name, song.artists);
            // sink.sleep_until_end();

            // let playback_clone = self.playback_state.clone();
            // let song_clone = song.clone();
            // sink.on_empty(move ||{
            //
            // })
        } else {
            return Err(color_eyre::eyre::eyre!("播放失败！"));
        }
        // 5. 在后台等待下载完成（用于日志）
        // tokio::spawn(async move {
        //     while let Some(status) = download_rx.recv().await {
        //         if let DownloadStatus::Completed = status {
        //             info!("歌曲{}后台下载完成", song_id);
        //             break;
        //         }
        //     }
        // });
        Ok(())
    }

    async fn pause_playback(&self) -> color_eyre::Result<()> {
        let playback = self.playback_state.lock().await;
        let mut sink_guard = playback.sink.lock().await;
        let mut is_playing_guard = playback.is_playing.lock().await;

        if let Some(sink) = sink_guard.as_mut() {
            if *is_playing_guard {
                sink.pause();
                *is_playing_guard = false;
                info!("暂停播放");
            }
        }

        Ok(())
    }

    async fn stop_playback(&self) -> color_eyre::Result<()> {
        let playbak = self.playback_state.lock().await;
        let mut sink_guard = playbak.sink.lock().await;
        // let mut current_id_guard = playbak.current_song_id.lock().await;
        let mut song_guard = playbak.current_song.lock().await;
        let mut is_playing_guard = playbak.is_playing.lock().await;

        if let Some(sink) = sink_guard.as_mut() {
            sink.stop();
            sink.clear();
        }

        *song_guard = None;
        *is_playing_guard = false;
        info!("暂停播放");

        Ok(())
    }

    async fn toggle_playback(&self) -> color_eyre::Result<()> {
        let playback = self.playback_state.lock().await;
        let mut sink_guard = playback.sink.lock().await;
        let mut is_playing_guard = playback.is_playing.lock().await;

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

        Ok(())
    }

    pub async fn close(&self) -> color_eyre::Result<()> {
        let playback = self.playback_state.lock().await;
        let mut guard = playback.sink.lock().await;
        *guard = None;
        let mut stream = playback.stream.lock().await;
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
            Action::Tick => {
                let player = self.clone();
                tokio::spawn(async move {
                    let playback_guard = player.playback_state.lock().await;
                    let mut current_song_guard = playback_guard.current_song.lock().await;
                    let mut is_playing_guard = playback_guard.is_playing.lock().await;
                    let mut sink_guard = playback_guard.sink.lock().await;
                    match sink_guard.as_mut() {
                        None => {}
                        Some(sink) => {
                            if sink.empty() {
                                *current_song_guard = None;
                                *is_playing_guard = false;
                            }
                        }
                    }
                });
            }
            Action::PlayAction(act) => match act {
                PlayAction::Play(Some(song)) => {
                    let player = self.clone();
                    tokio::spawn(async move {
                        let _ = player.play_song(song).await;
                    });
                }
                PlayAction::Stop => {
                    let home = self.clone();
                    tokio::spawn(async move {
                        let _ = home.stop_playback().await;
                    });
                }
                PlayAction::TogglePlay => {
                    let home = self.clone();
                    tokio::spawn(async move {
                        let _ = home.toggle_playback().await;
                    });
                }
                _ => {}
            },
            Action::Quit => {
                let player = self.clone();
                tokio::spawn(async move {
                    let _ = player.close().await;
                });
                // return Ok(Some(Action::Quit));
            }
            _ => {}
        }
        Ok(None)
    }

    fn draw(&mut self, _frame: &mut Frame, _area: Rect) -> color_eyre::Result<()> {
        Ok(())
    }
}
