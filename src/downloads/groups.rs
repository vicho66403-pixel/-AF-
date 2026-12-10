//! Snapshots of albums and playlists downloaded with a collection action.

use std::{path::{Path, PathBuf}, sync::{LazyLock, Mutex, RwLock}};
use serde::{Deserialize, Serialize};
use crate::model::{Target, Thumb, Track};

pub(crate) type Scope = (String, String);

#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum Key {
    Album(String),
    Playlist(String),
}

impl Key {
    pub(crate) fn from_target(target: &Target) -> Option<Self> {
        match target {
            Target::Album(id) => Some(Self::Album(id.clone())),
            Target::Playlist(id) => Some(Self::Playlist(id.clone())),
            _ => None,
        }
    }

    pub(crate) fn id(&self) -> &str {
        match self { Self::Album(id) | Self::Playlist(id) => id }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Group {
    pub key: Key,
    pub title: String,
    pub thumbs: Vec<Thumb>,
    pub tracks: Vec<Track>,
}

#[derive(Serialize, Deserialize)]
struct Stored {
    scope: Option<Scope>,
    group: Group,
}

#[derive(Default)]
struct Catalog {
    path: PathBuf,
    groups: Vec<Stored>,
}

static CATALOG: LazyLock<RwLock<Catalog>> = LazyLock::new(Default::default);

pub(super) fn init(dir: &Path) {
    let path = dir.join("download-groups.json");
    let groups = std::fs::read(&path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    *CATALOG.write().unwrap() = Catalog { path, groups };
}

fn visible(stored: &Stored, scope: Option<&Scope>) -> bool {
    stored.scope.is_none() || stored.scope.as_ref() == scope
}

pub(crate) fn contains(key: &Key, scope: Option<&Scope>) -> bool {
    CATALOG.read().unwrap().groups.iter().any(|s| &s.group.key == key && visible(s, scope))
}

pub(crate) fn for_scope(scope: Option<&Scope>) -> Vec<Group> {
    CATALOG.read().unwrap().groups.iter().filter(|s| visible(s, scope)).map(|s| s.group.clone()).collect()
}

/// Write the collection before its worker starts. Audio files keep their own index.
pub(crate) fn remember(group: Group, scope: Option<Scope>) -> std::io::Result<()> {
    static WRITE: Mutex<()> = Mutex::new(());
    let _write = WRITE.lock().unwrap();
    let (path, bytes) = {
        let mut catalog = CATALOG.write().unwrap();
        catalog.groups.retain(|s| s.scope != scope || s.group.key != group.key);
        catalog.groups.insert(0, Stored { scope, group });
        (catalog.path.clone(), serde_json::to_vec(&catalog.groups).map_err(std::io::Error::other)?)
    };
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, &path))
}
