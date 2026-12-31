use crate::text;
use std::fmt;
use std::time::Duration;

/// How much one file may cost. The defaults are starting points, not measured optimums.
#[derive(Debug, Clone)]
pub struct Limits {
    /// Checked at every read from the file, so a single slow read can run slightly over.
    pub time: Duration,
    /// The most that is read from the file. Sound and pictures are skipped and do not count.
    pub read_bytes: u64,
    /// Small steps, such as looking at one item of a list.
    pub steps: u64,
    /// Video and audio tracks to report, each. The rest is left out.
    pub tracks: usize,
    /// Letters in one tag. Longer ones are cut and end with "…".
    pub tag_letters: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            time: Duration::from_secs(10),
            read_bytes: 32 << 20,
            steps: 1_000_000,
            tracks: 32,
            tag_letters: 500,
        }
    }
}

/// Why a file was not read. The codes are the ones of `nearfold-protocol`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Reason {
    /// Not an audio or video format that is supported.
    Unsupported,
    Damaged,
    /// The descriptions are larger than [`Limits`] allow.
    TooManyEntries,
    TimedOut,
    Cancelled,
    /// The system reported an error while reading.
    Unreadable,
    /// A mistake in Nearfold.
    Internal,
}

impl Reason {
    /// A fixed code. Never holds file content.
    pub fn code(self) -> &'static str {
        match self {
            Self::Unsupported => "unsupported",
            Self::Damaged => "damaged",
            Self::TooManyEntries => "too_many_entries",
            Self::TimedOut => "timed_out",
            Self::Cancelled => "cancelled",
            Self::Unreadable => "unreadable",
            Self::Internal => "internal",
        }
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for Reason {}

/// The kind of file, recognised by its content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    /// Also M4A, M4B and 3GP, which are built the same way.
    Mp4,
    QuickTime,
    Matroska,
    WebM,
    Avi,
    /// WMV and WMA.
    WindowsMedia,
    Mp3,
    Flac,
    /// With Vorbis, Opus, FLAC or other content.
    Ogg,
    Wav,
    Aiff,
}

impl fmt::Display for Format {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Mp4 => "MP4",
            Self::QuickTime => "QuickTime",
            Self::Matroska => "Matroska",
            Self::WebM => "WebM",
            Self::Avi => "AVI",
            Self::WindowsMedia => "Windows Media",
            Self::Mp3 => "MP3",
            Self::Flac => "FLAC",
            Self::Ogg => "Ogg",
            Self::Wav => "WAV",
            Self::Aiff => "AIFF",
        })
    }
}

/// How the sound or picture is packed, such as "H.264". `None` if it is not one we know.
pub type Codec = Option<&'static str>;

/// `None` and empty always mean that the file does not say. Show it as "unknown".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaInfo {
    pub format: Format,
    pub duration: Option<Duration>,
    /// The file gives no duration, and this one was calculated from its size.
    pub duration_estimated: bool,
    pub video: Vec<Video>,
    pub audio: Vec<Audio>,
    pub tags: Tags,
    /// The file is damaged, cut off or too large, and something may be missing. Some formats do not
    /// say where they should end, so `false` does not prove that a file is whole.
    pub incomplete: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Video {
    pub codec: Codec,
    /// Width and height in pixels as shown, so a phone video held upright is higher than wide.
    pub resolution: Option<(u32, u32)>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Audio {
    pub codec: Codec,
    pub channels: Option<u32>,
    /// Samples per second.
    pub sample_rate: Option<u32>,
}

/// Text from the file: one line each, without invisible characters. Show it as plain text.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Tags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    /// As written in the file, often only a year.
    pub date: Option<String>,
    pub genre: Option<String>,
    /// As written in the file, such as `3` or `3/12`.
    pub track: Option<String>,
}

/// Says only which tags there are, because their text comes from the file.
impl fmt::Debug for Tags {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut set = formatter.debug_set();
        for (name, value) in [
            ("title", &self.title),
            ("artist", &self.artist),
            ("album", &self.album),
            ("album_artist", &self.album_artist),
            ("date", &self.date),
            ("genre", &self.genre),
            ("track", &self.track),
        ] {
            if value.is_some() {
                set.entry(&format_args!("{name}"));
            }
        }
        set.finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tag {
    Title,
    Artist,
    Album,
    AlbumArtist,
    Date,
    Genre,
    Track,
}

impl MediaInfo {
    pub(crate) fn new(format: Format) -> Self {
        Self {
            format,
            duration: None,
            duration_estimated: false,
            video: Vec::new(),
            audio: Vec::new(),
            tags: Tags::default(),
            incomplete: false,
        }
    }

    pub(crate) fn says_something(&self) -> bool {
        self.duration.is_some()
            || !self.video.is_empty()
            || !self.audio.is_empty()
            || self.tags != Tags::default()
    }

    /// The first value wins: files give the most important one first.
    pub(crate) fn tag(&mut self, tag: Tag, value: &str, limits: &Limits) {
        let slot = match tag {
            Tag::Title => &mut self.tags.title,
            Tag::Artist => &mut self.tags.artist,
            Tag::Album => &mut self.tags.album,
            Tag::AlbumArtist => &mut self.tags.album_artist,
            Tag::Date => &mut self.tags.date,
            Tag::Genre => &mut self.tags.genre,
            Tag::Track => &mut self.tags.track,
        };
        if slot.is_none() {
            *slot = text::clean(value, limits.tag_letters);
        }
    }

    pub(crate) fn add_video(&mut self, codec: Codec, width: u32, height: u32, limits: &Limits) {
        if self.video.len() < limits.tracks {
            self.video.push(Video {
                codec,
                resolution: (width > 0 && height > 0).then_some((width, height)),
            });
        }
    }

    pub(crate) fn add_audio(&mut self, codec: Codec, channels: u32, rate: u32, limits: &Limits) {
        if self.audio.len() < limits.tracks {
            self.audio.push(Audio {
                codec,
                channels: (channels > 0).then_some(channels),
                sample_rate: (rate > 0).then_some(rate),
            });
        }
    }
}

/// `count` units at `per_second`. `None` for nothing, and for more than a year, which is a mistake or a
/// lie.
pub fn duration(count: u64, per_second: u64) -> Option<Duration> {
    const YEAR: u128 = 366 * 86_400 * 1_000_000_000;
    let nanos = (u128::from(count) * 1_000_000_000).checked_div(u128::from(per_second))?;
    (nanos > 0 && nanos <= YEAR).then(|| {
        Duration::new(
            (nanos / 1_000_000_000) as u64,
            (nanos % 1_000_000_000) as u32,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn impossible_durations_are_unknown() {
        assert_eq!(duration(3, 2), Some(Duration::from_millis(1500)));
        for (count, per_second) in [(1, 0), (0, 1), (u64::MAX, 1), (u64::MAX, u64::MAX / 2 + 1)] {
            assert!(duration(count, per_second).is_none_or(|found| found.as_secs() < 3));
        }
        assert_eq!(duration(u64::MAX, 1), None);
    }

    #[test]
    fn debug_output_leaves_out_the_text_of_tags() {
        let tags = Tags {
            title: Some("SECRET".to_owned()),
            ..Tags::default()
        };
        assert_eq!(format!("{tags:?}"), "{title}");
    }
}
