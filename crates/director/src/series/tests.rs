// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;
use std::cell::RefCell;

fn brief() -> Brief {
    Brief {
        idea: "แม่ค้าตลาดน้ำตามหาแมวที่หายไป".into(),
        episodes: 2,
        min_seconds: 30,
        max_seconds: 40,
        aspect: "vertical".into(),
        ..Brief::default()
    }
}

fn bible() -> Bible {
    serde_json::from_value(json!({
        "title": "แมวหาย", "logline": "แม่ค้าตามหาแมว", "look": "ฟ้าหม่น แสงเช้า", "arc": "ได้แมวคืน",
        "characters": [
            {"name": "แม่ลำดวน", "voice": "หญิงวัยห้าสิบ เสียงแหบ", "picture_prompt": "sheet",
             "variants": [{"name": "แม่ลำดวน ชุดฝน", "change": "เสื้อกันฝน", "picture_prompt": "sheet"}]},
            {"name": "ต้น", "voice": "ชายหนุ่ม", "picture_prompt": "sheet"}
        ],
        "places": [{"name": "ตลาดน้ำ", "picture_prompt": "market"}],
        "props": [{"name": "ตะกร้า", "picture_prompt": "basket"}],
        "episodes": [
            {"number": 1, "title": "หาย", "premise": "แมวหาย", "hook": "ใครเอาไป"},
            {"number": 2, "title": "เจอ", "premise": "ตามหา", "hook": "แมวไม่ใช่แมว"}
        ]
    }))
    .unwrap()
}

fn script_json() -> Value {
    json!({
        "number": 1, "title": "หาย", "synopsis": "เช้าวันหนึ่ง", "cliffhanger": "ตะกร้าว่าง",
        "scenes": [{"title": "เช้า", "place": "ตลาดน้ำ", "time": "เช้า", "purpose": "แมวหาย", "clips": [
            {"title": "ตะกร้าว่าง", "seconds": 8, "hard_cut": false, "characters": ["แม่ลำดวน"], "props": ["ตะกร้า"],
             "shot": "close-up", "camera": "slow push in", "action": "มองตะกร้า", "end_state": "ยืนริมเรือ",
             "lines": [{"speaker": "แม่ลำดวน", "text": "ส้มหายไปไหน"}]},
            {"title": "ต้นเดินมา", "seconds": 8, "characters": ["แม่ลำดวน", "ต้น"],
             "shot": "two shot", "camera": "locked off", "action": "ต้นยื่นปลอกคอ", "end_state": "ยืนคู่กัน",
             "lines": [{"speaker": "ต้น", "text": "ป้า ผมเจอนี่ที่ท่าน้ำ"}]},
            {"title": "ปลอกคอ", "seconds": 14, "characters": ["แม่ลำดวน"], "shot": "insert", "camera": "tilt down",
             "action": "มือกำปลอกคอ", "end_state": "กำแน่น"}
        ]}]
    })
}

fn prompts_json() -> Value {
    json!({"prompts": [
        {"clip": "1.1", "prompt": "Close-up, 50 mm, cold dawn light at ตลาดน้ำ. Slow push in. แม่ลำดวน stares into the empty ตะกร้า and whispers in natural Thai: แม่ลำดวน <d>ส้มหายไปไหน</d> Water lapping."},
        {"clip": "1.2", "prompt": "Continuing from the last frame at ตลาดน้ำ, two shot. ต้น walks up holding a collar and says shyly: ต้น <d>ป้า ผมเจอนี่ที่ท่าน้ำ</d> แม่ลำดวน keeps her mouth closed."},
        {"clip": "1.3", "prompt": "Continuing from the last frame at ตลาดน้ำ, insert, tilt down to แม่ลำดวน's hand closing on the collar. Boat engine far away."}
    ]})
}

