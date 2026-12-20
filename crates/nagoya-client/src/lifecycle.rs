//! Application lifecycle state machine for the nagoya! client.
//!
//! [PROPOSED] minimal lifecycle for the foundation milestone:
//! explicit states with checked transitions, so the wiring in
//! `main` can never silently skip boot or shutdown steps. The
//! interactive window/event-loop integration (roadmap phase 1) will
//! drive this same machine; the headless `selftest` command uses it
//! to structure its run.

/// Lifecycle states of the client application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppState {
    /// Process started; subsystems not yet initialized.
    Booting,
    /// Subsystems initialized; ready to run a command or session.
    Ready,
    /// A command or gameplay session is running.
    Running,
    /// Shutting down; no new work accepted.
    Shutdown,
}

/// A lifecycle transition request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppTransition {
    /// Booting → Ready (subsystems initialized).
    BootComplete,
    /// Ready → Running (command/session started).
    Start,
    /// Running → Ready (command/session finished).
    Finish,
    /// Ready → Shutdown (clean exit).
    Shutdown,
}

/// Invalid lifecycle transition.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("invalid lifecycle transition {transition:?} from {from:?}")]
pub struct InvalidTransition {
    /// The state the machine was in.
    pub from: AppState,
    /// The requested transition.
    pub transition: AppTransition,
}

/// The application lifecycle machine.
#[derive(Debug)]
pub struct AppLifecycle {
    state: AppState,
}

impl AppLifecycle {
    /// Creates a machine in [`AppState::Booting`].
    pub fn new() -> Self {
        Self {
            state: AppState::Booting,
        }
    }

    /// The current state.
    pub fn state(&self) -> AppState {
        self.state
    }

    /// Applies a transition, returning an error (and leaving the state
    /// unchanged) if it is not allowed from the current state.
    pub fn transition(&mut self, t: AppTransition) -> Result<AppState, InvalidTransition> {
        let next = match (self.state, t) {
            (AppState::Booting, AppTransition::BootComplete) => AppState::Ready,
            (AppState::Ready, AppTransition::Start) => AppState::Running,
            (AppState::Running, AppTransition::Finish) => AppState::Ready,
            (AppState::Ready, AppTransition::Shutdown) => AppState::Shutdown,
            (from, transition) => {
                return Err(InvalidTransition { from, transition });
            }
        };
        self.state = next;
        Ok(next)
    }
}

impl Default for AppLifecycle {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn happy_path_boot_run_shutdown() {
        let mut app = AppLifecycle::new();
        assert_eq!(app.state(), AppState::Booting);
        app.transition(AppTransition::BootComplete).unwrap();
        assert_eq!(app.state(), AppState::Ready);
        app.transition(AppTransition::Start).unwrap();
        assert_eq!(app.state(), AppState::Running);
        app.transition(AppTransition::Finish).unwrap();
        assert_eq!(app.state(), AppState::Ready);
        app.transition(AppTransition::Shutdown).unwrap();
        assert_eq!(app.state(), AppState::Shutdown);
    }

    #[test]
    fn invalid_transitions_are_rejected_without_state_change() {
        let mut app = AppLifecycle::new();
        // Cannot start before boot completes.
        assert!(app.transition(AppTransition::Start).is_err());
        assert_eq!(app.state(), AppState::Booting);
        // Cannot shut down while booting.
        assert!(app.transition(AppTransition::Shutdown).is_err());
        app.transition(AppTransition::BootComplete).unwrap();
        // Cannot finish while not running.
        assert!(app.transition(AppTransition::Finish).is_err());
        assert_eq!(app.state(), AppState::Ready);
        app.transition(AppTransition::Start).unwrap();
        // Cannot boot twice.
        assert!(app.transition(AppTransition::BootComplete).is_err());
        assert_eq!(app.state(), AppState::Running);
    }

    #[test]
    fn shutdown_is_terminal() {
        let mut app = AppLifecycle::new();
        app.transition(AppTransition::BootComplete).unwrap();
        app.transition(AppTransition::Shutdown).unwrap();
        assert!(app.transition(AppTransition::Start).is_err());
        assert_eq!(app.state(), AppState::Shutdown);
    }
}
