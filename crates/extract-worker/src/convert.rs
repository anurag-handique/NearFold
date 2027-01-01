//! Between the words of the two reading crates and those of the messages.

use nearfold_extract_office as office;
use nearfold_extract_pdf as pdf;
use nearfold_extract_worker::protocol::{
    Audio, Failure, Kind, Limits, Media, Modified, Name, NoteKind, Ocr, PageProblem, PdfLimits,
    Place, Table, TableDoubt, TablePlace, Video, ZipEntry,
};
use nearfold_media_info as media;
use nearfold_tables as tables;
use nearfold_zip_read as zip;

pub fn office_kind(kind: Kind) -> Option<office::Kind> {
    Some(match kind {
        Kind::Text => office::Kind::Text,
        Kind::Markdown => office::Kind::Markdown,
        Kind::Csv => office::Kind::Csv,
        Kind::Code => office::Kind::Code,
        Kind::Word => office::Kind::Word,
        Kind::Excel => office::Kind::Excel,
        Kind::PowerPoint => office::Kind::PowerPoint,
        Kind::Pdf | Kind::Picture | Kind::Media | Kind::Zip | Kind::Rar => return None,
    })
}

pub fn office_limits(limits: &Limits) -> office::Limits {
    office::Limits {
        time: limits.time,
        text_file_bytes: limits.text_file_bytes,
        office_file_bytes: limits.office_file_bytes,
        unpacked_bytes: limits.unpacked_bytes,
        output_bytes: limits.output_bytes,
        zip_entries: limits.zip_entries,
    }
}

pub fn table_limits(limits: &Limits) -> tables::Limits {
    tables::Limits {
        file: office_limits(limits),
        cells: limits.cells,
        tables: limits.tables,
    }
}

pub fn zip_limits(limits: &Limits) -> zip::ReadLimits {
    let usual = zip::ReadLimits::default();
    zip::ReadLimits {
        document: office::Limits {
            unpacked_bytes: limits.unpacked_bytes.min(usual.document.unpacked_bytes),
            ..office_limits(limits)
        },
        unpacked_bytes: limits.unpacked_bytes,
        output_bytes: limits.output_bytes,
        time: limits.zip_time,
        ..usual
    }
}

/// Everything but the cells.
pub fn table(table: &tables::Table) -> Table {
    use tables::Place as From;
    let name = |name: &Option<String>| name.clone().map(Name);
    Table {
        place: match &table.place {
            &From::Rows { first, last } => TablePlace::Rows { first, last },
            From::Sheet {
                sheet,
                range,
                name: own,
            } => TablePlace::Sheet {
                sheet: Name(sheet.clone()),
                range: range.clone(),
                name: name(own),
            },
            From::Document {
                number,
                paragraph,
                after,
            } => TablePlace::Document {
                number: *number,
                paragraph: *paragraph,
                after: name(after),
            },
            &From::Page { page, number } => TablePlace::Page { page, number },
        },
        columns: table.columns,
        merged: table.merged,
        nested: table.nested,
        uncalculated: table.uncalculated,
        truncated: table.truncated,
        doubt: table.doubt.map(|doubt| match doubt {
            tables::Doubt::Gaps => TableDoubt::Gaps,
            tables::Doubt::Uneven => TableDoubt::Uneven,
            tables::Doubt::Letters => TableDoubt::Letters,
        }),
    }
}

pub fn pdf_table(found: pdf::FoundTable, page: u32, number: u32) -> tables::Table {
    tables::Table {
        place: tables::Place::Page { page, number },
        columns: found.rows.iter().map(Vec::len).max().unwrap_or(0),
        rows: found.rows,
        merged: found.merged,
        nested: false,
        uncalculated: 0,
        truncated: false,
        doubt: found.doubt.map(|doubt| match doubt {
            pdf::Doubt::Gaps => tables::Doubt::Gaps,
            pdf::Doubt::Uneven => tables::Doubt::Uneven,
            pdf::Doubt::Letters => tables::Doubt::Letters,
        }),
    }
}

pub fn reason(reason: office::Reason) -> Failure {
    use office::Reason;
    match reason {
        Reason::TooLarge => Failure::TooLarge,
        Reason::TooManyEntries => Failure::TooManyEntries,
        Reason::SuspiciousCompression => Failure::SuspiciousCompression,
        Reason::Hostile => Failure::Hostile,
        Reason::Damaged => Failure::Damaged,
        Reason::PasswordProtected => Failure::PasswordProtected,
        Reason::WrongType => Failure::WrongType,
        Reason::Unsupported => Failure::Unsupported,
        Reason::NotText => Failure::NotText,
        Reason::TimedOut => Failure::TimedOut,
        Reason::Cancelled => Failure::Cancelled,
        Reason::Unreadable => Failure::Unreadable,
        Reason::Internal => Failure::Internal,
    }
}

