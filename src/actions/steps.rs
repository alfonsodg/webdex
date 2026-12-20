//! The steps an actions probe runs, and what each one answered.

use std::fmt;

use serde::Serialize;

use crate::error::Error;

/// One thing to do on a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Run a JavaScript expression and report its value.
    Evaluate { expression: String },
    /// Focus the element and send text to it.
    Type { selector: String, text: String },
    /// Click the centre of the element's box with real mouse events.
    Click { selector: String },
    /// Poll until the selector matches an element.
    WaitFor { selector: String },
    /// Read the visible text of the element, or one of its attributes.
    Read {
        selector: String,
        attribute: Option<String>,
    },
}

impl Step {
    /// Parses one step: a keyword and its argument.
    ///
    /// `evaluate` takes the rest of the line as JavaScript, `click` and
    /// `waitFor` take a selector, `type` takes a selector and the text to send
    /// separated by `|`, and `read` takes a selector optionally followed by
    /// `@attribute`.
    pub fn parse(line: &str) -> Result<Step, Error> {
        let line = line.trim();
        let (keyword, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        match keyword.to_ascii_lowercase().as_str() {
            "evaluate" => Ok(Step::Evaluate {
                expression: required(rest, "evaluate needs an expression")?,
            }),
            "type" => {
                let Some((selector, text)) = rest.split_once('|') else {
                    return Err(Error::Config(
                        "type needs a selector and a text separated by |".to_string(),
                    ));
                };
                Ok(Step::Type {
                    selector: required(selector, "type needs a selector")?,
                    text: required(text, "type needs a text")?,
                })
            }
            "click" => Ok(Step::Click {
                selector: required(rest, "click needs a selector")?,
            }),
            "waitfor" => Ok(Step::WaitFor {
                selector: required(rest, "waitFor needs a selector")?,
            }),
            "read" => {
                let (selector, attribute) = match rest.rsplit_once('@') {
                    Some((selector, attribute)) => (selector, Some(attribute)),
                    None => (rest, None),
                };
                Ok(Step::Read {
                    selector: required(selector, "read needs a selector")?,
                    attribute: attribute
                        .map(|name| required(name, "read needs an attribute name after @"))
                        .transpose()?,
                })
            }
            _ => Err(Error::Config(format!("unknown step '{keyword}'"))),
        }
    }

    /// The keyword the step was written with.
    pub fn kind(&self) -> &'static str {
        match self {
            Step::Evaluate { .. } => "evaluate",
            Step::Type { .. } => "type",
            Step::Click { .. } => "click",
            Step::WaitFor { .. } => "waitFor",
            Step::Read { .. } => "read",
        }
    }
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Step::Evaluate { expression } => write!(f, "evaluate {expression}"),
            Step::Type { selector, text } => write!(f, "type {selector} | {text}"),
            Step::Click { selector } => write!(f, "click {selector}"),
            Step::WaitFor { selector } => write!(f, "waitFor {selector}"),
            Step::Read {
                selector,
                attribute: None,
            } => write!(f, "read {selector}"),
            Step::Read {
                selector,
                attribute: Some(attribute),
            } => write!(f, "read {selector}@{attribute}"),
        }
    }
}

/// What one step produced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StepResult {
    /// The step, as it is written in the plan.
    pub step: String,
    /// The keyword of the step.
    pub kind: &'static str,
    /// Whether the engine carried the step out.
    pub ok: bool,
    /// What the step read or evaluated, when it produced something.
    pub value: Option<String>,
    /// Why the step failed, when it did.
    pub error: Option<String>,
    /// How long the step took, in milliseconds.
    pub ms: u64,
}

impl StepResult {
    /// A step the engine carried out, with what it produced.
    pub fn ok(step: &Step, value: Option<String>, ms: u64) -> StepResult {
        StepResult {
            step: step.to_string(),
            kind: step.kind(),
            ok: true,
            value,
            error: None,
            ms,
        }
    }

    /// A step the engine could not carry out, with the reason.
    pub fn failed(step: &Step, error: impl Into<String>, ms: u64) -> StepResult {
        StepResult {
            step: step.to_string(),
            kind: step.kind(),
            ok: false,
            value: None,
            error: Some(error.into()),
            ms,
        }
    }
}

/// Trims `value` and fails when nothing is left.
fn required(value: &str, message: &str) -> Result<String, Error> {
    let value = value.trim();
    if value.is_empty() {
        return Err(Error::Config(message.to_string()));
    }
    Ok(value.to_string())
}
