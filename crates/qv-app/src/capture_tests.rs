// SPDX-License-Identifier: AGPL-3.0-or-later

//! In-app capture through the real controller and core (plan 0075). One
//! vault serves every scenario (one key derivation). Synthetic bytes only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use super::*;
use crate::workspace::{Screen, Shortcut, WsAction, WsField};
use crate::workspace_tests::{Env, KDF};
use std::time::Duration;

/// The page's capture script, for one capture sheet.
struct Page<'a> {
    env: &'a Env,
    token: [u8; 16],
    seq: u32,
}

impl<'a> Page<'a> {
    fn of(env: &'a Env) -> Self {
        let token = env
            .c
            .peek(env.epoch(), |ws| ws.capture.as_ref().map(|c| c.token))
            .flatten()
            .expect("an open capture");
        Self { env, token, seq: 0 }
    }
    #[allow(clippy::too_many_arguments)]
    fn send(
        &mut self,
        op: Op,
        track: u8,
        flags: u8,
        format: u8,
        time: i64,
        a: u32,
        b: u32,
        payload: &[u8],
    ) -> Result<bool, Refusal> {
        let body = Body {
            seq: self.seq,
            op,
            track,
            flags,
            format,
            time,
            a,
            b,
        };
        self.seq += 1;
        self.env.c.capture_input(&self.token, &body, payload)
    }
    fn op(&mut self, op: Op) -> Result<bool, Refusal> {
        self.send(op, 0, 0, 0, 0, 0, 0, &[])
    }
    fn begin(&mut self, format: u8) -> Result<bool, Refusal> {
        // UTC+1.
        self.send(Op::Begin, 0, 0, format, 0, 1440 + 60, 0, &[])
    }
    /// One sample, in pieces of at most `piece` bytes.
    fn sample(
        &mut self,
        track: u8,
        pts: i64,
        duration: u32,
        key: bool,
        bytes: &[u8],
        piece: usize,
    ) -> Result<(), Refusal> {
        let pieces: Vec<&[u8]> = bytes.chunks(piece).collect();
        for (i, p) in pieces.iter().enumerate() {
            let mut flags = if key { flags::KEY } else { 0 };
            if i == 0 {
                flags |= flags::FIRST;
            }
            if i + 1 == pieces.len() {
                flags |= flags::LAST;
            }
            self.send(
                Op::Sample,
                track,
                flags,
                0,
                pts,
                bytes.len() as u32,
                duration,
                p,
            )?;
        }
        Ok(())
    }
}

fn phase(env: &Env) -> Option<Phase> {
    env.c
        .peek(env.epoch(), |ws| ws.capture.as_ref().map(|c| c.phase))
        .flatten()
}
fn note(env: &Env) -> Option<&'static str> {
    env.c
        .peek(env.epoch(), |ws| ws.capture.as_ref().and_then(|c| c.note))
        .flatten()
}
fn saved(env: &Env, entry: EntryHandle, name: &str) -> Vec<u8> {
    let rows = env.read(|s| crate::views::attachments(s, entry));
    let row = rows
        .iter()
        .find(|r| *r.name == name)
        .expect("the saved capture");
    let mut out = Vec::new();
    env.read(|s| s.save_attachment(row.handle, &mut out, None));
    out
}
/// The review's playback route (its path on the media scheme), if open.
fn route(env: &Env) -> Option<String> {
    env.c
        .peek(env.epoch(), |ws| {
            let src = ws.capture.as_ref()?.review_src.as_ref()?;
            let at = src.find("/capture/")?;
            Some(src[at..].to_owned())
        })
        .flatten()
}

/// Plays a route the way the engine does: its type, then 64 KiB ranges.
fn play(path: &str) -> Option<(&'static str, Vec<u8>)> {
    let (mime, total) = describe(path)?;
    let mut out = Vec::new();
    while (out.len() as u64) < total {
        let n = (total - out.len() as u64).min(crate::preview::RANGE_MAX as u64) as usize;
        out.extend_from_slice(read(path, out.len() as u64, n)?.expose_secret());
    }
    Some((mime, out))
}