/// A brain that answers from a list and records what it was asked.
fn brain(replies: Vec<Value>) -> (RefCell<Vec<Value>>, RefCell<Vec<String>>) {
    (RefCell::new(Vec::new()), RefCell::new(replies.into_iter().rev().map(|v| v.to_string()).collect()))
}

#[test]
fn thai_lines_are_timed_without_marks_above_and_below() {
    let (thai, _, _) = spoken_units("น้ำ");
    assert_eq!(thai, 2, "น and ำ; the tone mark is not a letter of its own");
    assert!((speaking_seconds("ส้มหายไปไหน") - 0.9).abs() < 0.11);
    assert!((speaking_seconds("where did she go") - 1.6).abs() < 0.01);
}

#[test]
fn a_full_episode_goes_from_script_to_an_importable_plan() -> Result<()> {
    let brief = brief();
    let bible = bible();
    let (asked, replies) = brain(vec![script_json(), prompts_json()]);
    let mut respond = |messages: Value| {
        asked.borrow_mut().push(messages);
        Ok(replies.borrow_mut().pop().expect("no more replies"))
    };
    let script = write_script(&brief, &bible, None, 1, &mut respond)?;
    assert!(script.scenes[0].clips[0].hard_cut, "the episode opens fresh");
    assert_eq!(script.seconds(), 30);
    let prompts = write_prompts(&brief, &bible, &script, &mut respond)?;
    let plan = episode_plan(&script, &prompts)?;
    let again = crate::parse_episode(&serde_json::to_string(&plan)?)?;
    assert_eq!(again.scenes[0].shots.len(), 3);
    assert_eq!(again.title, "EP01 หาย");
    assert!(!again.scenes[0].shots[1].hard_cut && again.scenes[0].shots[1].continues());
    let asked = asked.borrow();
    assert_eq!(asked.len(), 2);
    assert!(asked[0][0]["content"].as_str().unwrap().contains("showrunner"));
    assert!(asked[0][1]["content"].as_str().unwrap().contains("ตลาดน้ำ"));
    Ok(())
}

#[test]
fn a_failed_check_goes_back_with_its_reasons() -> Result<()> {
    let brief = brief();
    let bible = bible();
    let mut wrong = script_json();
    wrong["scenes"][0]["place"] = json!("ร้านกาแฟ");
    wrong["scenes"][0]["clips"][0]["lines"][0]["text"] = json!("ส้มหายไปไหนแล้วเนี่ยฉันตามหามาทั้งเช้าแล้วนะไม่เจอเลย ".repeat(3));
    let (asked, replies) = brain(vec![wrong, script_json()]);
    let mut respond = |messages: Value| {
        asked.borrow_mut().push(messages);
        Ok(replies.borrow_mut().pop().expect("no more replies"))
    };
    write_script(&brief, &bible, None, 1, &mut respond)?;
    let asked = asked.borrow();
    assert_eq!(asked.len(), 2);
    let retry = asked[1][1]["content"].as_str().unwrap();
    assert!(retry.contains("ร้านกาแฟ") && retry.contains("is not in the places list"), "{retry}");
    assert!(retry.contains("Shorten the lines"), "{retry}");
    assert_eq!(asked[1].as_array().unwrap().len(), 2, "still one brief and one message");
    Ok(())
}

#[test]
fn three_bad_answers_stop_the_step() {
    let brief = brief();
    let bible = bible();
    let mut respond = |_: Value| Ok("not json".to_owned());
    let error = write_script(&brief, &bible, None, 1, &mut respond).unwrap_err().to_string();
    assert!(error.contains("3 times"), "{error}");
}

#[test]
fn script_checks_catch_length_names_and_speakers() {
    let brief = Brief { min_seconds: 60, max_seconds: 90, ..brief() };
    let names = bible().names();
    let mut script: Script = serde_json::from_value(script_json()).unwrap();
    script.scenes[0].clips[1].lines[0].speaker = "แม่ลำดวน ชุดฝน".into();
    script.scenes[0].clips[2].seconds = 20;
    script.scenes[0].clips[2].props = vec!["มีด".into()];
    let problems = check::script(&brief, &names, 1, &script).join("\n");
    assert!(problems.contains("must run 60–90 s"), "{problems}");
    assert!(problems.contains("a clip runs 3–15 s"), "{problems}");
    assert!(problems.contains("prop \"มีด\""), "{problems}");
    assert!(problems.contains("speaks on screen"), "{problems}");
}

