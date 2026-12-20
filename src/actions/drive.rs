//! Running the steps against one page over CDP.

use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::actions::steps::{Step, StepResult};
use crate::cdp::CdpClient;
use crate::error::Error;

/// How often a wait polls the page.
const POLL_INTERVAL: Duration = Duration::from_millis(50);
/// How long the page is given to react to a click before the step ends.
const CLICK_SETTLE: Duration = Duration::from_millis(150);
/// How long `waitFor` polls before it gives up.
const WAIT_LIMIT: Duration = Duration::from_secs(5);

/// Script that focuses the element and reports whether it exists.
const FOCUS_SCRIPT: &str = concat!(
    "(function(){var el=document.querySelector(%SEL%);",
    "if(!el)return{found:false};el.focus();return{found:true};})()"
);
/// Script that reports the box of the element.
const BOX_SCRIPT: &str = concat!(
    "(function(){var el=document.querySelector(%SEL%);if(!el)return{found:false};",
    "var r=el.getBoundingClientRect();",
    "return{found:true,x:r.x,y:r.y,width:r.width,height:r.height};})()"
);
/// Script that reports the current value of the element.
const VALUE_SCRIPT: &str = concat!(
    "(function(){var el=document.querySelector(%SEL%);if(!el)return{found:false};",
    "return{found:true,value:(el.value===undefined?el.textContent:el.value)};})()"
);
/// Script that reports the visible text of the element.
const TEXT_SCRIPT: &str = concat!(
    "(function(){var el=document.querySelector(%SEL%);if(!el)return{found:false};",
    "return{found:true,value:(el.innerText===undefined?el.textContent:el.innerText)};})()"
);
/// Script that reports one attribute of the element.
const ATTRIBUTE_SCRIPT: &str = concat!(
    "(function(){var el=document.querySelector(%SEL%);if(!el)return{found:false};",
    "return{found:true,value:el.getAttribute(%ATTR%)};})()"
);
/// Script that tells whether the selector matches an element.
const WAIT_SCRIPT: &str = "document.querySelector(%SEL%)!==null";

/// Navigates to `url` and waits until the document is complete. A navigation
/// destroys the execution context, so an evaluation can fail or answer from
/// the previous page while the new one loads.
pub fn open_url(client: &mut CdpClient, url: &str, timeout: Duration) -> Result<(), Error> {
    let navigated = client.call("Page.navigate", json!({ "url": url }))?;
    if let Some(text) = navigated.get("errorText").and_then(Value::as_str) {
        return Err(Error::Cdp(format!("cannot open {url}: {text}")));
    }
    let deadline = Instant::now() + timeout;
    loop {
        let last = match evaluate_value(client, "document.readyState") {
            Ok(Some(value)) if value.as_str() == Some("complete") => return Ok(()),
            Ok(value) => format!("the document is {}", text_of(&value.unwrap_or(Value::Null))),
            Err(error) => error.to_string(),
        };
        if Instant::now() >= deadline {
            return Err(Error::Cdp(format!("{url} never finished loading: {last}")));
        }
        thread::sleep(POLL_INTERVAL);
    }
}

/// Runs every step in order and reports what each one produced. A step that
/// the engine cannot carry out is reported and never stops the ones after it.
pub fn run_steps(client: &mut CdpClient, steps: &[Step], timeout: Duration) -> Vec<StepResult> {
    steps
        .iter()
        .map(|step| {
            let started = Instant::now();
            let outcome = run_step(client, step, timeout);
            let ms = started.elapsed().as_millis() as u64;
            match outcome {
                Ok(value) => StepResult::ok(step, value, ms),
                Err(error) => StepResult::failed(step, error.to_string(), ms),
            }
        })
        .collect()
}

/// Runs one step. `timeout` only bounds `waitFor`.
fn run_step(
    client: &mut CdpClient,
    step: &Step,
    timeout: Duration,
) -> Result<Option<String>, Error> {
    match step {
        Step::Evaluate { expression } => {
            Ok(evaluate_value(client, expression)?.map(|v| text_of(&v)))
        }
        Step::Type { selector, text } => type_text(client, selector, text),
        Step::Click { selector } => click(client, selector),
        Step::WaitFor { selector } => wait_for(client, selector, timeout.min(WAIT_LIMIT)),
        Step::Read {
            selector,
            attribute,
        } => read(client, selector, attribute.as_deref()),
    }
}

/// Focuses the element, sends the text through the input domain and checks
/// that the element really took it.
fn type_text(client: &mut CdpClient, selector: &str, text: &str) -> Result<Option<String>, Error> {
    found_object(client, &fill(FOCUS_SCRIPT, selector), selector)?;
    client.call("Input.insertText", json!({ "text": text }))?;
    let answer = found_object(client, &fill(VALUE_SCRIPT, selector), selector)?;
    let value = text_of(answer.get("value").unwrap_or(&Value::Null));
    if !value.contains(text) {
        return Err(Error::Cdp(format!(
            "the value of {selector} is {value:?} after typing {text:?}"
        )));
    }
    Ok(Some(value))
}

