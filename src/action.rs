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
    SelectNext,
    SelectPrevious,
    SelectFirst,
    SelectLast,
    SelectNone,
    Play,
    Pause,
    Stop,
    TogglePlay,
}
