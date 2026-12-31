//! Ordinary files, made by FFmpeg. The expected values are what FFmpeg was told to make.

use nearfold_media_info::{Format, Limits, MediaInfo, Reason, Tags, read};
use std::fs;
use std::io::Cursor;
use std::path::Path;

pub fn bytes(name: &str) -> Vec<u8> {
    fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap()
}

fn info(name: &str) -> MediaInfo {
    read(Cursor::new(bytes(name)), &Limits::default(), &|| false).unwrap()
}

fn tags() -> Tags {
    let text = |text: &str| Some(text.to_owned());
    Tags {
        title: text("गीत"),
        artist: text("Artist"),
        album: text("Album"),
        album_artist: text("Various"),
        date: text("2024"),
        genre: text("Rock"),
        track: text("3/12"),
    }
}

/// Codecs with a fixed frame size make the sound up to a tenth of a second longer.
fn assert_length(info: &MediaInfo) {
    let seconds = info.duration.unwrap().as_secs_f64();
    assert!((1.499..=1.6).contains(&seconds), "{seconds}");
}

#[test]
fn video() {
    for (name, format, video, audio, rate) in [
        ("h264-aac.mp4", Format::Mp4, "H.264", "AAC", 44_100),
        ("start.mp4", Format::Mp4, "H.264", "AAC", 44_100),
        (
            "mpeg4-pcm.mov",
            Format::QuickTime,
            "MPEG-4 Part 2",
            "PCM",
            8000,
        ),
        ("h265-flac.mkv", Format::Matroska, "H.265", "FLAC", 44_100),
        ("vp9-opus.webm", Format::WebM, "VP9", "Opus", 48_000),
        ("mpeg4-mp3.avi", Format::Avi, "MPEG-4 Part 2", "MP3", 44_100),
        (
            "wmv2-wma.wmv",
            Format::WindowsMedia,
            "Windows Media Video 8",
            "Windows Media Audio",
            44_100,
        ),
    ] {
        let info = info(name);
        assert_eq!(info.format, format, "{name}");
        assert_length(&info);
        assert!(!info.duration_estimated && !info.incomplete, "{name}");
        assert_eq!((info.video.len(), info.audio.len()), (1, 1), "{name}");
        assert_eq!(info.video[0].codec, Some(video), "{name}");
        assert_eq!(info.video[0].resolution, Some((64, 48)), "{name}");
        assert_eq!(info.audio[0].codec, Some(audio), "{name}");
        assert_eq!(info.audio[0].sample_rate, Some(rate), "{name}");
        assert_eq!(info.tags.title.as_deref(), Some("गीत"), "{name}");
        assert_eq!(info.tags.artist.as_deref(), Some("Artist"), "{name}");
        assert_eq!(info.tags.album.as_deref(), Some("Album"), "{name}");
        assert_eq!(info.tags.genre.as_deref(), Some("Rock"), "{name}");
    }
}

#[test]
fn sound() {
    for (name, format, codec, channels, rate) in [
        ("aac.m4a", Format::Mp4, "AAC", 2, 44_100),
        ("counted.mp3", Format::Mp3, "MP3", 2, 44_100),
        ("same-size.mp3", Format::Mp3, "MP3", 2, 44_100),
        ("tone.flac", Format::Flac, "FLAC", 1, 8000),
        ("vorbis.ogg", Format::Ogg, "Vorbis", 2, 44_100),
        ("opus.opus", Format::Ogg, "Opus", 2, 48_000),
        ("flac.oga", Format::Ogg, "FLAC", 1, 8000),
        ("pcm.aiff", Format::Aiff, "PCM", 1, 8000),
    ] {
        let info = info(name);
        assert_eq!(info.format, format, "{name}");
        assert_length(&info);
        // Only this one has neither a length nor a number of frames.
        assert_eq!(info.duration_estimated, name == "same-size.mp3", "{name}");
        assert!(info.video.is_empty() && !info.incomplete, "{name}");
        assert_eq!(info.audio.len(), 1, "{name}");
        assert_eq!(info.audio[0].codec, Some(codec), "{name}");
        assert_eq!(info.audio[0].channels, Some(channels), "{name}");
        assert_eq!(info.audio[0].sample_rate, Some(rate), "{name}");
        assert_eq!(info.tags, tags(), "{name}");
    }
}

#[test]
fn every_kind_of_wav() {
    for (name, codec) in [
        ("pcm.wav", "PCM"),
        ("adpcm.wav", "ADPCM"),
        ("long.wav", "PCM"),
        ("unknown-length.wav", "PCM"),
    ] {
        let info = info(name);
        assert_eq!(info.format, Format::Wav);
        assert_length(&info);
        assert_eq!(info.audio[0].codec, Some(codec), "{name}");
        assert!(!info.duration_estimated && !info.incomplete, "{name}");
    }
}

#[test]
fn a_picture_that_is_turned_when_shown_has_its_shown_size() {
    assert_eq!(info("turned.mp4").video[0].resolution, Some((48, 64)));
}

#[test]
fn a_length_that_the_file_does_not_say_is_unknown() {
    for name in ["unknown-length.webm", "fragments.mp4"] {
        let info = info(name);
        assert_eq!(info.duration, None, "{name}");
        assert!(!info.incomplete, "{name}");
        assert_eq!(info.video[0].resolution, Some((64, 48)), "{name}");
    }
}

#[test]
fn tags_at_the_end_of_an_old_mp3() {
    let mut old = vec![0; 128];
    old[..6].copy_from_slice(b"TAGOld");
    old[33..37].copy_from_slice(b"caf\xe9");
    old[93..97].copy_from_slice(b"1999");
    (old[126], old[127]) = (7, 17);
    let mut file = bytes("same-size.mp3");
    // Take off the newer tags in front.
    let size = file[6..10]
        .iter()
        .fold(0, |sum, &byte| sum << 7 | usize::from(byte));
    file.drain(..10 + size);
    file.extend(old);
    let info = read(Cursor::new(file), &Limits::default(), &|| false).unwrap();
    assert_length(&info);
    assert_eq!(info.tags.title.as_deref(), Some("Old"));
    assert_eq!(info.tags.artist.as_deref(), Some("café"));
    assert_eq!(info.tags.date.as_deref(), Some("1999"));
    assert_eq!(info.tags.track.as_deref(), Some("7"));
    assert_eq!(info.tags.genre.as_deref(), Some("Rock"));
}

#[test]
fn a_name_or_a_picture_does_not_make_a_media_file() {
    for content in [
        &b""[..],
        b"RIFF\0\0\0\0WEBPVP8 ",
        b"\0\0\0\x18ftypheic\0\0\0\0mif1heic",
        b"%PDF-1.7 ID3 OggS",
        b"\xff\xfb\x90\x00 one frame by chance",
        b"\xff\xd8\xff\xe0 a photo",
    ] {
        let result = read(Cursor::new(content), &Limits::default(), &|| false);
        assert_eq!(result, Err(Reason::Unsupported));
    }
}
