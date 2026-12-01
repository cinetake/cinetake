//! Equality projects only supported 1.0 guide content; package transport metadata,
//! declarations, extensions and ignored newer-minor members do not revise a guide.
use super::*;
use serde_json::{Map, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::scene_package::shotlist) enum Field {
    Instruction,
    Narration,
    TargetDuration,
    Title,
    Scene,
    Order,
    Reference,
    Language,
    Canvas,
    Presence,
    FileHash,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::scene_package::shotlist) enum Subject {
    Guide,
    Shot(String),
    Scene(String),
    File(String),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::scene_package::shotlist) struct Change {
    pub subject: Subject,
    pub field: Field,
    pub from: Option<Value>,
    pub to: Option<Value>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::scene_package::shotlist) struct RevisedShot {
    pub shot_id: String,
    pub from: String,
    pub to: String,
    pub fields: Vec<Field>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::scene_package::shotlist) struct UpdateDelta {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub revised: Vec<RevisedShot>,
    pub presentation: Vec<Change>,
    pub canvas_changed: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::scene_package::shotlist) enum UpdateRefusal {
    SameOriginRevision,
    UnchangedShotRevision {
        shot_id: String,
        revision: String,
        fields: Vec<Field>,
    },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::scene_package::shotlist) enum UpdateDecision {
    NoOp,
    Separate,
    Refused(Vec<UpdateRefusal>),
    Update(UpdateDelta),
}

const SHOT_FIELDS: &[&str] = &[
    "id",
    "order",
    "sceneId",
    "revision",
    "title",
    "instruction",
    "narrationText",
    "targetDuration",
    "referenceMediaId",
];
const CONTENT_FIELDS: &[(Field, &str)] = &[
    (Field::Instruction, "instruction"),
    (Field::Narration, "narrationText"),
    (Field::TargetDuration, "targetDuration"),
];
const PRESENTATION_FIELDS: &[(Field, &str)] = &[
    (Field::Title, "title"),
    (Field::Scene, "sceneId"),
    (Field::Order, "order"),
    (Field::Reference, "referenceMediaId"),
];

#[derive(PartialEq, Eq)]
struct Content {
    language: Option<Value>,
    canvas: Value,
    scenes: BTreeMap<String, Value>,
    shots: BTreeMap<String, Value>,
    files: BTreeMap<String, Value>,
}
impl Content {
    fn new(manifest: &Manifest) -> Self {
        let raw = &manifest.raw;
        let mut canvas = pick(
            &raw["canvas"],
            &["width", "height", "frameRate", "sampleRate"],
        );
        canvas["frameRate"] = pick(&raw["canvas"]["frameRate"], &["num", "den"]);
        Self {
            language: raw.get("language").cloned(),
            canvas,
            scenes: entries(raw, "scenes", "id", &["id", "order", "title"]),
            shots: entries(raw, "shots", "id", SHOT_FIELDS),
            // Bytes are checked against the archive on admission; the accepted
            // B2/B3 revision recipe identifies files by path and content hash.
            files: entries(raw, "files", "path", &["path", "sha256"]),
        }
    }
}

/// Private local session identity of supported guide content. This is not the
/// external B2 revision recipe and does not assign freshness to a revision token.
pub(super) fn content_key(manifest: &Manifest) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let content = Content::new(manifest);
    let mut value = serde_json::json!([
        "ct-guided-plan-content-v1",
        content.language,
        content.canvas,
        content.scenes,
        content.shots,
        content.files
    ]);
    fn sorted(value: &mut Value) {
        match value {
            Value::Object(map) => {
                let mut fields = std::mem::take(map).into_iter().collect::<Vec<_>>();
                fields.sort_by(|a, b| a.0.cmp(&b.0));
                for (key, mut child) in fields {
                    sorted(&mut child);
                    map.insert(key, child);
                }
            }
            Value::Array(items) => {
                for child in items {
                    sorted(child)
                }
            }
            _ => {}
        }
    }
    sorted(&mut value);
    Sha256::digest(serde_json::to_vec(&value).expect("validated JSON values serialize")).into()
}
fn pick(raw: &Value, keys: &[&str]) -> Value {
    Value::Object(
        keys.iter()
            .filter_map(|key| raw.get(*key).map(|v| ((*key).into(), v.clone())))
            .collect::<Map<_, _>>(),
    )
}
fn entries(root: &Value, key: &str, id: &str, fields: &[&str]) -> BTreeMap<String, Value> {
    root.get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|raw| {
            raw.get(id)
                .and_then(Value::as_str)
                .map(|id| (id.to_owned(), pick(raw, fields)))
        })
        .collect()
}

