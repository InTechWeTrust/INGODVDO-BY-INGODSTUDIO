// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;

fn library() -> Result<(tempfile::TempDir, Desktop)> {
    let root = tempfile::tempdir()?;
    let desktop = Desktop::open(root.path().join("data"))?;
    Ok((root, desktop))
}

#[test]
fn every_shelf_starts_with_its_own_folder() -> Result<()> {
    let (_root, desktop) = library()?;
    for shelf in Shelf::ALL {
        let view = view(&desktop, shelf, "")?;
        // The voice shelf also lists the spoken lines the app made (and each project's sound folder).
        assert_eq!(view.folders.len(), if shelf == Shelf::Voice { 2 } else { 1 });
        assert!(view.folders[0].default && view.folders[0].exists);
        assert!(view.folders[1..].iter().all(|f| f.auto && !f.default));
        assert!(view.folders[0].path.replace('\\', "/").ends_with(&format!("sound/{}", shelf.folder_name())) && !view.folders[0].path.contains("input"));
    }
    Ok(())
}

#[test]
fn bound_folders_list_audio_only_and_stay_untouched() -> Result<()> {
    let (root, desktop) = library()?;
    let music = root.path().join("my music");
    fs::create_dir_all(music.join("album/disc 1"))?;
    fs::write(music.join("b.MP3"), b"x")?;
    fs::write(music.join("a.wav"), b"xx")?;
    fs::write(music.join("cover.jpg"), b"x")?;
    fs::write(music.join("album/disc 1/c.flac"), b"xxx")?;
    bind(&desktop, Shelf::Music, &music.to_string_lossy())?;
    bind(&desktop, Shelf::Music, &music.to_string_lossy())?; // twice is once
    let shown = view(&desktop, Shelf::Music, "")?;
    assert_eq!(shown.folders.len(), 2);
    assert_eq!(shown.folders[1].files, 3);
    let names: Vec<_> = shown.files.iter().map(|f| (f.name.as_str(), f.kind.as_str())).collect();
    assert_eq!(names, [("a", "wav"), ("c", "flac"), ("b", "mp3")]);
    assert!(shown.files.iter().all(|f| f.folder == shown.folders[1].path));
    assert!(view(&desktop, Shelf::Bgm, "")?.files.is_empty());
    // A search looks at every file and lists only the matches; folder counts stay whole.
    let found = view(&desktop, Shelf::Music, "disc 1")?;
    assert_eq!(found.files.len(), 1);
    assert_eq!(found.files[0].name, "c");
    assert_eq!(found.folders[1].files, 3);
    unbind(&desktop, Shelf::Music, &shown.folders[1].path)?;
    assert_eq!(view(&desktop, Shelf::Music, "")?.folders.len(), 1);
    assert!(music.join("a.wav").exists() && music.join("album/disc 1/c.flac").exists());
    Ok(())
}

#[test]
fn the_own_folder_cannot_be_unbound_and_missing_folders_are_refused() -> Result<()> {
    let (root, desktop) = library()?;
    let own = view(&desktop, Shelf::Bgm, "")?.folders.remove(0).path;
    assert!(unbind(&desktop, Shelf::Bgm, &own).is_err());
    assert!(bind(&desktop, Shelf::Bgm, &root.path().join("missing").to_string_lossy()).is_err());
    assert!(bind(&desktop, Shelf::Bgm, "relative/path").is_err());
    Ok(())
}

#[test]
fn reveal_only_reaches_library_paths() -> Result<()> {
    let (root, desktop) = library()?;
    let voices = root.path().join("voices");
    fs::create_dir_all(&voices)?;
    bind(&desktop, Shelf::Voice, &voices.to_string_lossy())?;
    let voices = dunce::canonicalize(voices)?;
    assert!(in_library(&desktop, &voices.join("hero.wav"))?);
    assert!(in_library(&desktop, &voices)?);
    assert!(!in_library(&desktop, &root.path().join("voices-other/x.wav"))?);
    assert!(!in_library(&desktop, Path::new("C:\\Windows\\notepad.exe"))?);
    Ok(())
}
