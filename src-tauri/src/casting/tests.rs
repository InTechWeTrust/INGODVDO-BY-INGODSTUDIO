// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;
use ingod_contracts::{Audio, Mode, ReferenceGuidance};
use std::io::Cursor;

fn spec() -> RenderSpec {
    RenderSpec {
        mode: Mode::CharacterSwap,
        references: vec!["a.png".into(), "motion.mp4".into(), "b.jpg".into()],
        audio: Audio::Guide,
        seed: 91,
        prompt: "Retain the blue lighting.".into(),
        ..Default::default()
    }
}

#[test]
fn map_keeps_identity_order_while_people_cross() -> Result<()> {
    let input = spec();
    let jobs = plan(&input, false, &["right".into(), "left".into()])?;
    assert_eq!(jobs.len(), 1);
    let job = &jobs[0];
    assert_eq!(job.references, ["motion.mp4", "a.png", "b.jpg"]);
    assert!(job.prompt.contains("A simultaneous two-shot"));
    assert!(
        job.prompt
            .contains("<Subject 2> follows the leftmost person")
    );
    assert!(job.prompt.contains("retention_analysis:"));
    assert!(job.prompt.contains("overall_soundscape:"));
    assert!(job.prompt.contains("<Video 1>"));
    assert!(job.prompt.contains("right") && job.prompt.contains("<Picture 1>"));
    assert!(job.prompt.contains("left") && job.prompt.contains("<Picture 2>"));
    assert!(job.prompt.contains(&input.prompt));
    assert_eq!(job.audio, Audio::Guide);
    assert!(plan(&input, false, &["left".into(), "left".into()]).is_err());
    assert!(plan(&input, false, &["left".into()]).is_err());
    Ok(())
}

#[test]
fn candidates_reindex_tela_guidance_and_prompt_per_take() -> Result<()> {
    let mut input = spec();
    input.options.guidance.references = vec![
        ReferenceGuidance {
            size: "match".into(),
            prompt_only: false,
        },
        ReferenceGuidance::default(),
        ReferenceGuidance {
            size: "max".into(),
            prompt_only: false,
        },
    ];
    let pair = plan(&input, false, &["left".into(), "right".into()])?;
    assert_eq!(pair[0].options.guidance.reference_suffix(0), "");
    assert_eq!(pair[0].options.guidance.reference_suffix(1), ":match");
    assert_eq!(pair[0].options.guidance.reference_suffix(2), ":max");
    let jobs = plan(&input, true, &["center".into()])?;
    assert_eq!(jobs.len(), 2);
    assert_eq!(jobs[0].references, ["a.png", "motion.mp4"]);
    assert_eq!(jobs[1].references, ["motion.mp4", "b.jpg"]);
    assert_eq!(jobs[1].options.guidance.reference_suffix(1), ":max");
    for job in jobs {
        assert_eq!(job.seed, 91);
        assert!(job.prompt.contains("<Picture 1>"));
        assert!(!job.prompt.contains("<Picture 2>"));
    }
    Ok(())
}

#[test]
fn reject_dangling_or_competing_references() {
    for file in ["motion2.mov", "a.png", "voice.wav"] {
        let mut input = spec();
        input.references.push(file.into());
        assert!(plan(&input, true, &["left".into()]).is_err());
    }
    let mut input = spec();
    input.options.frame_pins = vec![Some(5), None];
    assert!(plan(&input, true, &["left".into()]).is_err());
    let input = RenderSpec {
        prompt: "<Picture 2>".into(),
        ..spec()
    };
    assert!(plan(&input, true, &["left".into()]).is_err());
}

#[test]
fn imported_clip_rejects_local_or_ambiguous_destinations_without_fetching() {
    use url_import::*;
    for url in [
        "http://media.example.org/a.mp4",
        "https://localhost/a.mp4",
        "https://test.internal/v",
        "https://127.1/x",
        "https://[::1]/",
        "https://2130706433/a",
        "https://a:b@site.org/a",
        "https://x.org:9000/a",
        "file:///a.mp4",
    ] {
        assert!(validate_url(url).is_err(), "{url}");
    }
    for address in [
        "10.1.2.3",
        "127.0.0.1",
        "172.16.4.2",
        "172.31.255.255",
        "192.168.1.4",
        "192.0.2.3",
        "100.64.0.1",
        "169.254.169.254",
        "168.63.129.16",
        "198.18.4.3",
        "203.0.113.3",
        "224.0.0.4",
        "::ffff:127.0.0.1",
        "::1",
        "fe80::1",
        "2001:db8::1",
        "2002:7f00:1::1",
        "fd00::1",
    ] {
        assert!(!public(address.parse().unwrap()), "{address}");
    }
    assert!(validate_url("https://cdn.example.org/movie?file=1").is_ok());
    assert!(public("1.1.1.1".parse().unwrap()));
    assert!(public("2606:4700:4700::1111".parse().unwrap()));
}