/// An audio recording under review: its route and the page that made it.
fn review(env: &Env, e: EntryHandle) -> (String, Page<'_>) {
    env.act(WsAction::CaptureOpen(e, Kind::Audio));
    let mut page = Page::of(env);
    page.op(Op::Live).unwrap();
    page.begin(2).unwrap();
    page.send(Op::Track, 1, 0, 3, 0, 48_000, 1, &[]).unwrap();
    page.sample(1, 0, 20_000, false, &[0xfc, 1, 7, 7], 4096)
        .unwrap();
    page.op(Op::End).unwrap();
    let path = route(env).unwrap();
    assert!(play(&path).is_some());
    (path, page)
}

fn jpeg(len: usize) -> Vec<u8> {
    let mut b = vec![0xff, 0xd8, 0xff, 0xe0, 0, 16, b'J', b'F', b'I', b'F', 0];
    b.extend((0..len).map(|i| (i % 251) as u8));
    b
}

#[test]
fn a_capture_in_files_becomes_a_new_file_in_that_folder() {
    let _k = KDF.lock().unwrap_or_else(|p| p.into_inner());
    let env = Env::unlocked();
    env.c.navigate(env.epoch(), Screen::Files(None));
    env.act(WsAction::FileDialog(Some(
        crate::workspace::FileDialog::NewFolder,
    )));
    env.put(WsField::FolderName, "Scans");
    env.act(WsAction::FolderNew);
    let folder =
        env.read(|s| crate::files::load(s, None, "", &qv_core::CancelToken::new()).map(|(l, _)| l));
    let folder = folder.folders[0].handle;
    // Only from that folder's own screen.
    env.act(WsAction::FileCapture(Some(folder), Kind::Photo));
    assert_eq!(env.error(), Some(AppError::InvalidInput));
    env.act(WsAction::Dismiss);
    env.c.navigate(env.epoch(), Screen::Files(Some(folder)));
    env.act(WsAction::FileCapture(Some(folder), Kind::Photo));
    assert_eq!((phase(&env), armed()), (Some(Phase::Starting), CAMERA));
    let mut page = Page::of(&env);
    page.op(Op::Live).unwrap();
    page.begin(1).unwrap();
    let photo = jpeg(70_000);
    for piece in photo.chunks(40_000) {
        page.send(Op::Bytes, 0, 0, 0, 0, 0, 0, piece).unwrap();
    }
    page.op(Op::End).unwrap();
    env.put(WsField::CaptureName, "Receipt.jpg");
    env.act(WsAction::CaptureSave);
    assert_eq!((env.error(), env.notice()), (None, Some("File added.")));
    assert_eq!((phase(&env), armed()), (None, 0));
    let listing = env.read(|s| {
        crate::files::load(s, Some(folder), "", &qv_core::CancelToken::new()).map(|(l, _)| l)
    });
    assert_eq!(listing.files.len(), 1);
    let file = &listing.files[0];
    assert_eq!(file.title.as_str(), "Receipt.jpg");
    assert_eq!(saved(&env, file.handle, "Receipt.jpg"), photo);
    // Its thumbnail is queued for the page.
    let queued = env
        .c
        .peek(env.epoch(), |ws| ws.thumb_queue.contains(&file.handle))
        .unwrap();
    assert!(queued);
}

