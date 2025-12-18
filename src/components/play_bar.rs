use crate::action::Action;
use crate::components::Component;
use crate::config::Config;
use crossterm::event::{KeyCode, KeyEvent, MouseEvent};
use ratatui::Frame;
use ratatui::layout::{Rect, Size};
use tokio::sync::mpsc::UnboundedSender;

#[derive(Default, Clone)]
pub struct PlayBar {
    command_tx: Option<UnboundedSender<Action>>,
    config: Config,
}

impl PlayBar {}

impl Component for PlayBar {
    fn register_action_handler(&mut self, tx: UnboundedSender<Action>) -> color_eyre::Result<()> {
        self.command_tx = Some(tx);
        Ok(())
    }

    fn register_config_handler(&mut self, config: Config) -> color_eyre::Result<()> {
        self.config = config;
        Ok(())
    }

    fn init(&mut self, area: Size) -> color_eyre::Result<()> {
        todo!()
    }

    fn handle_key_event(&mut self, key: KeyEvent) -> color_eyre::Result<Option<Action>> {
        match key.code {
            KeyCode::Enter => Ok(Some(Action::Play)),
            KeyCode::Char(' ') => Ok(Some(Action::TogglePlay)),
            KeyCode::Char('p') => Ok(Some(Action::Pause)),
            KeyCode::Char('s') => Ok(Some(Action::Stop)),
            _ => Ok(None),
        }
    }

    fn handle_mouse_event(&mut self, mouse: MouseEvent) -> color_eyre::Result<Option<Action>> {
        todo!()
    }

    fn update(&mut self, action: Action) -> color_eyre::Result<Option<Action>> {
        todo!()
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) -> color_eyre::Result<()> {
        todo!()
    }
}
