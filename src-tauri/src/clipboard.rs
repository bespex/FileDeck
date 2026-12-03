//! The system clipboard for files (M9): Ctrl+C in FileDeck reaches Nemo, Ctrl+C in Nemo reaches FileDeck.
//!
//! WebKit may only put text on the clipboard, not files, so this goes through GTK. GTK's clipboard lives
//! on the main thread: a command hands the work over and waits for the answer with a time limit, so
//! nothing blocks (AGENTS.md).
//!
//! Every copy in FileDeck also offers a private target with a stamp. Pasting asks for it first: is the
//! stamp there, FileDeck's own clipboard is still the newest (it knows remote entries too, which have no
//! path for other programs); else whatever files another program copied are pasted.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use filedeck_core::error::{Error, ErrorKind};
use gtk::gdk;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use serde::Serialize;
use tauri::AppHandle;
use tokio::sync::oneshot;

/// Nautilus, Nemo, Caja and Thunar: "copy" or "cut", then one URI per line.
const GNOME: &str = "x-special/gnome-copied-files";
const URIS: &str = "text/uri-list";
const TEXT: &str = "UTF8_STRING";
const OWN: &str = "application/x-filedeck-clipboard";

/// What `file://` URIs leave as they are besides letters and digits (RFC 3986 unreserved, and `/`).
const PATH: &AsciiSet = &NON_ALPHANUMERIC.remove(b'/').remove(b'-').remove(b'_').remove(b'.').remove(b'~');

static COUNT: AtomicU64 = AtomicU64::new(0);

/// What the clipboard holds, as far as FileDeck cares.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Clip {
    /// FileDeck's own copy, still the newest: its stamp.
    Own { stamp: String },
    /// Files another program copied (or cut: then the paste moves them).
    Files { paths: Vec<String>, cut: bool },
    /// Nothing FileDeck can paste (text, an image, empty).
    None,
}

fn uri_of(path: &str) -> String {
    format!("file://{}", utf8_percent_encode(path, PATH))
}

fn path_of(uri: &str) -> Option<String> {
    // `file:///a` and `file://localhost/a`; other hosts or schemes are no local path
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    rest.starts_with('/').then(|| percent_decode_str(rest).decode_utf8_lossy().into_owned())
}

fn paths_of<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<String> {
    lines.map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).filter_map(path_of).collect()
}

fn parse_gnome(data: &[u8]) -> Option<Clip> {
    let text = String::from_utf8_lossy(data);
    let mut lines = text.lines();
    let cut = match lines.next()?.trim() {
        "cut" => true,
        "copy" => false,
        _ => return None,
    };
    let paths = paths_of(lines);
    (!paths.is_empty()).then_some(Clip::Files { paths, cut })
}

fn parse_uris(data: &[u8]) -> Option<Clip> {
    let paths = paths_of(String::from_utf8_lossy(data).lines());
    (!paths.is_empty()).then_some(Clip::Files { paths, cut: false })
}

/// Asks the clipboard for one target; `next` gets its bytes, or `None` if no one offers it.
fn request(clipboard: &gtk::Clipboard, target: &str, next: impl FnOnce(Option<Vec<u8>>) + 'static) {
    clipboard.request_contents(&gdk::Atom::intern(target), move |_, data| {
        next((data.length() > 0).then(|| data.data()));
    });
}

async fn on_main<T: Send + 'static>(app: &AppHandle, work: impl FnOnce(oneshot::Sender<T>) + Send + 'static) -> Result<T, Error> {
    let (tx, rx) = oneshot::channel();
    app.run_on_main_thread(move || work(tx)).map_err(|e| Error::new(ErrorKind::Io, e.to_string()))?;
    match tokio::time::timeout(Duration::from_secs(3), rx).await {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(_)) => Err(Error::new(ErrorKind::Io, "clipboard answer lost")),
        // A program that owns the clipboard and does not answer
        Err(_) => Err(Error::new(ErrorKind::Timeout, "clipboard").hint("The clipboard did not answer.", &[])),
    }
}