#[test]
fn streaming_is_bounded_and_rejects_html_or_truncated_data() {
    use url_import::*;
    let media = b"\x00\x00\x00\x18ftypisom012345678901";
    let mut sink = Vec::new();
    assert!(stream(Cursor::new(media), &mut sink, Some(24), 24).is_ok());
    assert_eq!(&sink, media);
    assert!(stream(Cursor::new(media), &mut Vec::new(), None, 23).is_err());
    assert!(stream(Cursor::new(media), &mut Vec::new(), Some(25), 30).is_err());
    assert!(
        stream(
            Cursor::new(b"<html>media</html>"),
            &mut Vec::new(),
            None,
            30
        )
        .is_err()
    );
    assert!(
        stream(
            Cursor::new(b"#EXTM3U\nhttp://localhost"),
            &mut Vec::new(),
            None,
            40
        )
        .is_err()
    );
}

#[test]
fn reject_foreign_media_before_any_cast_job_is_added() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let desktop = Desktop::open(temp.path().to_owned())?;
    let (series, episode) = desktop.db(|db| db.studio_target(None))?;
    let other = desktop.db(|db| db.create_series("another", ""))?;
    let mut request = spec();
    request.seed = -1;
    for (index, path) in request.references.iter_mut().enumerate() {
        let source = temp.path().join(&*path);
        std::fs::write(&source, b"fixture")?;
        let owner = if index == 2 { other } else { series };
        let id = copy_asset(&desktop, owner, "guide", "media", &source.to_string_lossy())?;
        *path = desktop.db(|db| db.asset(id))?.path;
    }
    let positions = ["center".to_string()];
    assert!(enqueue(&desktop, Some(episode), &request, true, &positions).is_err());
    assert!(desktop.db(|db| db.jobs())?.is_empty());
    let source = temp.path().join("b.jpg");
    let id = copy_asset(
        &desktop,
        series,
        "replacement",
        "media",
        &source.to_string_lossy(),
    )?;
    request.references[2] = desktop.db(|db| db.asset(id))?.path;
    let ids = enqueue(&desktop, Some(episode), &request, true, &positions)?;
    assert_eq!(ids.len(), 2);
    let first = desktop.db(|db| db.job(ids[0]))?;
    let second = desktop.db(|db| db.job(ids[1]))?;
    assert!(first.spec.seed >= 0);
    assert_eq!(first.spec.seed, second.spec.seed);
    assert_ne!(
        desktop.db(|db| db.job(ids[0]))?.spec.references,
        desktop.db(|db| db.job(ids[1]))?.spec.references
    );
    Ok(())
}

#[test]
fn every_hop_requires_a_public_https_destination_and_explicit_consent() -> Result<()> {
    let address = "https://media.example.org/main.mp4";
    assert!(url_import::approved(address, false).is_err());
    let base = url_import::approved(address, true)?;
    for next in [
        "//127.0.0.1/clip",
        "http://cdn.example.org/x",
        "https://route.local/file",
        "https://cdn.example.org:8080/x",
    ] {
        assert!(url_import::redirect(&base, next).is_err());
    }
    assert_eq!(
        url_import::redirect(&base, "/final.mp4")?.as_str(),
        "https://media.example.org/final.mp4"
    );
    Ok(())
}

#[test]
fn three_roles_and_eight_candidates_are_bounded() -> Result<()> {
    let mut input = spec();
    input.references.push("third.webp".into());
    let cast = plan(
        &input,
        false,
        &["left".into(), "center".into(), "right".into()],
    )?;
    assert!(
        cast[0]
            .prompt
            .contains("rightmost person with the full appearance of <Picture 3>")
    );
    input.references.extend((4..=8).map(|i| format!("{i}.png")));
    let jobs = plan(&input, true, &["only".into()])?;
    assert_eq!(jobs.len(), 8);
    assert!(
        jobs.iter()
            .all(|j| j.references.len() == 2 && j.references.iter().any(|p| p == "motion.mp4"))
    );
    input.references.push("ninth.png".into());
    assert!(plan(&input, true, &["left".into()]).is_err());
    Ok(())
}