pub fn place(place: &office::Place) -> Place {
    use office::Place as From;
    let name = |name: &Option<String>| name.clone().map(Name);
    match place {
        &From::Lines { first, last } => Place::Lines { first, last },
        From::Heading {
            heading,
            first,
            last,
        } => Place::Heading {
            heading: name(heading),
            first: *first,
            last: *last,
        },
        &From::Row { row } => Place::Row { row },
        From::Section { heading, paragraph } => Place::Section {
            heading: name(heading),
            paragraph: *paragraph,
        },
        From::Note(kind) => Place::Note(match kind {
            office::NoteKind::Header => NoteKind::Header,
            office::NoteKind::Footer => NoteKind::Footer,
            office::NoteKind::Footnote => NoteKind::Footnote,
            office::NoteKind::Endnote => NoteKind::Endnote,
            office::NoteKind::Comment => NoteKind::Comment,
            office::NoteKind::TextBox => NoteKind::TextBox,
        }),
        From::SheetRow { sheet, row } => Place::SheetRow {
            sheet: Name(sheet.clone()),
            row: *row,
        },
        From::Slide {
            number,
            title,
            notes,
        } => Place::Slide {
            number: *number,
            title: name(title),
            notes: *notes,
        },
    }
}

pub fn entry(entry: office::ZipEntry) -> ZipEntry {
    ZipEntry {
        name: Name(entry.name),
        size: entry.size,
        packed: entry.packed,
        modified: entry.modified.map(|time| Modified {
            year: time.year,
            month: time.month,
            day: time.day,
            hour: time.hour,
            minute: time.minute,
            second: time.second,
        }),
        utc: entry.utc,
        folder: entry.folder,
        encrypted: entry.encrypted,
        nested: entry.nested,
        link: entry.link,
        unsafe_name: entry.unsafe_name,
    }
}

pub fn pdf_limits(limits: &PdfLimits) -> pdf::Limits {
    pdf::Limits {
        file_bytes: limits.file_bytes,
        pages: limits.pages,
        page_text_bytes: limits.page_text_bytes,
        memory_bytes: limits.memory_bytes,
        ocr_memory_bytes: limits.ocr_memory_bytes,
        page_time: limits.page_time,
        ocr_time: limits.ocr_time,
        total_time: limits.total_time,
    }
}

pub fn ocr(ocr: Ocr) -> pdf::Ocr {
    pdf::Ocr {
        program: ocr.program,
        data: ocr.data,
        temporary: ocr.temporary,
        languages: ocr.languages,
    }
}

pub fn problem(problem: pdf::Problem) -> PageProblem {
    use pdf::Problem;
    match problem {
        Problem::Unreadable => PageProblem::Unreadable,
        Problem::NeedsOcr => PageProblem::NeedsOcr,
        Problem::OcrFailed => PageProblem::OcrFailed,
        Problem::TimeLimit => PageProblem::TimeLimit,
        Problem::Crashed => PageProblem::Crashed,
        Problem::TextLimit => PageProblem::TextLimit,
    }
}

pub fn failure(failure: pdf::Failure) -> Failure {
    match failure {
        pdf::Failure::Unreadable => Failure::Unreadable,
        // Also said of a PDF that is too damaged to open.
        pdf::Failure::NotAPdf => Failure::Damaged,
        pdf::Failure::PasswordNeeded => Failure::PasswordProtected,
        pdf::Failure::TooLarge => Failure::TooLarge,
        pdf::Failure::TooManyPages => Failure::TooLarge,
        pdf::Failure::TimeLimit => Failure::TimedOut,
        pdf::Failure::Crashed => Failure::Crashed,
        pdf::Failure::Cancelled => Failure::Cancelled,
        pdf::Failure::NotAvailable => Failure::NotAvailable,
    }
}

pub fn media(found: media::MediaInfo) -> Media {
    let tags = found.tags;
    let name = |tag: Option<String>| tag.map(Name);
    Media {
        format: found.format.to_string(),
        duration: found.duration,
        duration_estimated: found.duration_estimated,
        video: found
            .video
            .iter()
            .map(|video| Video {
                codec: video.codec.map(str::to_owned),
                resolution: video.resolution,
            })
            .collect(),
        audio: found
            .audio
            .iter()
            .map(|audio| Audio {
                codec: audio.codec.map(str::to_owned),
                channels: audio.channels,
                sample_rate: audio.sample_rate,
            })
            .collect(),
        title: name(tags.title),
        artist: name(tags.artist),
        album: name(tags.album),
        album_artist: name(tags.album_artist),
        date: name(tags.date),
        genre: name(tags.genre),
        track: name(tags.track),
    }
}

pub fn media_failure(reason: media::Reason) -> Failure {
    use media::Reason;
    match reason {
        Reason::Unsupported => Failure::Unsupported,
        Reason::Damaged => Failure::Damaged,
        Reason::TooManyEntries => Failure::TooManyEntries,
        Reason::TimedOut => Failure::TimedOut,
        Reason::Cancelled => Failure::Cancelled,
        Reason::Unreadable => Failure::Unreadable,
        Reason::Internal => Failure::Internal,
    }
}
