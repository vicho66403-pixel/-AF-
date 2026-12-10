//! Signing in with each provider's own page. The Android windows report the result
//! through `answered`, using the same interface as the desktop sign-in.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::cookie_import;

#[derive(Clone, Copy)]
pub enum Site {
    Google,
    Spotify,
}

pub enum Outcome {
    /// Google: the `Cookie` header value for youtube.com. Spotify: the `sp_dc` cookie's value.
    Cookie(String),
    Cancelled,
    Failed(String),
}

pub const FLAG: &str = "--login";
pub const SPOTIFY_FLAG: &str = "--login-spotify";

type Done = Box<dyn FnOnce(Outcome) + Send>;

/// The sign-in being asked about.
static WAITING: Mutex<Option<(Site, Done)>> = Mutex::new(None);

/// Ask how to sign in; `done` is called exactly once.
pub fn spawn(site: Site, _: PathBuf, done: impl FnOnce(Outcome) + Send + 'static) {
    let previous = WAITING.lock().unwrap_or_else(|e| e.into_inner()).replace((site, Box::new(done)));
    if let Some((_, done)) = previous {
        done(Outcome::Cancelled);
    }
    match site {
        Site::Google => crate::android::call_with_strings("signInGoogle", &[]),
        Site::Spotify => crate::android::call_with_strings("signInSpotify", &[]),
    }
}

/// SignIn.java's answer. 0: canceled, 1: signed in, 2: browser failed to open.
pub(super) fn answered(kind: i32, value: String) {
    let Some((site, done)) = WAITING.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
    std::thread::spawn(move || {
        let outcome = match kind {
            1 => session(site, &value),
            2 => Outcome::Failed(crate::tr!("android-spotify-window-failed").to_owned()),
            _ => Outcome::Cancelled,
        };
        done(outcome);
        crate::android::wake();
    });
}

fn session(site: Site, text: &str) -> Outcome {
    let cookie = match site {
        Site::Google => cookie_import::youtube(text),
        Site::Spotify => cookie_import::spotify(text),
    };
    cookie.map_or_else(|| Outcome::Failed(crate::tr!("android-cookies-missing").to_owned()), Outcome::Cookie)
}

pub fn child_main(_: Site, _: PathBuf) {}

/// The Android sign-in activity clears its own browser session.
pub fn forget(_: &Path) {}
