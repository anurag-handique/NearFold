//! Projects and configuration files, from file names alone.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

/// The languages whose definitions and comments can be found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Language {
    Rust,
    TypeScript,
    /// TypeScript with markup in it, `.tsx`.
    TypeScriptJsx,
    /// Also with markup in it, which many `.js` files have.
    JavaScript,
    Python,
}

impl Language {
    /// From the end of the name. The name can be wrong: a video can end in `.ts` too.
    pub fn of(path: &str) -> Option<Self> {
        let (_, end) = file_name(path).rsplit_once('.')?;
        Some(match end.to_ascii_lowercase().as_str() {
            "rs" => Self::Rust,
            "ts" | "mts" | "cts" => Self::TypeScript,
            "tsx" => Self::TypeScriptJsx,
            "js" | "mjs" | "cjs" | "jsx" => Self::JavaScript,
            "py" | "pyi" | "pyw" => Self::Python,
            _ => return None,
        })
    }
}

/// The tools a project is made for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Ecosystem {
    Rust,
    /// JavaScript and TypeScript.
    Node,
    Python,
}

/// A folder with a file that says "a project starts here", such as `Cargo.toml`.
#[derive(Clone, PartialEq, Eq)]
pub struct Project {
    /// As in the list that was given. Empty for the top folder itself.
    pub folder: String,
    /// More than one if the folder has several such files.
    pub ecosystems: Vec<Ecosystem>,
    /// The nearest project around this one, as a place in [`Groups::projects`].
    pub inside: Option<usize>,
}

/// Leaves the folder out.
impl fmt::Debug for Project {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Project")
            .field("ecosystems", &self.ecosystems)
            .field("inside", &self.inside)
            .finish_non_exhaustive()
    }
}

/// What a configuration file is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Config {
    /// Names the project and what it needs, such as `Cargo.toml`.
    Package,
    /// The exact versions in use, such as `Cargo.lock`. Written by a tool.
    Lock,
    /// Compiler and language settings, such as `tsconfig.json`.
    Language,
    /// Formatting and code checks.
    Style,
    /// Building and packing.
    Build,
    Test,
    /// Automatic checks on a server.
    Automation,
    Editor,
    Git,
    /// `.env` files. They often hold passwords and keys: treat what is in them with care.
    Environment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    Source,
    Config(Config),
    /// Installed packages and build results. Not written by the people of the project.
    Generated,
    Other,
}

/// What is known about one file. In the same order as the list that was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileInfo {
    /// The nearest project around the file, as a place in [`Groups::projects`].
    pub project: Option<usize>,
    pub role: Role,
    /// Also set for generated files.
    pub language: Option<Language>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Groups {
    /// In order of folder, so a project comes after the one around it.
    pub projects: Vec<Project>,
    pub files: Vec<FileInfo>,
}

/// Sorts files into projects. `files` are names relative to one folder, with `/` or, on Windows, `\`
/// between folders.
///
/// A file belongs to the nearest folder above it that has a project file. Project files inside
/// installed packages and build results do not count.
pub fn group<T: AsRef<str>>(files: &[T]) -> Groups {
    let paths: Vec<String> = files.iter().map(|file| normal(file.as_ref())).collect();
    // Python marks its own copies with this file, whatever the folder is called.
    let copies: HashSet<&str> = paths
        .iter()
        .filter(|path| file_name(path) == "pyvenv.cfg")
        .map(|path| folder(path))
        .collect();
    let in_packages =
        |path: &str| in_packages(path) || above(folder(path)).any(|folder| copies.contains(folder));
    let mut starts: BTreeMap<&str, Vec<Ecosystem>> = BTreeMap::new();
    let mut weak = Vec::new();
    for path in &paths {
        let Some((strength, ecosystem)) = marker(file_name(path)) else {
            continue;
        };
        if in_packages(path) {
            continue;
        }
        match strength {
            Strength::Sure => add(&mut starts, folder(path), ecosystem),
            Strength::Alone => weak.push((folder(path), ecosystem)),
        }
    }
    // Build folders are only recognised beside a project file, because a name like "build" is common.
    let sure = starts.clone();
    starts.retain(|folder, _| !in_build_results(folder, &sure));
    // Outer folders first, so that a list of packages in a subfolder does not become a project too.
    weak.sort_unstable();
    for (folder, ecosystem) in weak {
        let around = above(folder).any(|folder| starts.contains_key(folder));
        if !around || starts.contains_key(folder) {
            add(&mut starts, folder, ecosystem);
        }
    }

    let places: HashMap<&str, usize> = starts.keys().copied().zip(0..).collect();
    let nearest = |folder: &str| above(folder).find_map(|folder| places.get(folder).copied());
    let projects = starts
        .iter()
        .map(|(&folder, ecosystems)| Project {
            folder: folder.to_owned(),
            ecosystems: ecosystems.clone(),
            inside: parent(folder).and_then(nearest),
        })
        .collect();
    let files = paths
        .iter()
        .map(|path| {
            let language = Language::of(path);
            let role = if in_packages(path) || in_build_results(folder(path), &starts) {
                Role::Generated
            } else if let Some(config) = config(path) {
                Role::Config(config)
            } else if language.is_some() {
                Role::Source
            } else {
                Role::Other
            };
            FileInfo {
                project: nearest(folder(path)),
                role,
                language,
            }
        })
        .collect();
    Groups { projects, files }
}

