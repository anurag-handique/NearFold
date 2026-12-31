//! The fixed lists: what a document can be, and which file types may get a new name or place.

/// What a document is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    Invoice,
    Receipt,
    Statement,
    Contract,
    Letter,
    Report,
    Form,
    Certificate,
    Identity,
    Medical,
    Tax,
    Course,
    Project,
    Manual,
}

/// The words that show each category. One of them in the text is a sign, not proof.
type Row = (Category, &'static str, &'static [&'static str]);
const CATEGORIES: &[Row] = &[
    (
        Category::Invoice,
        "invoice",
        &["invoice", "bill to", "amount due", "चालान", "बीजक"],
    ),
    (
        Category::Receipt,
        "receipt",
        &["receipt", "payment received", "रसीद"],
    ),
    (
        Category::Statement,
        "statement",
        &[
            "bank statement",
            "account statement",
            "statement of account",
            "opening balance",
            "closing balance",
            "खाता विवरण",
        ],
    ),
    (
        Category::Contract,
        "contract",
        &[
            "agreement",
            "contract",
            "lease",
            "tenancy",
            "अनुबंध",
            "समझौता",
            "करारनामा",
        ],
    ),
    (
        Category::Letter,
        "letter",
        &[
            "dear sir",
            "dear madam",
            "yours sincerely",
            "yours faithfully",
            "महोदय",
            "भवदीय",
        ],
    ),
    (Category::Report, "report", &["report", "रिपोर्ट", "प्रतिवेदन"]),
    (
        Category::Form,
        "form",
        &["application form", "form no", "आवेदन पत्र"],
    ),
    (
        Category::Certificate,
        "certificate",
        &["certificate", "certify that", "प्रमाण पत्र", "प्रमाणपत्र"],
    ),
    (
        Category::Identity,
        "identity",
        &[
            "passport",
            "driving licence",
            "driving license",
            "identity card",
            "date of birth",
            "पहचान पत्र",
            "जन्म तिथि",
        ],
    ),
    (
        Category::Medical,
        "medical",
        &[
            "patient",
            "diagnosis",
            "prescription",
            "blood test",
            "रोगी",
            "मरीज",
        ],
    ),
    (
        Category::Tax,
        "tax",
        &[
            "income tax",
            "tax return",
            "assessment year",
            "taxable income",
            "आयकर",
        ],
    ),
    (
        Category::Course,
        "course",
        &[
            "course",
            "lecture",
            "syllabus",
            "assignment",
            "semester",
            "पाठ्यक्रम",
        ],
    ),
    (
        Category::Project,
        "project",
        &["project", "proposal", "milestone", "परियोजना"],
    ),
    (
        Category::Manual,
        "manual",
        &[
            "user manual",
            "user guide",
            "instruction manual",
            "installation guide",
        ],
    ),
];

impl Category {
    pub fn all() -> impl Iterator<Item = Self> {
        CATEGORIES.iter().map(|row| row.0)
    }

    /// The fixed word for it, also used in the question to the model.
    pub fn code(self) -> &'static str {
        self.row().1
    }

    pub(crate) fn words(self) -> &'static [&'static str] {
        self.row().2
    }

    pub(crate) fn from_code(code: &str) -> Option<Self> {
        Self::all().find(|category| category.code() == code)
    }

    fn row(self) -> &'static Row {
        CATEGORIES
            .iter()
            .find(|row| row.0 == self)
            .expect("every category has a row")
    }
}

/// What a file is, by its ending.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Documents,
    Spreadsheets,
    Presentations,
    Pictures,
    Audio,
    Videos,
    Archives,
}

/// Programs, installers, shortcuts, code and unknown types are left out, because other files may depend on
/// their name or place. The organiser of `nearfold-core` follows the same list.
const KINDS: &[(Kind, &str, &[&str])] = &[
    (
        Kind::Documents,
        "documents",
        &["pdf", "doc", "docx", "odt", "rtf", "txt", "md", "epub"],
    ),
    (
        Kind::Spreadsheets,
        "spreadsheets",
        &["xls", "xlsx", "ods", "csv", "tsv"],
    ),
    (
        Kind::Presentations,
        "presentations",
        &["ppt", "pptx", "ppsx", "odp"],
    ),
    (
        Kind::Pictures,
        "pictures",
        &[
            "jpg", "jpeg", "png", "gif", "bmp", "webp", "tif", "tiff", "heic", "avif", "svg",
            "raw", "psd",
        ],
    ),
    (
        Kind::Audio,
        "audio",
        &["mp3", "wav", "flac", "m4a", "aac", "ogg", "opus", "wma"],
    ),
    (
        Kind::Videos,
        "videos",
        &[
            "mp4", "mkv", "mov", "avi", "wmv", "webm", "m4v", "mpg", "mpeg",
        ],
    ),
    (
        Kind::Archives,
        "archives",
        &["zip", "rar", "7z", "tar", "gz", "bz2", "xz"],
    ),
];

impl Kind {
    /// The fixed word for it, also used in the question to the model.
    pub fn code(self) -> &'static str {
        KINDS
            .iter()
            .find(|row| row.0 == self)
            .expect("every kind has a row")
            .1
    }

    /// `None` for a file that should keep its name and place.
    pub fn of(name: &str) -> Option<Self> {
        // Office's lock files.
        if name.starts_with("~$") {
            return None;
        }
        let (stem, ending) = name.rsplit_once('.')?;
        let ending = ending.to_ascii_lowercase();
        KINDS
            .iter()
            .find(|row| !stem.is_empty() && row.2.contains(&ending.as_str()))
            .map(|row| row.0)
    }

    pub(crate) fn from_code(code: &str) -> Option<Self> {
        KINDS.iter().find(|row| row.1 == code).map(|row| row.0)
    }
}
