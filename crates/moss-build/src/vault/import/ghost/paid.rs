//! A paid Ghost post is gated by a list in `.moss/lists/` of the addresses
//! that may read it: its paying and complimentary members. Only the `email`
//! column leaves the members file; the file itself stays where `handoff` keeps it.
use std::{collections::{BTreeMap, BTreeSet}, fs, path::Path};
use serde_json::Value;
use super::{bundle::Bundle, text};
use crate::config::lists::{MAX_BYTES, MAX_ROWS};
use moss_core::frontmatter::members::ListName;

const EVERYONE: &str = "paid members";

struct Member {
    email: String,
    /// Ids of the tiers the member holds; `None` where the export does not say.
    tiers: Option<BTreeSet<String>>,
}

struct Gate {
    /// Only members holding one of these tiers; `None` is every paying member.
    tiers: Option<BTreeSet<String>>,
    pages: Vec<String>,
}

pub(super) struct Gates {
    members: Vec<Member>,
    lists: BTreeMap<String, Gate>,
}

impl Gates {
    pub(super) fn read(bundle: &mut Bundle) -> Result<Self, String> {
        let mut members = Vec::new();
        if let Some(bytes) = bundle.read("members.json")? {
            let file: Value = serde_json::from_slice(&bytes).map_err(|_| "The members file is not valid JSON.".to_string())?;
            for member in file["members"].as_array().into_iter().flatten() {
                let Some(email) = text(member, "email").map(str::trim) else { continue };
                // A comma, quote or line break would split or quote the column.
                if !matches!(text(member, "status"), Some("paid" | "comped")) || email.is_empty() || email.contains([',', '"', '\r', '\n']) { continue; }
                let tiers = member["tiers"].as_array().map(|t| t.iter().filter_map(|t| text(t, "id").map(str::to_string)).collect());
                members.push(Member { email: email.to_string(), tiers });
            }
        }
        Ok(Self { members, lists: BTreeMap::new() })
    }

    /// The list that gates `post`, which is named by that page from now on.
    pub(super) fn gate(&mut self, slug: &str, post: &Value, links: &[Value], products: &[Value], report: &mut Vec<String>) -> String {
        let tiers: BTreeSet<String> = links.iter()
            .filter(|link| link["post_id"] == post["id"])
            .filter_map(|link| text(link, "product_id").map(str::to_string))
            .collect();
        let limited = text(post, "visibility") == Some("tiers");
        // A tier set is only a smaller list where the export says which tier each member holds.
        let known = limited && !tiers.is_empty() && self.members.iter().all(|m| m.tiers.is_some());
        if limited && !known {
            report.push(format!("{slug}: limited to some tiers in Ghost; every paying member can read it, since the export does not say which tier each member holds."));
        }
        let name = if known {
            let names: Vec<_> = tiers.iter().map(|id| products.iter().find(|p| text(p, "id") == Some(id)).and_then(|p| text(p, "name")).unwrap_or(id)).collect();
            let named = format!("paid {}", names.join(" ")).to_lowercase();
            let taken = self.lists.get(&named).is_some_and(|g| g.tiers.as_ref() != Some(&tiers));
            if ListName::parse(&named).is_some() && !taken { named } else { format!("paid tiers {}", self.lists.len() + 1) }
        } else {
            EVERYONE.to_string()
        };
        self.lists.entry(name.clone()).or_insert(Gate { tiers: known.then_some(tiers), pages: Vec::new() }).pages.push(slug.to_string());
        name
    }

    pub(super) fn write(&self, folder: &Path, report: &mut Vec<String>) -> Result<(), String> {
        if self.lists.is_empty() { return Ok(()); }
        let dir = folder.join(".moss/lists");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        // The addresses must be ignored by git before they are written.
        crate::infra::moss_paths::ensure_moss_gitignore(&folder.join(".moss"))?;
        for (name, gate) in &self.lists {
            let emails: BTreeSet<&str> = self.members.iter()
                .filter(|m| gate.tiers.as_ref().is_none_or(|t| m.tiers.as_ref().is_some_and(|mine| !mine.is_disjoint(t))))
                .map(|m| m.email.as_str())
                .collect();
            let mut body = String::from("email\n");
            emails.iter().for_each(|email| { body.push_str(email); body.push('\n'); });
            let file = format!("{name}.csv");
            let pages = gate.pages.join(", ");
            if dir.join(&file).exists() {
                report.push(format!(".moss/lists/{file} already exists and was kept as it is; {pages} names it."));
                continue;
            }
            if emails.len() > MAX_ROWS || body.len() as u64 > MAX_BYTES {
                report.push(format!(".moss/lists/{file} is empty: {} paying members is over the {MAX_ROWS}-address, {} KB cap, so {pages} stays closed to everyone.", emails.len(), MAX_BYTES / 1024));
                body = "email\n".into();
            } else {
                report.push(format!(".moss/lists/{file} holds {} addresses of paying members, kept out of git; {pages} names it.", emails.len()));
            }
            // allow:raw_write a list the person owns in the vault, never regenerated output
            fs::write(dir.join(&file), body).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