/// Ctrl+C / Ctrl+X in FileDeck. `paths`: local paths, which other programs get too; empty for remote
/// entries (only FileDeck can paste those). Returns the stamp that tells this copy apart.
#[tauri::command]
pub async fn clipboard_set(app: AppHandle, paths: Vec<String>, cut: bool) -> Result<String, Error> {
    let stamp = format!("{}:{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
    let own = stamp.clone();
    on_main(&app, move |tx| {
        let uris: Vec<String> = paths.iter().map(|p| uri_of(p)).collect();
        let mut names = vec![OWN];
        if !paths.is_empty() {
            names.extend([GNOME, URIS, TEXT, "text/plain;charset=utf-8"]);
        }
        let targets: Vec<gtk::TargetEntry> =
            names.iter().enumerate().map(|(i, n)| gtk::TargetEntry::new(n, gtk::TargetFlags::empty(), i as u32)).collect();
        let gnome = format!("{}\n{}", if cut { "cut" } else { "copy" }, uris.join("\n"));
        let list = uris.iter().map(|u| format!("{u}\r\n")).collect::<String>();
        let text = paths.join("\n");
        let clipboard = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
        let ok = clipboard.set_with_data(&targets, move |_, data, info| {
            let (target, bytes) = match names.get(info as usize).copied() {
                Some(OWN) => (OWN, own.as_bytes()),
                Some(GNOME) => (GNOME, gnome.as_bytes()),
                Some(URIS) => (URIS, list.as_bytes()),
                Some(other) => (other, text.as_bytes()),
                None => return,
            };
            data.set(&gdk::Atom::intern(target), 8, bytes);
        });
        let _ = tx.send(ok);
    })
    .await?
    .then_some(stamp)
    .ok_or_else(|| Error::new(ErrorKind::Io, "clipboard refused").hint("The clipboard did not answer.", &[]))
}

/// Ctrl+V in FileDeck: FileDeck's own copy if it is still the newest, else files from another program.
#[tauri::command]
pub async fn clipboard_read(app: AppHandle) -> Result<Clip, Error> {
    on_main(&app, |tx| {
        let clipboard = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
        let next = clipboard.clone();
        request(&clipboard, OWN, move |own| {
            if let Some(stamp) = own {
                let _ = tx.send(Clip::Own { stamp: String::from_utf8_lossy(&stamp).into_owned() });
                return;
            }
            let last = next.clone();
            request(&next, GNOME, move |gnome| {
                if let Some(clip) = gnome.as_deref().and_then(parse_gnome) {
                    let _ = tx.send(clip);
                    return;
                }
                request(&last, URIS, move |uris| {
                    let _ = tx.send(uris.as_deref().and_then(parse_uris).unwrap_or(Clip::None));
                });
            });
        });
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uris_both_ways() {
        let path = "/home/kai/Bilder/Kai am Abend #1 (ä).jpg";
        let uri = uri_of(path);
        assert_eq!(uri, "file:///home/kai/Bilder/Kai%20am%20Abend%20%231%20%28%C3%A4%29.jpg");
        assert_eq!(path_of(&uri).as_deref(), Some(path));
        assert_eq!(path_of("file://localhost/tmp/a").as_deref(), Some("/tmp/a"));
        assert_eq!(path_of("https://example.org/a"), None);
        assert_eq!(path_of("file://otherhost/a"), None);
    }

    #[test]
    fn nemo_copy_and_cut() {
        assert_eq!(
            parse_gnome(b"cut\nfile:///tmp/a%20b\nfile:///tmp/c"),
            Some(Clip::Files { paths: vec!["/tmp/a b".into(), "/tmp/c".into()], cut: true })
        );
        assert_eq!(parse_gnome(b"copy\nfile:///tmp/a\n"), Some(Clip::Files { paths: vec!["/tmp/a".into()], cut: false }));
        assert_eq!(parse_gnome(b"hello"), None);
        assert_eq!(parse_uris(b"# comment\r\nfile:///tmp/a\r\n"), Some(Clip::Files { paths: vec!["/tmp/a".into()], cut: false }));
        assert_eq!(parse_uris(b"just text"), None);
    }
}
