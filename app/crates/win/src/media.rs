//! Pauses what is playing, resumes only what was paused here, and tells when something plays.

use crate::wait_op;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Foundation::TypedEventHandler;
use windows::core::Result;

const LIMIT: Duration = Duration::from_secs(3);
/// A second pause this soon after the first belongs to it: a bud came out and then the user
/// disconnected, or the disconnect had to be asked for again.
const SAME_PAUSE: Duration = Duration::from_secs(15);

#[derive(Default)]
pub struct Media {
    /// Asking for it takes longer than pausing, so it is kept.
    manager: Option<Manager>,
    paused: Vec<Session>,
    paused_at: Option<Instant>,
    /// Said yes to the last pause and have not stopped since.
    unmoved: Vec<Session>,
}

fn status(s: &Session) -> Option<Status> {
    s.GetPlaybackInfo().ok()?.PlaybackStatus().ok()
}

fn app(s: &Session) -> String {
    s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default()
}

impl Media {
    /// Gets everything ready that a pause needs. Also right after a pause: it checks the manager.
    pub fn prepare(&mut self) -> Result<()> {
        if self.manager.as_ref().is_none_or(|m| m.GetSessions().is_err()) {
            self.manager = Some(wait_op(Manager::RequestAsync()?, LIMIT)?);
        }
        Ok(())
    }

    fn playing(&mut self) -> Result<Vec<Session>> {
        self.prepare()?;
        let Some(manager) = &self.manager else { return Ok(Vec::new()) };
        Ok(manager.GetSessions()?.into_iter().filter(|s| status(s) == Some(Status::Playing)).collect())
    }

    /// Returns the apps that were paused. Asks all of them before waiting for any.
    pub fn pause(&mut self) -> Result<Vec<String>> {
        self.unmoved.clear();
        // Paused before, and playing now: started again meanwhile. It would be in the list twice, and
        // be told to go on twice (three times at 16:43 in the log of 0.5.2).
        self.paused.retain(|s| status(s) == Some(Status::Paused));
        let playing = self.playing()?;
        let asked: Vec<_> = playing.into_iter().filter_map(|s| Some((s.TryPauseAsync().ok()?, s))).collect();
        let now: Vec<_> = asked.into_iter().filter(|(op, _)| wait_op(op.clone(), LIMIT).unwrap_or(false)).map(|a| a.1).collect();
        let names = now.iter().map(app).collect();
        self.unmoved.clone_from(&now);
        if self.paused_at.is_none_or(|t| t.elapsed() >= SAME_PAUSE) {
            self.paused.clear();
        }
        if !now.is_empty() {
            self.paused_at = Some(Instant::now());
        }
        self.paused.extend(now);
        Ok(names)
    }

    /// Did one of those that said yes play on all the time? Once stopped, it is out of this.
    pub fn plays_on(&mut self) -> bool {
        self.unmoved.retain(|s| status(s) == Some(Status::Playing));
        !self.unmoved.is_empty()
    }

    pub fn pause_again(&self) {
        for s in &self.unmoved {
            if let Ok(op) = s.TryPauseAsync() {
                let _ = wait_op(op, LIMIT);
            }
        }
    }

    /// Harder than a pause: see `THEN_STOP` in crates/core/src/player.rs. Returns the apps that said
    /// yes, or cannot do it.
    pub fn stop(&self) -> Vec<(String, bool)> {
        let asked = |s: &Session| s.TryStopAsync().and_then(|op| wait_op(op, LIMIT)).unwrap_or(false);
        self.unmoved.iter().map(|s| (app(s), asked(s))).collect()
    }

    /// Something here is waiting to go on.
    pub fn has_paused(&self) -> bool {
        !self.paused.is_empty()
    }

    /// Leaves alone anything that was closed, stopped or started again meanwhile.
    pub fn resume(&mut self) -> Vec<String> {
        let still = self.paused.drain(..).filter(|s| status(s) == Some(Status::Paused));
        let asked: Vec<_> = still.filter_map(|s| Some((s.TryPlayAsync().ok()?, s))).collect();
        asked.into_iter().filter(|(op, _)| wait_op(op.clone(), LIMIT).unwrap_or(false)).map(|(_, s)| app(&s)).collect()
    }

    pub fn forget(&mut self) {
        self.paused.clear();
    }
}

/// Tells when a media player starts or stops. Short sounds, games and calls have no media session
/// and do not count.
pub struct Watch {
    manager: Manager,
    token: i64,
    sessions: Vec<(Session, i64)>,
    changed: Arc<dyn Fn() + Send + Sync>,
    /// Players came or went since the last look.
    others: Arc<AtomicBool>,
}

impl Watch {
    /// `changed` is a signal from a system thread: call [`Watch::look`] then, on the own one.
    pub fn start(changed: impl Fn() + Send + Sync + 'static) -> Result<Self> {
        let manager = wait_op(Manager::RequestAsync()?, LIMIT)?;
        let changed: Arc<dyn Fn() + Send + Sync> = Arc::new(changed);
        let others = Arc::new(AtomicBool::new(true));
        let (flag, tell) = (others.clone(), changed.clone());
        let token = manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
            flag.store(true, Ordering::Release);
            tell();
            Ok(())
        }))?;
        Ok(Watch { manager, token, sessions: Vec::new(), changed, others })
    }

    /// Does anything play?
    pub fn look(&mut self) -> Result<bool> {
        if self.others.swap(false, Ordering::AcqRel) {
            self.leave();
            for s in self.manager.GetSessions()? {
                let tell = self.changed.clone();
                let token = s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                    tell();
                    Ok(())
                }))?;
                self.sessions.push((s, token));
            }
        }
        Ok(self.sessions.iter().any(|(s, _)| status(s) == Some(Status::Playing)))
    }

    fn leave(&mut self) {
        for (s, token) in self.sessions.drain(..) {
            let _ = s.RemovePlaybackInfoChanged(token);
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.leave();
        let _ = self.manager.RemoveSessionsChanged(self.token);
    }
}
