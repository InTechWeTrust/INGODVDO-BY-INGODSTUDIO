// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;

fn files(items: &[(&str, &str)]) -> Vec<(String, Vec<u8>)> {
    items.iter().map(|(p, t)| (p.to_string(), t.as_bytes().to_vec())).collect()
}

const MD: &str = "---\nname: my-skill\ndescription: \"Writes prompts\"\n---\n# Body";

#[test]
fn reads_front_matter() {
    assert_eq!(front_matter(MD), ("my-skill".into(), "Writes prompts".into()));
    assert_eq!(front_matter("# no front matter"), (String::new(), String::new()));
}

#[test]
fn bundle_accepts_top_level_or_one_folder() {
    let top = Bundle::new(files(&[("SKILL.md", MD), ("references/a.txt", "a")])).unwrap();
    assert_eq!(top.name, "my-skill");
    let nested = Bundle::new(files(&[("Folder/SKILL.md", MD), ("Folder/references/a.txt", "a")])).unwrap();
    assert_eq!(nested.files.len(), 2);
    assert!(nested.files.iter().any(|(p, _)| p == Path::new("references/a.txt")));
}

#[test]
fn bundle_rejects_missing_or_deep_skill_md() {
    assert!(Bundle::new(files(&[("readme.txt", "x")])).is_err());
    assert!(Bundle::new(files(&[("a/b/SKILL.md", MD)])).is_err());
    assert!(Bundle::new(Vec::new()).is_err());
}

#[test]
fn name_falls_back_to_folder_and_is_checked() {
    let md = "---\ndescription: x\n---";
    assert_eq!(Bundle::new(files(&[("h3-notes/SKILL.md", md)])).unwrap().name, "h3-notes");
    assert!(Bundle::new(files(&[("Bad Name!/SKILL.md", md)])).is_err());
}

#[test]
fn paths_never_leave_the_skill() {
    assert!(inner_path("../x").is_none());
    assert!(inner_path("C:/x").is_none());
    assert!(inner_path("/x").is_none());
    assert_eq!(inner_path("./references/a.txt"), Some(PathBuf::from("references/a.txt")));
    assert!(Bundle::new(files(&[("SKILL.md", MD), ("../evil.txt", "x")])).is_err());
}

#[test]
fn install_lists_and_replaces() {
    let root = tempfile::tempdir().unwrap();
    let name = Bundle::new(files(&[("SKILL.md", MD), ("references/a.txt", "a")]))
        .unwrap()
        .install(root.path())
        .unwrap();
    assert_eq!(name, "my-skill");
    let listed = list_in(root.path()).unwrap();
    assert_eq!(listed[0].files, vec!["SKILL.md", "references/a.txt"]);
    assert!(!listed[0].default);
    Bundle::new(files(&[("SKILL.md", MD)])).unwrap().install(root.path()).unwrap();
    assert_eq!(list_in(root.path()).unwrap()[0].files, vec!["SKILL.md"]);
}

#[test]
fn archives_round_trip() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("my.skill");
    let mut zip = zip::ZipWriter::new(fs::File::create(&file).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("my-skill/SKILL.md", options).unwrap();
    zip.write_all(MD.as_bytes()).unwrap();
    zip.start_file("my-skill/references/b.txt", options).unwrap();
    zip.write_all(b"b").unwrap();
    zip.finish().unwrap();
    let bundle = Bundle::new(read_archive(&file).unwrap()).unwrap();
    assert_eq!(bundle.name, "my-skill");
    assert_eq!(bundle.files.len(), 2);
}

#[test]
fn defaults_are_pinned() {
    for remote in DEFAULTS {
        assert!(remote.base.contains("/MiniMax-AI/MiniMax-H3/"));
        assert!(remote.base.split('/').any(|part| part.len() == 40));
        assert!(remote.files.iter().any(|(p, _)| *p == "SKILL.md"));
        assert!(remote.files.iter().all(|(_, sha)| sha.len() == 64));
    }
}

