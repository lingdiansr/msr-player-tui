use crossterm::event::KeyCode;
use easy_msr_api::dto::AllSongsData;
use serde::{Deserialize, Serialize};
use strum::Display;

#[derive(Debug, Clone, PartialEq, Eq, Display, Serialize, Deserialize)]
pub enum Action {
    Tick,
    Render,
    Resize(u16, u16),
    Suspend,
    Resume,
    Quit,
    ClearScreen,
    Error(String),
    Help,
    SongsDataLoaded(AllSongsData),
    SelectNext,     // \u9009\u4e2d\u4e0b\u4e00\u9996
    SelectPrevious, // \u9009\u4e2d\u4e0a\u4e00\u9996
    SelectFirst,    // \u9009\u4e2d\u7b2c\u4e00\u9996
    SelectLast,     // \u9009\u4e2d\u6700\u540e\u4e00\u9996
    SelectNone,     // \u53d6\u6d88\u9009\u4e2d
    Play,           // \u64ad\u653e\u9009\u4e2d\u6b4c\u66f2
    Pause,          // \u6682\u505c\u64ad\u653e
    Stop,           // \u505c\u6b62\u64ad\u653e
    TogglePlay,     // \u5207\u6362\u64ad\u653e/\u6682\u505c
}
