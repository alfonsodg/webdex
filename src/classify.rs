//! Page classification: which engine goes first, and what comes next.

use serde::{Deserialize, Serialize};

use crate::probe::Signals;

/// The engines webdex can drive, from lightest to heaviest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    Tinybrowser,
    Lightpanda,
    Obscura,
    Chrome,
}

impl Engine {
    /// Every engine in ladder order.
    pub const ALL: [Engine; 4] = [
        Engine::Tinybrowser,
        Engine::Lightpanda,
        Engine::Obscura,
        Engine::Chrome,
    ];

    /// Stable lowercase name used on the command line and in JSON.
    pub fn name(self) -> &'static str {
        match self {
            Engine::Tinybrowser => "tinybrowser",
            Engine::Lightpanda => "lightpanda",
            Engine::Obscura => "obscura",
            Engine::Chrome => "chrome",
        }
    }

    /// Parses a name produced by [`Engine::name`].
    pub fn parse(name: &str) -> Option<Engine> {
        Engine::ALL
            .into_iter()
            .find(|engine| engine.name() == name.trim().to_ascii_lowercase())
    }

    /// The next heavier engine, or `None` at the top of the ladder.
    pub fn heavier(self) -> Option<Engine> {
        match self {
            Engine::Tinybrowser => Some(Engine::Lightpanda),
            Engine::Lightpanda => Some(Engine::Obscura),
            Engine::Obscura => Some(Engine::Chrome),
            Engine::Chrome => None,
        }
    }
}

/// Why an engine was chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// The page looks static: enough text, little script.
    Static,
    /// The page needs JavaScript to show its content.
    NeedsJavaScript,
    /// The page looks bot-protected.
    BotProtected,
    /// The page uses APIs the light engines do not implement.
    ExoticApis,
    /// The probe could not read the page, so the most tolerant light engine goes first.
    ProbeFailed,
    /// The caller forced this engine.
    Forced,
    /// The previous engine failed, went over budget or returned an unusable page.
    Escalated,
}

/// The engine chosen for the first attempt and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decision {
    pub engine: Engine,
    pub reason: Reason,
}

/// Chooses the first engine from the probe signals.
///
/// A probe that could not read the page means the light engines may hit a bot
/// wall or an error page, so the most tolerant light engine goes first. When
/// the probe worked, the most demanding signal wins: exotic APIs, then bot
/// protection, then JavaScript, and the lightest engine for everything else.
pub fn choose(signals: &Signals, probe_ok: bool) -> Decision {
    if !probe_ok {
        return Decision {
            engine: Engine::Obscura,
            reason: Reason::ProbeFailed,
        };
    }
    if signals.exotic_apis {
        return Decision {
            engine: Engine::Chrome,
            reason: Reason::ExoticApis,
        };
    }
    if signals.bot_protection {
        return Decision {
            engine: Engine::Obscura,
            reason: Reason::BotProtected,
        };
    }
    if signals.needs_javascript {
        return Decision {
            engine: Engine::Lightpanda,
            reason: Reason::NeedsJavaScript,
        };
    }
    Decision {
        engine: Engine::Tinybrowser,
        reason: Reason::Static,
    }
}