pub(super) fn decision(old: &Manifest, new: &Manifest) -> UpdateDecision {
    if old.project_ref != new.project_ref {
        return UpdateDecision::Separate;
    }
    let a = Content::new(old);
    let b = Content::new(new);
    if old.revision == new.revision {
        return if a == b {
            UpdateDecision::NoOp
        } else {
            UpdateDecision::Refused(vec![UpdateRefusal::SameOriginRevision])
        };
    }
    let mut delta = UpdateDelta::default();
    let mut refusals = Vec::new();
    for (id, next) in &b.shots {
        let Some(previous) = a.shots.get(id) else {
            delta.added.push(id.clone());
            continue;
        };
        let fields = changed_fields(previous, next, CONTENT_FIELDS);
        let from = previous["revision"]
            .as_str()
            .expect("admitted shot revision");
        let to = next["revision"].as_str().expect("admitted shot revision");
        if from == to && !fields.is_empty() {
            refusals.push(UpdateRefusal::UnchangedShotRevision {
                shot_id: id.clone(),
                revision: to.into(),
                fields,
            });
        } else if from != to {
            delta.revised.push(RevisedShot {
                shot_id: id.clone(),
                from: from.into(),
                to: to.into(),
                fields,
            });
        }
        for (field, key) in PRESENTATION_FIELDS {
            add_change(
                &mut delta,
                Subject::Shot(id.clone()),
                *field,
                previous.get(*key),
                next.get(*key),
            );
        }
    }
    if !refusals.is_empty() {
        return UpdateDecision::Refused(refusals);
    }
    delta.removed = a
        .shots
        .keys()
        .filter(|id| !b.shots.contains_key(*id))
        .cloned()
        .collect();
    add_change(
        &mut delta,
        Subject::Guide,
        Field::Language,
        a.language.as_ref(),
        b.language.as_ref(),
    );
    delta.canvas_changed = a.canvas != b.canvas;
    add_change(
        &mut delta,
        Subject::Guide,
        Field::Canvas,
        Some(&a.canvas),
        Some(&b.canvas),
    );
    for (id, scene) in &b.scenes {
        match a.scenes.get(id) {
            Some(previous) => {
                for (field, key) in [(Field::Title, "title"), (Field::Order, "order")] {
                    add_change(
                        &mut delta,
                        Subject::Scene(id.clone()),
                        field,
                        previous.get(key),
                        scene.get(key),
                    );
                }
            }
            None => add_change(
                &mut delta,
                Subject::Scene(id.clone()),
                Field::Presence,
                None,
                Some(scene),
            ),
        }
    }
    for (id, scene) in &a.scenes {
        if !b.scenes.contains_key(id) {
            add_change(
                &mut delta,
                Subject::Scene(id.clone()),
                Field::Presence,
                Some(scene),
                None,
            );
        }
    }
    for (path, file) in &b.files {
        add_change(
            &mut delta,
            Subject::File(path.clone()),
            Field::FileHash,
            a.files.get(path).and_then(|v| v.get("sha256")),
            file.get("sha256"),
        );
    }
    for (path, file) in &a.files {
        if !b.files.contains_key(path) {
            add_change(
                &mut delta,
                Subject::File(path.clone()),
                Field::FileHash,
                file.get("sha256"),
                None,
            );
        }
    }
    UpdateDecision::Update(delta)
}
fn changed_fields(a: &Value, b: &Value, fields: &[(Field, &str)]) -> Vec<Field> {
    fields
        .iter()
        .filter(|(_, key)| a.get(*key) != b.get(*key))
        .map(|(field, _)| *field)
        .collect()
}
fn add_change(
    delta: &mut UpdateDelta,
    subject: Subject,
    field: Field,
    from: Option<&Value>,
    to: Option<&Value>,
) {
    if from != to {
        delta.presentation.push(Change {
            subject,
            field,
            from: from.cloned(),
            to: to.cloned(),
        });
    }
}
