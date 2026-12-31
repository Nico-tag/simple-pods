//! Says to Windows that music plays or is paused, without any sound of its own. Windows shows it next
//! to its volume control, and should pass it on to the headphones (verify: that is what the Lab asks).
//!
//! Only for the Lab. In an app it would take the media keys of the keyboard away from the player.

use crate::wait_op;
use std::time::Duration;
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager;
use windows::Media::Playback::MediaPlayer;
use windows::Media::{MediaPlaybackStatus as Status, MediaPlaybackType, SystemMediaTransportControls};
use windows::core::{HSTRING, Result};

pub struct Announce {
    player: MediaPlayer,
    controls: SystemMediaTransportControls,
}

impl Announce {
    pub fn start(title: &str) -> Result<Self> {
        let player = MediaPlayer::new()?;
        // By hand: this player has nothing to play.
        player.CommandManager()?.SetIsEnabled(false)?;
        let controls = player.SystemMediaTransportControls()?;
        controls.SetIsEnabled(true)?;
        controls.SetIsPlayEnabled(true)?;
        controls.SetIsPauseEnabled(true)?;
        let shown = controls.DisplayUpdater()?;
        shown.SetType(MediaPlaybackType::Music)?;
        shown.MusicProperties()?.SetTitle(&HSTRING::from(title))?;
        shown.Update()?;
        let a = Announce { player, controls };
        a.say(true)?;
        Ok(a)
    }

    pub fn say(&self, plays: bool) -> Result<()> {
        self.controls.SetPlaybackStatus(if plays { Status::Playing } else { Status::Paused })
    }

    /// Whose word Windows takes now: the headphones get only that one. For the log.
    pub fn whose_turn() -> String {
        let look = || {
            let session = wait_op(Manager::RequestAsync()?, Duration::from_secs(3))?.GetCurrentSession()?;
            let status = session.GetPlaybackInfo()?.PlaybackStatus()?;
            Ok::<_, windows::core::Error>(format!("{} says {}", session.SourceAppUserModelId()?, status.0))
        };
        look().unwrap_or_else(|e| format!("nobody ({e})"))
    }
}

impl Drop for Announce {
    fn drop(&mut self) {
        let _ = self.controls.SetPlaybackStatus(Status::Closed);
        let _ = self.player.Close();
    }
}
