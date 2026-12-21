//! # nagoya-client-motion
//!
//! Original shared chrome motion system (Phase D / GAP-I01).
//!
//! Specification: `docs/research/client/motion-system.md` (curves §2,
//! state machines §4, frame-rate rules §5, accessibility §6, profiles §7,
//! config §8, MT-01…MT-12 tests §9/§11).
//!
//! Everything in this crate is an original nagoya! design: time-based
//! curves, interruptible/retargetable state machines, reduced-motion
//! substitutions and atomic versioned persistence. Chrome motion is
//! strictly separate from legacy skin element animation timing (which is
//! data-driven in `nagoya-client-skin`): nothing here can alter gameplay
//! judgement, audio scheduling or a skin package's timing contracts.

pub mod config;
pub mod core;
pub mod curve;
pub mod machines;
pub mod persistence;

pub use config::{
    CategoryToggles, CurveAssignment, FrontendProfile, MotionCategory, MotionConfig, ReducedMotion,
    ResumeOnFocus,
};
pub use core::{MotionCore, MotionSnapshot};
pub use curve::{CurveId, CurveSample};
pub use machines::{
    ComboBurstMachine, ComboBurstState, CursorMachine, CursorState, JudgementPopups, Overlay,
    OverlayStack, OverlayState, PopupEntry, ScreenMachine, ScreenState, SkinSwitchMachine,
    SkinSwitchState, TransitionView,
};
pub use persistence::{MotionConfigStore, PersistenceError, SaveOutcome};