#[test]
fn prompt_checks_want_every_line_word_for_word_and_no_strangers() {
    let bible = bible();
    let script: Script = serde_json::from_value(script_json()).unwrap();
    let mut prompts: Vec<ClipPrompt> = serde_json::from_value(prompts_json()["prompts"].clone()).unwrap();
    let ids: Vec<String> = ["1.1", "1.2", "1.3"].map(String::from).to_vec();
    assert!(check::prompts(&bible, &script, &ids, &prompts).is_empty());
    prompts[0].prompt = prompts[0].prompt.replace("ส้มหายไปไหน", "ส้มไปไหน");
    prompts[2].prompt.push_str(" ต้น watches from the bridge.");
    let problems = check::prompts(&bible, &script, &ids, &prompts).join("\n");
    assert!(problems.contains("word for word"), "{problems}");
    assert!(problems.contains("\"ต้น\" is named but is not in this clip"), "{problems}");
    let problems = check::prompts(&bible, &script, &ids, &prompts[..2]).join("\n");
    assert!(problems.contains("exactly one prompt per clip"), "{problems}");
}

#[test]
fn a_look_counts_as_its_own_name() {
    let bible = bible();
    let script: Script = serde_json::from_value(json!({"scenes": [{"place": "ตลาดน้ำ", "clips": [
        {"seconds": 5, "characters": ["แม่ลำดวน ชุดฝน"], "shot": "s", "camera": "c", "action": "a", "end_state": "e"}]}]}))
    .unwrap();
    let ids = vec!["1.1".to_owned()];
    let ok = vec![ClipPrompt { clip: "1.1".into(), prompt: "Wide, rain at ตลาดน้ำ. แม่ลำดวน ชุดฝน runs.".into() }];
    assert!(check::prompts(&bible, &script, &ids, &ok).is_empty());
    let base = vec![ClipPrompt { clip: "1.1".into(), prompt: "Wide, rain at ตลาดน้ำ. แม่ลำดวน runs.".into() }];
    assert!(!check::prompts(&bible, &script, &ids, &base).is_empty(), "the main look would attach the wrong picture");
}

#[test]
fn bible_checks_want_every_episode_and_unique_names() {
    let brief = Brief { episodes: 3, ..brief() };
    let mut bible = bible();
    bible.props.push(Prop { name: "ต้น".into(), look: String::new(), picture_prompt: "tree".into() });
    let problems = check::bible(&brief, &bible).join("\n");
    assert!(problems.contains("episodes 1 to 3"), "{problems}");
    assert!(problems.contains("\"ต้น\" is used twice"), "{problems}");
    let saved = vec![Saved { name: "ตลาดน้ำ".into(), kind: "location".into() }];
    let missing: Vec<_> = bible.missing_pictures(&saved).into_iter().map(|m| m.1).collect();
    assert!(missing.contains(&"แม่ลำดวน ชุดฝน".to_owned()) && !missing.contains(&"ตลาดน้ำ".to_owned()));
}

#[test]
fn briefs_are_checked_before_any_request() {
    assert!(Brief { idea: String::new(), ..brief() }.validate().is_err());
    assert!(Brief { episodes: 0, ..brief() }.validate().is_err());
    assert!(Brief { min_seconds: 300, max_seconds: 120, ..brief() }.validate().is_err());
    assert!(Brief { aspect: "tall".into(), ..brief() }.validate().is_err());
    assert_eq!(brief().language(), "Thai");
}

