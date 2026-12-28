//! macOS has a signed virtual keyboard and mouse, Karabiner's DriverKit
//! extension, but it only takes commands from root. An agent's input server
//! should not run as root, so there is no driver mode here.
use super::{Device, Event, Stroke, Target};
use anyhow::{Result, bail};

pub enum Virtual {}

impl Device for Virtual {
    const NAME: &'static str = "virtual";
    fn open() -> Result<Self> {
        bail!("COMPUTER_USE_INPUT=driver works on Windows and Linux X11 only")
    }
    fn check(&mut self, _: Target) -> Result<()> {
        match *self {}
    }
    fn modifiers_down(&mut self) -> Result<bool> {
        match *self {}
    }
    fn cursor(&mut self) -> Result<(i32, i32)> {
        match *self {}
    }
    fn caps_lock(&mut self) -> Result<bool> {
        match *self {}
    }
    fn strokes(&mut self, _: &[char]) -> Result<Vec<Option<Stroke>>> {
        match *self {}
    }
    fn send(&mut self, _: Event) -> Result<()> {
        match *self {}
    }
}
