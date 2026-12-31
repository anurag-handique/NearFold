use nearfold_code_map::{Config, Ecosystem, Groups, Language, Role, group};

fn folders(groups: &Groups) -> Vec<&str> {
    groups
        .projects
        .iter()
        .map(|project| project.folder.as_str())
        .collect()
}

/// The folder of the project that a file belongs to.
fn owner<'a>(files: &[&str], groups: &'a Groups, file: &str) -> Option<&'a str> {
    let place = files.iter().position(|&found| found == file).unwrap();
    let project = groups.files[place].project?;
    Some(&groups.projects[project].folder)
}

#[test]
fn a_workspace_with_several_languages() {
    let files = [
        "app/Cargo.toml",
        "app/Cargo.lock",
        "app/package.json",
        "app/crates/core/Cargo.toml",
        "app/crates/core/src/lib.rs",
        "app/ui/tsconfig.json",
        "app/ui/src/main.tsx",
        "app/README.md",
        "scripts/tool/pyproject.toml",
        "scripts/tool/src/tool/__init__.py",
        "scripts/loose.py",
        "photo.jpg",
    ];
    let groups = group(&files);
    assert_eq!(folders(&groups), ["app", "app/crates/core", "scripts/tool"]);
    assert_eq!(
        groups.projects[0].ecosystems,
        [Ecosystem::Rust, Ecosystem::Node]
    );
    assert_eq!(groups.projects[1].inside, Some(0));
    assert_eq!(groups.projects[2].inside, None);
    assert_eq!(
        owner(&files, &groups, "app/crates/core/src/lib.rs"),
        Some("app/crates/core")
    );
    // Settings for a part of a project do not make it another project.
    assert_eq!(owner(&files, &groups, "app/ui/src/main.tsx"), Some("app"));
    assert_eq!(owner(&files, &groups, "scripts/loose.py"), None);
    let role = |place: usize| groups.files[place].role;
    assert_eq!(role(0), Role::Config(Config::Package));
    assert_eq!(role(1), Role::Config(Config::Lock));
    assert_eq!(role(4), Role::Source);
    assert_eq!(role(5), Role::Config(Config::Language));
    assert_eq!(role(7), Role::Other);
    assert_eq!(groups.files[6].language, Some(Language::TypeScriptJsx));
}

#[test]
fn the_top_folder_can_be_a_project() {
    let files = ["setup.py", "a.py", "deep/er/b.py"];
    let groups = group(&files);
    assert_eq!(folders(&groups), [""]);
    assert!(groups.files.iter().all(|file| file.project == Some(0)));
}

#[test]
fn installed_packages_and_build_results_are_not_projects() {
    let files = [
        "app/package.json",
        "app/node_modules/other/package.json",
        "app/node_modules/other/index.js",
        "app/dist/package.json",
        "app/dist/app.js",
        "tool/Cargo.toml",
        "tool/target/package/tool-0.1.0/Cargo.toml",
        "tool/target/debug/build.rs",
        "py/requirements.txt",
        "py/my-env/pyvenv.cfg",
        "py/my-env/lib/setup.py",
        "py/build/lib/a.py",
        // Not beside a project file, so these are ordinary folders.
        "photos/target/a.py",
        "photos/build/b.py",
        "photos/venv/c.py",
    ];
    let groups = group(&files);
    assert_eq!(folders(&groups), ["app", "py", "tool"]);
    for (file, info) in files.iter().zip(&groups.files) {
        let generated = [
            "node_modules",
            "/dist/",
            "tool/target",
            "my-env/",
            "py/build",
        ];
        let expected = generated.iter().any(|part| file.contains(part));
        assert_eq!(info.role == Role::Generated, expected, "{file}");
    }
}

#[test]
fn unity_downloaded_packages_are_not_projects() {
    let files = [
        "game/package.json",
        "game/Library/PackageCache/com.unity.a@1.0.0/package.json",
        "game/Library/PackageCache/com.unity.a@1.0.0/Editor/a.js",
        // The user's own: a package kept in the project, and folders that only share a name.
        "game/Packages/com.me.b/package.json",
        "books/Library/c.py",
        "other/PackageCache/package.json",
    ];
    let groups = group(&files);
    assert_eq!(
        folders(&groups),
        ["game", "game/Packages/com.me.b", "other/PackageCache"]
    );
    for (file, info) in files.iter().zip(&groups.files) {
        let generated = file.contains("Library/PackageCache/");
        assert_eq!(info.role == Role::Generated, generated, "{file}");
    }
}

#[test]
fn a_list_of_packages_starts_a_project_only_on_its_own() {
    let files = [
        "a/requirements.txt",
        "a/docs/requirements.txt",
        "b/pyproject.toml",
        "b/docs/requirements.txt",
    ];
    assert_eq!(folders(&group(&files)), ["a", "b"]);
}

#[test]
fn configuration_files() {
    for (file, expected) in [
        ("tsconfig.build.json", Config::Language),
        ("a/.cargo/config.toml", Config::Language),
        ("rustfmt.toml", Config::Style),
        (".eslintrc.cjs", Config::Style),
        ("eslint.config.js", Config::Style),
        ("vite.config.ts", Config::Build),
        ("a/Dockerfile", Config::Build),
        ("vitest.config.mts", Config::Test),
        ("pytest.ini", Config::Test),
        (".github/workflows/checks.yml", Config::Automation),
        ("a/.vscode/settings.json", Config::Editor),
        (".gitignore", Config::Git),
        (".env", Config::Environment),
        ("a/.env.local", Config::Environment),
        ("requirements-dev.txt", Config::Package),
    ] {
        assert_eq!(
            group(&[file]).files[0].role,
            Role::Config(expected),
            "{file}"
        );
    }
    for file in [
        "config.toml",
        "workflows/a.yml",
        "my.config.ts",
        "environment",
        "settings.json",
    ] {
        assert!(
            !matches!(group(&[file]).files[0].role, Role::Config(_)),
            "{file}"
        );
    }
}

#[test]
fn odd_names_do_no_harm() {
    let deep = format!("{}Cargo.toml", "a/".repeat(5000));
    for file in [
        "",
        "/",
        "//",
        "../Cargo.toml",
        "C:\\a\\Cargo.toml",
        "\u{202e}.rs",
        &deep,
    ] {
        assert_eq!(group(&[file]).files.len(), 1);
    }
    assert_eq!(group::<&str>(&[]), Groups::default());
}

#[test]
fn many_files_take_little_time() {
    let files: Vec<String> = (0..100_000)
        .map(|number| match number % 100 {
            0 => format!("top/project{number}/Cargo.toml"),
            _ => format!(
                "top/project{}/src/deep/er/file{number}.rs",
                number / 100 * 100
            ),
        })
        .collect();
    let started = std::time::Instant::now();
    let groups = group(&files);
    assert_eq!(groups.projects.len(), 1000);
    assert!(groups.files.iter().all(|file| file.project.is_some()));
    assert!(started.elapsed().as_secs() < 10);
}