#[test]
fn memory_is_checked_against_the_bible() -> Result<()> {
    let brief = brief();
    let bible = bible();
    let script: Script = serde_json::from_value(script_json())?;
    let good = json!({"story_so_far": "แมวหาย", "characters": [{"name": "แม่ลำดวน", "now": "ถือปลอกคอ"}], "props": [{"name": "ตะกร้า", "now": "ว่าง"}]});
    let bad = json!({"story_so_far": "แมวหาย", "characters": [{"name": "ส้ม", "now": "หาย"}]});
    let (_, replies) = brain(vec![bad, good]);
    let mut respond = |_: Value| Ok(replies.borrow_mut().pop().expect("no more replies"));
    let memory = write_memory(&brief, &bible, None, &script, &mut respond)?;
    assert_eq!(memory.through_episode, 1);
    assert_eq!(memory.props[0].now, "ว่าง");
    Ok(())
}

#[test]
fn the_story_edit_returns_notes_and_a_script_that_still_passes() -> Result<()> {
    let brief = brief();
    let bible = bible();
    let mut draft: Script = serde_json::from_value(script_json())?;
    draft.number = 1;
    let mut fixed = script_json();
    fixed["scenes"][0]["clips"][0]["hard_cut"] = json!(false);
    let reply = json!({"notes": [{"clip": "1.1", "problem": "เปิดช้า", "fix": "เปิดด้วยเสียง"}], "script": fixed});
    let (asked, replies) = brain(vec![reply]);
    let mut respond = |messages: Value| {
        asked.borrow_mut().push(messages);
        Ok(replies.borrow_mut().pop().expect("no more replies"))
    };
    let revision = revise_script(&brief, &bible, None, &draft, &mut respond)?;
    assert_eq!(revision.notes.len(), 1);
    assert!(revision.script.scenes[0].clips[0].hard_cut, "the episode still opens fresh");
    assert!(asked.borrow()[0][1]["content"].as_str().unwrap().contains("story editor"));
    Ok(())
}

#[test]
fn prompts_name_their_place_and_carry_no_written_thai() {
    let bible = bible();
    let script: Script = serde_json::from_value(script_json()).unwrap();
    let ids = vec!["1.3".to_owned()];
    let clip = |prompt: &str| vec![ClipPrompt { clip: "1.3".into(), prompt: prompt.into() }];
    let problems = check::prompts(&bible, &script, &ids, &clip("Insert of แม่ลำดวน's hand.")).join("\n");
    assert!(problems.contains("name the place \"ตลาดน้ำ\""), "{problems}");
    let problems =
        check::prompts(&bible, &script, &ids, &clip("At ตลาดน้ำ, แม่ลำดวน's phone shows \"งานไม่สำเร็จ\".")).join("\n");
    assert!(problems.contains("งานไม่สำเร็จ"), "{problems}");
    let problems = check::prompts(&bible, &script, &ids, &clip("[Shot 1] At ตลาดน้ำ, แม่ลำดวน waits.")).join("\n");
    assert!(problems.contains("field labels"), "{problems}");
}

#[test]
fn every_person_and_prop_of_a_clip_is_named_as_written() {
    let bible = bible();
    let script: Script = serde_json::from_value(script_json()).unwrap();
    let ids = vec!["1.3".to_owned()];
    let prompt = vec![ClipPrompt { clip: "1.3".into(), prompt: "At ตลาดน้ำ, Lamduan's hand closes on the collar.".into() }];
    let problems = check::prompts(&bible, &script, &ids, &prompt).join("\n");
    assert!(problems.contains("name \"แม่ลำดวน\" exactly"), "{problems}");
}