// 0012 §1: Webview exposure
#[test]
fn captures_become_attachments_and_stay_bound_to_their_sheet() {
    let _k = KDF.lock().unwrap_or_else(|p| p.into_inner());
    let env = Env::unlocked();
    let e = env.add_entry("Passport", "pw");
    assert_eq!(armed(), 0, "nothing is armed without a capture sheet");

    // Only from the item's own screen.
    env.c.navigate(env.epoch(), Screen::Browse(None));
    env.act(WsAction::CaptureOpen(e, Kind::Photo));
    assert_eq!(env.error(), Some(AppError::InvalidInput));
    env.act(WsAction::Dismiss);
    env.c.navigate(env.epoch(), Screen::Entry(e));

    // A photo: camera only, sealed while it arrives, saved as a JPEG.
    env.act(WsAction::CaptureOpen(e, Kind::Photo));
    assert_eq!((phase(&env), armed()), (Some(Phase::Starting), CAMERA));
    let mut page = Page::of(&env);
    assert!(
        matches!(page.op(Op::Sample), Err(Refusal::Stale)),
        "no data before Begin"
    );
    page.seq -= 1;
    assert!(
        matches!(page.begin(1), Err(Refusal::Broken)),
        "not live yet"
    );
    assert_eq!(note(&env), Some(BROKEN));
    env.act(WsAction::CaptureClose);
    assert_eq!(armed(), 0);
    env.act(WsAction::CaptureOpen(e, Kind::Photo));
    let mut page = Page::of(&env);
    assert_eq!(page.op(Op::Live), Ok(true));
    assert_eq!(phase(&env), Some(Phase::Live));
    assert_eq!(page.begin(1), Ok(true));
    let photo = jpeg(150_000);
    for piece in photo.chunks(40_000) {
        page.send(Op::Bytes, 0, 0, 0, 0, 0, 0, piece).unwrap();
    }
    assert_eq!(page.op(Op::End), Ok(true));
    assert_eq!(phase(&env), Some(Phase::Review));
    // Escape belongs to the sheet: Rust takes it and keeps the capture.
    assert!(env.c.shortcut(env.epoch(), Shortcut::Escape));
    assert_eq!(phase(&env), Some(Phase::Review));
    let name = env
        .c
        .peek(env.epoch(), |ws| {
            ws.capture.as_ref().map(|c| c.default_name.clone())
        })
        .flatten()
        .unwrap();
    assert!(
        name.starts_with("Photo 20") && name.ends_with(".jpg") && !name.contains(':'),
        "{name}"
    );
    env.act(WsAction::CaptureSave);
    assert_eq!((env.error(), env.notice()), (None, Some("Photo added.")));
    assert_eq!((phase(&env), armed()), (None, 0));
    assert_eq!(saved(&env, e, &name), photo);

    // A video from WebCodecs samples: camera and microphone, written as MP4.
    env.act(WsAction::CaptureOpen(e, Kind::Video));
    assert_eq!(armed(), CAMERA | MICROPHONE);
    let mut page = Page::of(&env);
    page.op(Op::Live).unwrap();
    page.begin(2).unwrap();
    let avcc = [
        1, 0x42, 0xc0, 0x1e, 0xff, 0xe1, 0, 4, 0x67, 0x42, 0xc0, 0x1e, 1, 0, 2, 0x68, 0xce,
    ];
    page.send(Op::Track, 0, 0, 1, 0, 64, 48, &avcc).unwrap();
    // A track the kind cannot have is refused (a video's track 2).
    let mut stray = Page {
        env: &env,
        token: page.token,
        seq: page.seq,
    };
    assert!(matches!(
        stray.send(Op::Track, 2, 0, 2, 0, 48_000, 1, &[0x11, 0x90]),
        Err(Refusal::Broken)
    ));
    assert_eq!(
        phase(&env),
        Some(Phase::Starting),
        "a broken recording is discarded"
    );
    env.act(WsAction::CaptureClose);
    env.act(WsAction::CaptureOpen(e, Kind::Video));
    let mut page = Page::of(&env);
    page.op(Op::Live).unwrap();
    page.begin(2).unwrap();
    page.send(Op::Track, 0, 0, 1, 0, 64, 48, &avcc).unwrap();
    page.send(Op::Track, 1, 0, 2, 0, 48_000, 1, &[0x11, 0x90])
        .unwrap();
    // Recording counts as activity (0009 §1.8).
    env.c.state().active = Instant::now() - Duration::from_secs(200);
    let mut content = Vec::new();
    for i in 0..30u32 {
        let frame: Vec<u8> = (0..3000).map(|j| (i as usize * 7 + j) as u8).collect();
        page.sample(
            0,
            2_000_000 + i64::from(i) * 33_333,
            0,
            i % 10 == 0,
            &frame,
            1024,
        )
        .unwrap();
        content.extend_from_slice(&frame);
        let sound = vec![i as u8; 200];
        page.sample(
            1,
            9_000_000 + i64::from(i) * 21_333,
            21_333,
            false,
            &sound,
            4096,
        )
        .unwrap();
        content.extend_from_slice(&sound);
    }
    assert!(env.c.state().active.elapsed() < Duration::from_secs(5));
    page.op(Op::End).unwrap();
    let length = env
        .c
        .peek(env.epoch(), |ws| ws.capture.as_ref().map(|c| c.length_ms))
        .flatten()
        .unwrap();
    assert!((950..=1050).contains(&length), "{length}");
    // The review plays it from sealed memory under its own token (plan
    // 0075 D12): exactly the file that is saved, in bounded ranges only.
    let path = route(&env).expect("a recording under review plays");
    let (mime, played) = play(&path).unwrap();
    assert_eq!(mime, "video/mp4");
    let size = env
        .c
        .peek(env.epoch(), |ws| ws.capture.as_ref().map(|c| c.size))
        .flatten()
        .unwrap();
    assert_eq!(played.len() as u64, size);
    let total = played.len() as u64;
    assert!(read(&path, 0, crate::preview::RANGE_MAX + 1).is_none());
    assert!(read(&path, total - 1, 2).is_none(), "nothing past the end");
    assert_eq!(
        read(&path, total - 1, 1).unwrap().expose_secret(),
        &played[played.len() - 1..]
    );
    let mut forged = path.clone().into_bytes();
    let last = forged.len() - 1;
    forged[last] = if forged[last] == b'0' { b'1' } else { b'0' };
    let forged = String::from_utf8(forged).unwrap();
    assert!(describe(&forged).is_none() && read(&forged, 0, 1).is_none());
    assert!(describe(&path.replace("/capture/", "/capture/0")).is_none());
    assert!(describe(&path.to_uppercase().replace("/CAPTURE/", "/capture/")).is_none());
    env.act(WsAction::CaptureSave);
    assert_eq!(env.notice(), Some("Video added."));
    assert!(describe(&path).is_none(), "saving ends the review's route");
    let rows = env.read(|s| crate::views::attachments(s, e));
    let video = rows
        .iter()
        .find(|r| r.name.ends_with(".mp4"))
        .unwrap()
        .name
        .to_string();
    let file = saved(&env, e, &video);
    assert_eq!(
        crate::preview::sniff(&file),
        (crate::preview::Kind::Video, "video/mp4")
    );
    assert_eq!(
        &file[file.len() - content.len()..],
        &content[..],
        "samples as they came"
    );
    assert_eq!(file, played, "the review played the saved file");

    // Audio (Opus, as some engines encode it), under a typed name.
    env.act(WsAction::CaptureOpen(e, Kind::Audio));
    assert_eq!(armed(), MICROPHONE);
    let mut page = Page::of(&env);
    page.op(Op::Live).unwrap();
    assert!(
        matches!(page.begin(3), Err(Refusal::Broken)),
        "no fragmented MP4 any more"
    );
    env.act(WsAction::CaptureClose);
    env.act(WsAction::CaptureOpen(e, Kind::Audio));
    let mut page = Page::of(&env);
    page.op(Op::Live).unwrap();
    page.begin(2).unwrap();
    assert!(
        matches!(
            page.send(Op::Track, 0, 0, 1, 0, 64, 48, &avcc),
            Err(Refusal::Broken)
        ),
        "audio has no picture"
    );
    env.act(WsAction::CaptureClose);
    env.act(WsAction::CaptureOpen(e, Kind::Audio));
    let mut page = Page::of(&env);
    page.op(Op::Live).unwrap();
    page.begin(2).unwrap();
    page.send(Op::Track, 1, 0, 3, 0, 48_000, 1, &[]).unwrap();
    for i in 0..50i64 {
        // CELT 20 ms packets: 50 make a second.
        page.sample(1, i * 20_000, 20_000, false, &[0xfc, i as u8, 7, 7], 4096)
            .unwrap();
    }
    page.send(Op::End, 0, flags::HIDDEN, 0, 0, 0, 0, &[])
        .unwrap();
    let length = env
        .c
        .peek(env.epoch(), |ws| ws.capture.as_ref().map(|c| c.length_ms))
        .flatten()
        .unwrap();
    assert_eq!(length, 1000);
    assert_eq!(note(&env), Some(HIDDEN));
    let path = route(&env).expect("audio plays in the review");
    assert_eq!(play(&path).unwrap().0, "audio/mp4");
    env.put(WsField::CaptureName, "Voice memo.m4a");
    env.act(WsAction::CaptureSave);
    assert_eq!(env.notice(), Some("Recording added."));
    let file = saved(&env, e, "Voice memo.m4a");
    assert_eq!(
        crate::preview::sniff(&file),
        (crate::preview::Kind::Audio, "audio/mp4")
    );

    // Retake discards; another kind only before anything is taken.
    env.act(WsAction::CaptureOpen(e, Kind::Photo));
    let mut page = Page::of(&env);
    page.op(Op::Live).unwrap();
    env.act(WsAction::CaptureMode(Kind::Audio));
    assert_eq!((phase(&env), armed()), (Some(Phase::Starting), MICROPHONE));
    env.act(WsAction::CaptureMode(Kind::Photo));
    page.op(Op::Live).unwrap();
    page.begin(1).unwrap();
    env.act(WsAction::CaptureMode(Kind::Video));
    assert_eq!(
        env.error(),
        Some(AppError::InvalidInput),
        "not while taking"
    );
    env.act(WsAction::Dismiss);
    page.send(Op::Bytes, 0, 0, 0, 0, 0, 0, &jpeg(10)).unwrap();
    page.op(Op::End).unwrap();
    assert_eq!(route(&env), None, "a photo's review shows the page's still");
    env.act(WsAction::CaptureRetake);
    assert_eq!(phase(&env), Some(Phase::Starting));
    assert!(
        env.c
            .peek(env.epoch(), |ws| ws
                .capture
                .as_ref()
                .is_some_and(|c| c.ready.is_none()))
            .unwrap()
    );

    // A sequence gap, a replay and a stale token are refused.
    page.op(Op::Live).unwrap();
    page.seq += 1;
    assert!(matches!(page.begin(1), Err(Refusal::Broken)));
    let mut replay = Page {
        env: &env,
        token: page.token,
        seq: 0,
    };
    assert!(matches!(replay.op(Op::Live), Err(Refusal::Broken)));
    let mut forged = Page {
        env: &env,
        token: [0; 16],
        seq: 0,
    };
    assert!(matches!(forged.op(Op::Live), Err(Refusal::Stale)));

    // A failure names the cause and what to do.
    env.act(WsAction::CaptureClose);
    env.act(WsAction::CaptureOpen(e, Kind::Photo));
    let mut page = Page::of(&env);
    page.send(Op::Fail, 0, 0, 1, 0, 0, 0, &[]).unwrap();
    assert!(note(&env).unwrap().contains("Allow camera access"));
    assert!(
        env.c
            .peek(env.epoch(), |ws| ws
                .capture
                .as_ref()
                .is_some_and(|c| c.failed))
            .unwrap()
    );
    page.op(Op::Live).unwrap();
    assert!(
        env.c
            .peek(env.epoch(), |ws| ws
                .capture
                .as_ref()
                .is_some_and(|c| !c.failed))
            .unwrap()
    );

    // The photo bound stops the photo; what fits is kept.
    page.begin(1).unwrap();
    let mut refused = false;
    for piece in jpeg(PHOTO_MAX as usize).chunks(60_000) {
        match page.send(Op::Bytes, 0, 0, 0, 0, 0, 0, piece) {
            Ok(_) => {}
            Err(Refusal::Full) => {
                refused = true;
                break;
            }
            Err(e) => panic!("{e:?}"),
        }
    }
    assert!(refused);
    assert_eq!(note(&env), Some(FULL_PHOTO));

    // Recording again, closing, navigation and lock each end the review's
    // route at once (plan 0075 D12).
    env.act(WsAction::CaptureClose);
    let (path, _) = review(&env, e);
    env.act(WsAction::CaptureRetake);
    assert!(describe(&path).is_none() && route(&env).is_none());
    env.act(WsAction::CaptureClose);
    let (path, _) = review(&env, e);
    env.act(WsAction::CaptureClose);
    assert!(describe(&path).is_none());
    let (path, _) = review(&env, e);
    env.c.navigate(env.epoch(), Screen::Browse(None));
    assert!(describe(&path).is_none());
    env.c.navigate(env.epoch(), Screen::Entry(e));

    // Navigation and lock discard the capture and disarm the devices.
    env.c.navigate(env.epoch(), Screen::Browse(None));
    assert_eq!((phase(&env), armed()), (None, 0));
    env.c.navigate(env.epoch(), Screen::Entry(e));
    env.act(WsAction::CaptureOpen(e, Kind::Video));
    let mut page = Page::of(&env);
    page.op(Op::Live).unwrap();
    assert_eq!(armed(), CAMERA | MICROPHONE);
    env.act(WsAction::CaptureClose);
    let (path, mut page) = review(&env, e);
    assert_eq!(armed(), MICROPHONE);
    env.c.lock();
    assert_eq!(armed(), 0);
    assert!(matches!(page.op(Op::Begin), Err(Refusal::Stale)));
    assert!(describe(&path).is_none() && read(&path, 0, 1).is_none());
}