#[test]
fn text_to_h3prompt_reads_the_installed_skill() {
    let root = tempfile::tempdir().unwrap();
    let desktop = Desktop::open(root.path().join("data")).unwrap();
    assert!(h3_prompt_guide(&desktop, false).is_none());
    let md = "---\nname: h3-prompt-writing\ndescription: H3\n---\n# H3 Prompt Writing";
    Bundle::new(files(&[
        ("SKILL.md", md),
        ("references/base-en.txt", "BASE GUIDE"),
        ("references/ref-en.txt", "REFERENCE GUIDE"),
    ]))
    .unwrap()
    .install(&folder(&desktop).unwrap())
    .unwrap();
    let plain = h3_prompt_guide(&desktop, false).unwrap();
    assert!(plain.contains("# H3 Prompt Writing") && plain.contains("BASE GUIDE"));
    assert!(!plain.contains("REFERENCE GUIDE"));
    assert!(h3_prompt_guide(&desktop, true).unwrap().contains("REFERENCE GUIDE"));
}

#[test]
fn built_in_skills_match_their_sources() {
    // resources/skills/*.skill are packed from skills/<name>/ by tools/pack_skills.py.
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../skills");
    for (name, bytes) in BUNDLED {
        let bundle = bundled(name, bytes).unwrap();
        let mut packed: Vec<(String, Vec<u8>)> = bundle
            .files
            .iter()
            .map(|(path, bytes)| (path.to_string_lossy().replace('\\', "/"), bytes.clone()))
            .collect();
        packed.sort();
        let mut names = Vec::new();
        let mut total = 0;
        walk(&source.join(name), &source.join(name), &mut names, &mut total).unwrap();
        let mut on_disk: Vec<(String, Vec<u8>)> = names
            .into_iter()
            .map(|file| {
                let text = fs::read(source.join(name).join(&file)).unwrap();
                (file, String::from_utf8(text).unwrap().replace("\r\n", "\n").into_bytes())
            })
            .collect();
        on_disk.sort();
        assert_eq!(packed, on_disk, "{name}.skill is out of date: run python tools/pack_skills.py");
        let skill_md = String::from_utf8(packed.iter().find(|(p, _)| p == "SKILL.md").unwrap().1.clone()).unwrap();
        assert_eq!(front_matter(&skill_md).0, *name);
        assert!(!version_of(&skill_md).is_empty(), "{name} needs a version line");
        assert!(skill_md.len() < 26_000, "{name}: GODO reads at most 26000 characters of a skill file");
    }
}

#[test]
fn built_in_skills_are_offered_once_and_updated() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let first = install_bundled(root, false).unwrap();
    assert_eq!(first.len(), BUNDLED.len());
    assert!(list_in(root).unwrap().iter().all(|s| s.default));
    // Uninstalled by the person: the next start leaves it out.
    let (gone, _) = BUNDLED[0];
    fs::remove_dir_all(root.join(gone)).unwrap();
    assert!(install_bundled(root, false).unwrap().is_empty());
    assert!(!root.join(gone).exists());
    // An older installed copy is brought up to the version the app carries.
    let (kept, _) = BUNDLED[1];
    let md = root.join(kept).join("SKILL.md");
    let old = fs::read_to_string(&md).unwrap().replacen("version: ", "version: 0.0.0-old ", 1);
    fs::write(&md, old).unwrap();
    assert_eq!(install_bundled(root, false).unwrap(), vec![kept.to_owned()]);
    assert!(!fs::read_to_string(&md).unwrap().contains("0.0.0-old"));
    // The Settings button brings back every missing one.
    assert_eq!(install_bundled(root, true).unwrap(), vec![gone.to_owned()]);
}

#[test]
fn old_marker_means_only_h3_was_offered() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join(OFFERED), "1").unwrap();
    assert_eq!(offered(root.path()), vec![H3_PROMPT_SKILL.to_owned()]);
    mark_offered(root.path(), &["ingodvdo-workflow".to_owned()]).unwrap();
    assert_eq!(offered(root.path()), vec![H3_PROMPT_SKILL.to_owned(), "ingodvdo-workflow".to_owned()]);
}
