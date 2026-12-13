//! A site's request forms, read from the entries the folder already pulled,
//! so their answers show offline and on a site with no newsletter. They take
//! the subscribe forms' shapes so Settings › Forms shows both in one view.

use crate::email::types::{FormQuestion, FormResponse, FormSummary};
use moss_build::vault::read_back::{request_forms as read_forms, RequestForm};
use std::path::Path;

/// One summary per request form; `sentTo` is null because answers go nowhere but the folder.
#[tauri::command]
#[specta::specta]
pub fn request_forms(project_path: String) -> Result<Vec<FormSummary>, String> {
    Ok(forms(&project_path)?.iter().map(summary).collect())
}

/// One request form's answers, newest first.
#[tauri::command]
#[specta::specta]
pub fn request_form_entries(project_path: String, form: String) -> Result<Vec<FormResponse>, String> {
    let Some(found) = forms(&project_path)?.into_iter().find(|f| f.name == form) else {
        return Ok(Vec::new());
    };
    let questions = questions(&found);
    Ok(found.entries.into_iter().rev().map(|e| FormResponse {
        id: e.seq.to_string(),
        at: u32::try_from(e.received_at).unwrap_or(u32::MAX),
        page: e.page,
        answers: e.answers,
        questions: Some(questions.clone()),
        delivery: None,
        revision: None,
        subscriber: None,
    }).collect())
}

fn forms(project_path: &str) -> Result<Vec<RequestForm>, String> {
    let root = Path::new(project_path);
    if !root.is_absolute() {
        return Err("Choose a folder.".into());
    }
    read_forms(root).map_err(|e| e.to_string())
}

fn summary(form: &RequestForm) -> FormSummary {
    let mut pages: Vec<String> = Vec::new();
    for page in form.entries.iter().filter_map(|e| e.page.as_ref()) {
        if !pages.contains(page) {
            pages.push(page.clone());
        }
    }
    FormSummary {
        scope: form.name.clone(),
        pages,
        responses: u32::try_from(form.entries.len()).unwrap_or(u32::MAX),
        not_sent: 0,
        questions: Some(questions(form)),
        sent_to: None,
    }
}

fn questions(form: &RequestForm) -> Vec<FormQuestion> {
    form.fields.iter().map(|name| FormQuestion { name: name.clone(), label: form.labels.get(name).cloned(), other_of: None }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The owner's case: a site whose request form collected answers.
    fn site_with_answers() -> tempfile::TempDir {
        let dir = tempfile::TempDir::new().unwrap();
        let forms = dir.path().join(".moss/data/forms");
        std::fs::create_dir_all(&forms).unwrap();
        std::fs::write(forms.join("entries.jsonl"), concat!(
            r#"{"seq":1,"form":"report","page":"/add/","receivedAt":1700000000,"fields":["program","topics"],"answers":{"program":"Kulturfonds","topics":["Culture","Youth"]}}"#, "\n",
            r#"{"seq":2,"form":"report","page":"/add/","receivedAt":1700000100,"fields":["program","topics"],"answers":{"program":"Jugend"}}"#, "\n",
        )).unwrap();
        dir
    }

    #[test]
    fn a_request_form_that_collected_answers_is_listed_with_no_destination() {
        let dir = site_with_answers();
        let forms = request_forms(dir.path().to_string_lossy().into_owned()).unwrap();
        assert_eq!(forms.len(), 1);
        let report = &forms[0];
        assert_eq!((report.scope.as_str(), report.responses, report.not_sent, &report.sent_to), ("report", 2, 0, &None));
        assert_eq!(report.pages, ["/add/"]);
        let names: Vec<&str> = report.questions.iter().flatten().map(|q| q.name.as_str()).collect();
        assert_eq!(names, ["program", "topics"]);
    }

    #[test]
    fn a_request_forms_answers_come_newest_first_in_unix_seconds() {
        let dir = site_with_answers();
        let entries = request_form_entries(dir.path().to_string_lossy().into_owned(), "report".into()).unwrap();
        let ids: Vec<(&str, u32)> = entries.iter().map(|e| (e.id.as_str(), e.at)).collect();
        assert_eq!(ids, [("2", 1700000100), ("1", 1700000000)]);
        assert_eq!(entries[1].answers["topics"], ["Culture", "Youth"]);
        assert_eq!(entries[0].answers["topics"], Vec::<String>::new());
        assert_eq!((entries[0].delivery, entries[0].subscriber.as_deref()), (None, None));
    }
}