fn add<'a>(starts: &mut BTreeMap<&'a str, Vec<Ecosystem>>, folder: &'a str, found: Ecosystem) {
    let list = starts.entry(folder).or_default();
    if !list.contains(&found) {
        list.push(found);
        list.sort_unstable();
    }
}

fn normal(path: &str) -> String {
    // On Linux a backslash can be part of a name.
    if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path.to_owned()
    }
}

fn file_name(path: &str) -> &str {
    let separators: &[char] = if cfg!(windows) { &['/', '\\'] } else { &['/'] };
    path.rsplit(separators).next().unwrap_or(path)
}

fn folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

fn parent(path: &str) -> Option<&str> {
    (!path.is_empty()).then(|| folder(path))
}

/// The folder itself, then every folder around it, and the top folder last.
fn above(path: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(path), |path| parent(path))
}

enum Strength {
    /// Always starts a project.
    Sure,
    /// Starts one only if there is no project around it.
    Alone,
}

fn marker(name: &str) -> Option<(Strength, Ecosystem)> {
    Some(match name {
        "Cargo.toml" => (Strength::Sure, Ecosystem::Rust),
        "package.json" | "deno.json" | "deno.jsonc" => (Strength::Sure, Ecosystem::Node),
        "pyproject.toml" | "setup.py" => (Strength::Sure, Ecosystem::Python),
        "tsconfig.json" | "jsconfig.json" => (Strength::Alone, Ecosystem::Node),
        "requirements.txt" | "Pipfile" | "setup.cfg" => (Strength::Alone, Ecosystem::Python),
        _ => return None,
    })
}

/// Folders that tools fill with other people's code. Their names are used for nothing else.
fn in_packages(path: &str) -> bool {
    above(folder(path)).any(|folder| {
        matches!(
            file_name(folder),
            "node_modules"
                | "bower_components"
                | "site-packages"
                | "__pycache__"
                | ".venv"
                | ".tox"
                | ".nox"
                | ".mypy_cache"
                | ".pytest_cache"
                | ".ruff_cache"
                | ".next"
                | ".nuxt"
                | ".svelte-kit"
        ) || file_name(folder).ends_with(".egg-info")
            || is_unity_packages(folder)
    })
}

/// Unity downloads packages into `Library/PackageCache`. Either name alone is an ordinary folder.
fn is_unity_packages(folder: &str) -> bool {
    file_name(folder) == "PackageCache"
        && parent(folder).is_some_and(|around| file_name(around) == "Library")
}

/// Whether the folder is, or is inside, the build folder of a project.
fn in_build_results(path: &str, projects: &BTreeMap<&str, Vec<Ecosystem>>) -> bool {
    above(path).any(|folder| {
        let wanted: &[Ecosystem] = match file_name(folder) {
            "target" => &[Ecosystem::Rust],
            "dist" | "build" => &[Ecosystem::Node, Ecosystem::Python],
            "coverage" => &[Ecosystem::Node],
            _ => return false,
        };
        parent(folder)
            .and_then(|around| projects.get(around))
            .is_some_and(|found| found.iter().any(|ecosystem| wanted.contains(ecosystem)))
    })
}