#[test]
fn only_the_failing_clip_prompts_go_back() -> Result<()> {
    let brief = brief();
    let bible = bible();
    let script: Script = serde_json::from_value(script_json())?;
    let mut first = prompts_json();
    first["prompts"][1]["prompt"] = json!("Continuing at ตลาดน้ำ, Ton walks up: ต้น <d>ป้า ผมเจอนี่ที่ท่าน้ำ</d>");
    let second = json!({"prompts": [prompts_json()["prompts"][1].clone()]});
    let (asked, replies) = brain(vec![first, second]);
    let mut respond = |messages: Value| {
        asked.borrow_mut().push(messages);
        Ok(replies.borrow_mut().pop().expect("no more replies"))
    };
    let prompts = write_prompts(&brief, &bible, &script, &mut respond)?;
    assert_eq!(prompts.iter().map(|p| p.clip.as_str()).collect::<Vec<_>>(), ["1.1", "1.2", "1.3"]);
    assert!(prompts[1].prompt.contains("แม่ลำดวน keeps her mouth closed"));
    let asked = asked.borrow();
    let retry = asked[1][1]["content"].as_str().unwrap();
    assert!(retry.contains("renderer prompts for clips 1.2\n") || retry.contains("clips 1.2\n"), "only 1.2 goes back");
    assert!(retry.contains("name \"แม่ลำดวน\" exactly"), "{retry}");
    Ok(())
}

#[test]
fn every_template_reads_in_thai() {
    for template in templates::all() {
        let thai = templates::thai(&template.id).unwrap_or_else(|| panic!("{} has no Thai text", template.id));
        assert_eq!(thai.moments.len(), template.moments.len(), "{}", template.id);
        for text in [&thai.idea, &thai.genre, &thai.tone, &thai.look, &thai.engine].into_iter().chain(&thai.moments) {
            assert!(text.chars().any(|c| ('ก'..='๙').contains(&c)), "{}: {text}", template.id);
        }
    }
}

#[test]
fn the_built_in_templates_are_all_valid() {
    let count = templates::check_built_in().unwrap();
    assert_eq!(count, templates::all().len(), "the list parses whole");
    assert_eq!(count, 217, "one template for each of OpenTV's 217");
    let sources: std::collections::HashSet<&str> = templates::all().iter().map(|t| t.source.as_str()).collect();
    assert_eq!(sources.len(), count, "no OpenTV template adapted twice");
    assert!(!templates::search("drama", "").is_empty() && templates::find("night-driver-ringing-phone").is_ok());
    // All the words when a template has them, else the closest ones; nothing for a word no story has.
    let cats = templates::search("", "แมว");
    assert!(cats.len() > 5 && templates::search("", "แมว zzzz").len() == cats.len());
    assert!(templates::search("", "แมว น่ารัก").len() <= cats.len() && templates::search("", "zzzz").is_empty());
}

#[test]
fn a_template_fills_the_order_and_reaches_the_brain() {
    let template = templates::Template {
        id: "night-rider-ghost-parcel".into(),
        source: "x".into(),
        category: "drama".into(),
        title_th: "พัสดุตีสาม".into(),
        title_en: "The 3 A.M. Parcel".into(),
        summary_th: "ไรเดอร์ส่งของให้คนตาย".into(),
        aspect: "vertical".into(),
        episodes: 4,
        min_minutes: 1.5,
        max_minutes: 2.5,
        goal: "Reels".into(),
        idea: "A rider delivers to the dead.".into(),
        genre: "ghost".into(),
        tone: "quiet".into(),
        look: "sodium light".into(),
        engine: "Open on the knock.".into(),
        moments: vec!["a".into(), "b".into(), "c".into(), "d".into()],
    };
    assert!(templates::problems(&template).is_empty(), "{:?}", templates::problems(&template));
    let mut brief = Brief { idea: String::new(), episodes: 0, min_seconds: 0, max_seconds: 0, ..brief() };
    brief.use_template(&template);
    assert_eq!((brief.episodes, brief.min_seconds, brief.max_seconds), (4, 90, 150));
    brief.validate().unwrap();
    assert!(text::bible_request(&brief).contains("A rider delivers to the dead."));
    assert!(text::script_request(&brief, &bible(), None, 1).contains("Open on the knock."));
}
