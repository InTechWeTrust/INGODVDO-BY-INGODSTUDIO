// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;
use ingod_contracts::StorySource;
fn sample() -> StoryRevision {
    StoryRevision::new(
        vec![1, 2]
            .into_iter()
            .map(|id| StorySource {
                revision: 1,
                scene: 1,
                position: id,
                scene_number: 1,
                mode: Mode::TextVideo,
                text: StoryText {
                    id,
                    title: format!("Shot {id}"),
                    prompt: "<Picture 1> stands".into(),
                    seconds: 4,
                },
            })
            .collect(),
    )
}
#[test]
fn two_turns_preserve_previous_changes_and_only_authorized_text() -> Result<()> {
    let first = revise(&sample(), "เปลี่ยนชื่อ", |m| {
        assert!(m[1]["content"].as_str().unwrap().contains("เปลี่ยนชื่อ"));
        Ok(r#"{"reply":"ได้","changes":[{"id":2,"title":"สอง"},{"id":1,"seconds":6}]}"#.into())
    })?;
    let second = revise(&first, "เดิน", |m| {
        assert!(m[1]["content"].as_str().unwrap().contains("เปลี่ยนชื่อ"));
        Ok(r#"{"reply":"เรียบร้อย","changes":[{"id":1,"prompt":"<Picture 1> walks"}]}"#.into())
    })?;
    assert_eq!(second.shots[1].title, "สอง");
    assert_eq!(second.shots[0].seconds, 6);
    assert_eq!(second.turns.len(), 2);
    assert_eq!(second.shots[0].prompt, "<Picture 1> walks");
    assert_eq!(second.base, sample().base);
    Ok(())
}
#[test]
fn blocks_unknown_or_duplicate_ids_unselected_media_and_malformed_text() {
    for changes in [
        r#"{"id":3,"prompt":"other"}"#,
        r#"{"id":2,"seconds":66}"#,
        r#"{"id":2,"title":" "}"#,
        r#"{"id":2,"prompt":"<Picture 9>"}"#,
        r#"{"id":2,"prompt":"<Picture 1> <d>unfinished"}"#,
        r#"{"id":2,"seconds":4},{"id":2,"seconds":5}"#,
        r#"{"id":2,"input":"abc"}"#,
    ] {
        let reply = format!(r#"{{"reply":"ok","changes":[{changes}]}}"#);
        assert!(
            revise(&sample(), "update", |_| Ok(reply)).is_err(),
            "{changes}"
        );
    }
    assert!(revise(&sample(), " ", |_| panic!()).is_err());
}

#[test]
fn omitted_fields_preserve_exact_prompt_and_clarification_is_a_turn() -> Result<()> {
    let mut draft = sample();
    draft.base[0].text.prompt = "  <Picture 1>  under the tree\n".into();
    draft.shots[0].prompt = draft.base[0].text.prompt.clone();
    let question = revise(&draft, "rename", |_| {
        Ok(r#"{"reply":"which clip?","changes":[]}"#.into())
    })?;
    assert_eq!(question.changed().count(), 0);
    let done = revise(&question, "first", |_| {
        Ok(r#"{"reply":"done","changes":[{"id":1,"title":"Revised"}]}"#.into())
    })?;
    assert_eq!(done.shots[0].prompt, draft.shots[0].prompt);
    assert_eq!(done.turns.len(), 2);
    Ok(())
}