fn config(path: &str) -> Option<Config> {
    let name = file_name(path);
    let around = file_name(folder(path));
    let exact = match name {
        "Cargo.toml"
        | "package.json"
        | "deno.json"
        | "deno.jsonc"
        | "pyproject.toml"
        | "setup.py"
        | "setup.cfg"
        | "requirements.txt"
        | "Pipfile"
        | "pnpm-workspace.yaml"
        | "MANIFEST.in" => Config::Package,
        "Cargo.lock"
        | "package-lock.json"
        | "npm-shrinkwrap.json"
        | "yarn.lock"
        | "pnpm-lock.yaml"
        | "bun.lock"
        | "bun.lockb"
        | "deno.lock"
        | "poetry.lock"
        | "uv.lock"
        | "pdm.lock"
        | "Pipfile.lock" => Config::Lock,
        "jsconfig.json"
        | "rust-toolchain"
        | "rust-toolchain.toml"
        | ".python-version"
        | ".nvmrc"
        | ".node-version"
        | ".npmrc"
        | ".yarnrc.yml"
        | "pyrightconfig.json"
        | "mypy.ini"
        | ".mypy.ini" => Config::Language,
        "rustfmt.toml"
        | ".rustfmt.toml"
        | "clippy.toml"
        | ".clippy.toml"
        | "deny.toml"
        | "ruff.toml"
        | ".ruff.toml"
        | ".flake8"
        | ".pylintrc"
        | ".isort.cfg"
        | "biome.json"
        | "biome.jsonc"
        | ".oxlintrc.json"
        | ".eslintignore"
        | ".prettierignore"
        | ".pre-commit-config.yaml" => Config::Style,
        "Makefile"
        | "makefile"
        | "justfile"
        | "Dockerfile"
        | "Containerfile"
        | "docker-compose.yml"
        | "docker-compose.yaml"
        | "compose.yml"
        | "compose.yaml"
        | ".dockerignore"
        | "tauri.conf.json"
        | "turbo.json"
        | "nx.json"
        | "lerna.json"
        | ".browserslistrc" => Config::Build,
        "pytest.ini" | "tox.ini" | "noxfile.py" | ".coveragerc" => Config::Test,
        ".gitlab-ci.yml"
        | ".travis.yml"
        | "azure-pipelines.yml"
        | "dependabot.yml"
        | "renovate.json" => Config::Automation,
        ".editorconfig" => Config::Editor,
        ".gitignore" | ".gitattributes" | ".gitmodules" => Config::Git,
        ".env" | ".envrc" => Config::Environment,
        _ => return config_by_pattern(path, name, around),
    };
    Some(exact)
}

fn config_by_pattern(path: &str, name: &str, around: &str) -> Option<Config> {
    let ends = |ends: &[&str]| ends.iter().any(|end| name.ends_with(end));
    if name.starts_with(".env.") {
        return Some(Config::Environment);
    }
    if name.starts_with("tsconfig.") && name.ends_with(".json") || name == "tsconfig.json" {
        return Some(Config::Language);
    }
    if name.starts_with("requirements") && name.ends_with(".txt") {
        return Some(Config::Package);
    }
    if [".eslintrc", ".prettierrc", ".stylelintrc"]
        .iter()
        .any(|start| name.starts_with(start))
    {
        return Some(Config::Style);
    }
    if name.starts_with(".babelrc") {
        return Some(Config::Build);
    }
    match around {
        ".cargo" if name == "config.toml" || name == "config" => return Some(Config::Language),
        ".vscode" if name.ends_with(".json") => return Some(Config::Editor),
        ".circleci" if ends(&[".yml", ".yaml"]) => return Some(Config::Automation),
        "workflows" if folder(path).ends_with(".github/workflows") && ends(&[".yml", ".yaml"]) => {
            return Some(Config::Automation);
        }
        _ => {}
    }
    // `vite.config.ts` and the like.
    let (tool, rest) = name.split_once(".config.")?;
    if !matches!(rest, "js" | "mjs" | "cjs" | "ts" | "mts" | "cts" | "json") {
        return None;
    }
    match tool {
        "eslint" | "prettier" | "stylelint" => Some(Config::Style),
        "jest" | "vitest" | "playwright" | "cypress" | "karma" => Some(Config::Test),
        "vite" | "webpack" | "rollup" | "babel" | "postcss" | "tailwind" | "next" | "nuxt"
        | "svelte" | "astro" | "tsup" | "esbuild" | "metro" => Some(Config::Build),
        _ => None,
    }
}
