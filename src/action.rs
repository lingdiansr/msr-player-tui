use easy_msr_api::dto::{AllSongsData, AllSongsItem};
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
    ListAction(ListAction),
    PlayAction(PlayAction),
}

#[derive(Debug, Clone, PartialEq, Eq, Display, Serialize, Deserialize)]
pub enum ListAction {
    SelectNext,
    SelectPrevious,
    SelectFirst,
    SelectLast,
    SelectNone,
}
#[derive(Debug, Clone, PartialEq, Eq, Display, Serialize, Deserialize)]
pub enum PlayAction {
    Play(Option<AllSongsItem>),
    // Pause,
    Stop,
    TogglePlay,
}
