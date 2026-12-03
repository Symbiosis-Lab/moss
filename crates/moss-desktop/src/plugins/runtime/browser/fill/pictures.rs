//! Pictures an editor ignored as a made-up paste, dropped on it as files: a
//! drop from the host is a trusted event, and needs nothing of the person's
//! clipboard.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine;
use serde_json::{json, Value};

use super::{EditorFill, EditorFillPart, EditorFillPicture};
use crate::platform::FileDrag;

/// WebKit asks the page about a drag in its own process, and the page must have
/// answered before the next move of the same drag.
pub(super) const DRAG_SETTLE: Duration = Duration::from_millis(300);
/// The script's own wait for a dropped picture (`HOST_MS` in `fill_editor.js`).
const TOOK_MS: u64 = 15_000;
const STEP_MS: u64 = 5_000;
const DROPPED: &str = "dropped";

/// Drop each picture the text step left a mark for (`answer.left`) at its mark.
/// One that does not arrive is missing, and no mark outlives this.
pub async fn drop_left<S, D>(
    fill: &EditorFill,
    mut answer: Value,
    step: impl Fn(Value, u64) -> S,
    drag: impl Fn(FileDrag) -> D,
    note: impl Fn(usize, &'static str),
) -> Value
where
    S: Future<Output = Result<Value, String>>,
    D: Future<Output = ()>,
{
    let left = answer.as_object_mut().and_then(|a| a.remove("left"));
    let Some(Value::Array(left)) = left.filter(|l| l != &json!([])) else { return answer };
    // WebKit reads a dropped file only when the page asks, so every file stays until the last has settled.
    let folder = tempfile::tempdir();
    let (mut placed, mut missing) = (0, Vec::new());
    for spot in &left {
        let number = spot["picture"].as_u64().unwrap_or(0) as usize;
        let file = folder.as_ref().ok().and_then(|dir| write(dir.path(), number, picture(fill, number)?));
        let dropped = match file {
            Some(file) => drop_one(fill, spot, file, &step, &drag).await,
            None => "no-file",
        };
        if dropped == DROPPED { placed += 1 } else { missing.push(spot["url"].clone()) }
        note(number, dropped);
    }
    let marks: Vec<&Value> = left.iter().map(|l| &l["mark"]).collect();
    let _ = step(json!({ "step": "unmark", "target": fill.editor.body, "marks": marks }), STEP_MS).await;
    answer["placed"] = json!(answer["placed"].as_u64().unwrap_or(0) + placed);
    if let Some(all) = answer["missing"].as_array_mut() {
        all.extend(missing);
    }
    answer
}

/// How one drop ended, in the log's fixed words.
async fn drop_one<S, D>(fill: &EditorFill, spot: &Value, file: PathBuf, step: &impl Fn(Value, u64) -> S, drag: &impl Fn(FileDrag) -> D) -> &'static str
where
    S: Future<Output = Result<Value, String>>,
    D: Future<Output = ()>,
{
    let body = &fill.editor.body;
    let Ok(at) = step(json!({ "step": "spot", "target": body, "mark": spot["mark"] }), STEP_MS).await else { return "cut-off" };
    let (Some(x), Some(y)) = (at["x"].as_f64(), at["y"].as_f64()) else { return "no-place" };
    drag(FileDrag::Over { file, x, y }).await;
    drag(FileDrag::Drop).await;
    let took = step(json!({ "step": "took", "target": body, "held": at["held"] }), TOOK_MS + STEP_MS).await;
    drag(FileDrag::End).await;
    match took {
        Ok(took) if took["placed"] == true => DROPPED,
        Ok(_) => "not-taken",
        Err(_) => "cut-off",
    }
}

/// The fill's picture `number`, counted from 1 over those moss could read, as the script's marks are.
fn picture(fill: &EditorFill, number: usize) -> Option<&EditorFillPicture> {
    let read = fill.parts.iter().filter_map(|p| match p {
        EditorFillPart::Picture { picture } if !picture.base64.is_empty() => Some(picture),
        _ => None,
    });
    read.enumerate().find(|(i, _)| i + 1 == number).map(|(_, p)| p)
}

/// A plugin names the picture, so only the name's last part is used.
fn write(folder: &Path, number: usize, picture: &EditorFillPicture) -> Option<PathBuf> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(&picture.base64).ok()?;
    let own = folder.join(number.to_string());
    std::fs::create_dir(&own).ok()?;
    let file = own.join(Path::new(&picture.name).file_name()?);
    std::fs::write(&file, bytes).ok()?;
    Some(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn fill(names: &[(&str, &str)]) -> EditorFill {
        let parts: Vec<Value> = names.iter().map(|(name, base64)| json!({ "picture": { "url": name, "name": name, "type": "image/png", "base64": base64 } })).collect();
        serde_json::from_value(json!({ "editor": { "body": "#ed" }, "parts": parts })).unwrap()
    }

    fn left(numbers: &[(u32, &str)]) -> Value {
        let left: Vec<Value> = numbers.iter().map(|(n, url)| json!({ "picture": n, "mark": format!("m{n}"), "url": url })).collect();
        json!({ "result": "filled", "placed": 1, "missing": ["gone.png"], "left": left })
    }

    /// What the page was asked and given, and the answer, when `spot` and `took` end as given.
    async fn run(fill: EditorFill, answer: Value, spot: Result<Value, String>, took: Result<Value, String>) -> (Vec<String>, Value) {
        let said = RefCell::new(Vec::new());
        let out = drop_left(
            &fill,
            answer,
            |job, _| {
                said.borrow_mut().push(job["step"].as_str().unwrap().to_string());
                let answer = match job["step"].as_str() { Some("spot") => spot.clone(), Some("took") => took.clone(), _ => Ok(json!({})) };
                async move { answer }
            },
            |drag| {
                said.borrow_mut().push(match drag {
                    FileDrag::Over { file, .. } => format!("{}={}", file.file_name().unwrap().to_string_lossy(), std::fs::read_to_string(&file).unwrap()),
                    FileDrag::Drop => "drop".into(),
                    FileDrag::End => "end".into(),
                });
                async {}
            },
            |_, _| (),
        )
        .await;
        (said.into_inner(), out)
    }

    fn at() -> Result<Value, String> {
        Ok(json!({ "x": 1.0, "y": 2.0, "held": 0 }))
    }

    #[tokio::test]
    async fn each_left_picture_is_dropped_as_its_own_file_numbered_over_those_moss_read() {
        // "YQ==" is a, "Yg==" is b; the unread one has no mark of its own.
        let fill = fill(&[("unread.png", ""), ("a.png", "YQ=="), ("../../b.png", "Yg==")]);
        let (said, out) = run(fill, left(&[(1, "a"), (2, "b")]), at(), Ok(json!({ "placed": true }))).await;
        assert_eq!(said, ["spot", "a.png=a", "drop", "took", "end", "spot", "b.png=b", "drop", "took", "end", "unmark"]);
        assert_eq!(out, json!({ "result": "filled", "placed": 3, "missing": ["gone.png"] }));
    }

    #[tokio::test]
    async fn a_picture_that_does_not_arrive_is_missing_and_the_marks_still_go() {
        for (spot, took) in [(Err("cut off".to_string()), at()), (Ok(json!({})), at()), (at(), Err("cut off".into())), (at(), Ok(json!({ "placed": false })))] {
            let (said, out) = run(fill(&[("a.png", "YQ==")]), left(&[(1, "a")]), spot, took).await;
            assert_eq!(out, json!({ "result": "filled", "placed": 1, "missing": ["gone.png", "a"] }));
            assert_eq!(said.last().unwrap(), "unmark");
        }
    }

    #[tokio::test]
    async fn nothing_left_asks_the_page_nothing() {
        let (said, out) = run(fill(&[("a.png", "YQ==")]), left(&[]), at(), at()).await;
        assert_eq!((said.len(), out), (0, json!({ "result": "filled", "placed": 1, "missing": ["gone.png"] })));
    }
}