/// Sends a real mouse click at the centre of the element's box.
fn click(client: &mut CdpClient, selector: &str) -> Result<Option<String>, Error> {
    let boxed = found_object(client, &fill(BOX_SCRIPT, selector), selector)?;
    let width = boxed.get("width").and_then(Value::as_f64).unwrap_or(0.0);
    let height = boxed.get("height").and_then(Value::as_f64).unwrap_or(0.0);
    if width <= 0.0 || height <= 0.0 {
        return Err(Error::Cdp(format!(
            "{selector} has no box to click ({width}x{height})"
        )));
    }
    let x = boxed.get("x").and_then(Value::as_f64).unwrap_or(0.0) + width / 2.0;
    let y = boxed.get("y").and_then(Value::as_f64).unwrap_or(0.0) + height / 2.0;
    // The move only sets the hover state: the press and the release are what
    // click, so an engine without it still gets its chance.
    let _ = client.call(
        "Input.dispatchMouseEvent",
        json!({ "type": "mouseMoved", "x": x, "y": y }),
    );
    for kind in ["mousePressed", "mouseReleased"] {
        client.call(
            "Input.dispatchMouseEvent",
            json!({ "type": kind, "x": x, "y": y, "button": "left", "clickCount": 1 }),
        )?;
    }
    // The engine may dispatch input on its own schedule; give the page a
    // moment to react before the next step reads it.
    thread::sleep(CLICK_SETTLE);
    Ok(Some(format!("{x:.0},{y:.0}")))
}

/// Polls until the selector matches an element.
fn wait_for(
    client: &mut CdpClient,
    selector: &str,
    limit: Duration,
) -> Result<Option<String>, Error> {
    let script = fill(WAIT_SCRIPT, selector);
    let deadline = Instant::now() + limit;
    loop {
        let present = evaluate_value(client, &script)?
            .and_then(|value| value.as_bool())
            .unwrap_or(false);
        if present {
            return Ok(Some(selector.to_string()));
        }
        if Instant::now() >= deadline {
            return Err(Error::Cdp(format!("{selector} never appeared")));
        }
        thread::sleep(POLL_INTERVAL);
    }
}

/// Reads the visible text of the element, or one of its attributes.
fn read(
    client: &mut CdpClient,
    selector: &str,
    attribute: Option<&str>,
) -> Result<Option<String>, Error> {
    let script = match attribute {
        Some(attribute) => fill_attribute(ATTRIBUTE_SCRIPT, selector, attribute),
        None => fill(TEXT_SCRIPT, selector),
    };
    let answer = found_object(client, &script, selector)?;
    let value = answer.get("value").cloned().unwrap_or(Value::Null);
    if value.is_null() {
        let what = match attribute {
            Some(attribute) => format!("{selector} has no attribute {attribute}"),
            None => format!("{selector} has no text"),
        };
        return Err(Error::Cdp(what));
    }
    Ok(Some(text_of(&value)))
}

/// Evaluates an expression and returns its value, or `None` when the
/// expression answered `undefined`.
fn evaluate_value(client: &mut CdpClient, expression: &str) -> Result<Option<Value>, Error> {
    let result = client.call(
        "Runtime.evaluate",
        json!({ "expression": expression, "returnByValue": true, "awaitPromise": false }),
    )?;
    if let Some(details) = result.get("exceptionDetails") {
        return Err(Error::Cdp(format!(
            "the expression threw: {}",
            thrown(details)
        )));
    }
    let value = result
        .get("result")
        .ok_or_else(|| Error::Cdp(format!("the expression answered {result}")))?;
    if value.get("subtype").and_then(Value::as_str) == Some("error") {
        let description = value
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("no description");
        return Err(Error::Cdp(format!("the expression threw: {description}")));
    }
    Ok(value.get("value").cloned())
}

/// The message of a thrown expression, from wherever the engine put it.
fn thrown(details: &Value) -> String {
    let text = details
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or("no message");
    let description = details
        .get("exception")
        .and_then(|exception| exception.get("description"))
        .and_then(Value::as_str);
    match description {
        Some(description) => format!("{text}: {description}"),
        None => text.to_string(),
    }
}

/// Runs a script that answers `{found, ...}` and fails when the selector
/// matches nothing.
fn found_object(client: &mut CdpClient, script: &str, selector: &str) -> Result<Value, Error> {
    let answer = evaluate_value(client, script)?
        .ok_or_else(|| Error::Cdp(format!("{selector} answered nothing")))?;
    if answer.get("found").and_then(Value::as_bool) != Some(true) {
        return Err(Error::Cdp(format!("no element matches {selector}")));
    }
    Ok(answer)
}

/// Puts the selector into a script template.
fn fill(template: &str, selector: &str) -> String {
    template.replace("%SEL%", &quote(selector))
}

/// Puts the selector and the attribute into a script template.
fn fill_attribute(template: &str, selector: &str, attribute: &str) -> String {
    fill(template, selector).replace("%ATTR%", &quote(attribute))
}

/// A JavaScript string literal for `text`.
fn quote(text: &str) -> String {
    Value::String(text.to_string()).to_string()
}

/// The value of an expression as text.
fn text_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}
