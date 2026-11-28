//! The sketcher's commands, shared by the window's shell and the UI tests' bridge, so both
//! drive the same code: open, edit, view, finish, cancel.

use flow_core::doc::{Doc, Op};
use flow_sketch::{Cmd, SketchMode};
use serde_json::Value;

/// What a sketch command asks of its caller.
pub enum Reply {
    /// The sketch as it now is, for the window to draw.
    View(Value),
    /// Finished: apply this edit to the model (one undo step); the boundaries named lost all
    /// their edges and need repair.
    Finish(Op, Vec<String>),
    /// Cancelled: the model is as it was.
    Closed,
}

/// mm per screen pixel from the window, kept sensible.
fn px(args: &Value) -> f64 {
    args["px"].as_f64().filter(|p| p.is_finite() && *p > 0.0).unwrap_or(1.0).clamp(1e-6, 1e6)
}

/// Run sketch command `cmd` (sketch_open, sketch_cmd, sketch_view, sketch_finish,
/// sketch_cancel) with `args` on the open sketch in `slot`.
pub fn command(slot: &mut Option<SketchMode>, doc: &Doc, cmd: &str, args: &Value) -> Result<Reply, String> {
    match cmd {
        "sketch_open" => {
            let sm = SketchMode::open(&doc.m)?;
            let v = sm.session.view(px(args));
            *slot = Some(sm);
            Ok(Reply::View(v))
        }
        "sketch_cmd" => {
            let sm = slot.as_mut().ok_or("No sketch is open.")?;
            let c: Cmd = serde_json::from_value(args["cmd"].clone()).map_err(|e| format!("That sketch command could not be read: {e}"))?;
            sm.session.apply(c)?;
            Ok(Reply::View(sm.session.view(px(args))))
        }
        "sketch_view" => Ok(Reply::View(slot.as_ref().ok_or("No sketch is open.")?.session.view(px(args)))),
        "sketch_finish" => {
            let sm = slot.as_ref().ok_or("No sketch is open.")?;
            let (op, lost) = sm.finish(&doc.m)?;
            Ok(Reply::Finish(op, lost))
        }
        "sketch_cancel" => {
            *slot = None;
            Ok(Reply::Closed)
        }
        _ => Err(format!("Unknown sketch command {cmd}.")),
    }
}

/// The message for boundaries left without edges.
pub fn lost_note(lost: &[String]) -> Option<String> {
    (!lost.is_empty()).then(|| format!("The sketch no longer has the edges of {}: {} kept with no edges, to be given edges again (Checks lists {}).", lost.join(", "), if lost.len() == 1 { "it is" } else { "they are" }, if lost.len() == 1 { "it" } else { "them" }))
}
