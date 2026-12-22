// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! What the brain is told at each step. Written for INGODVDO: MiniMax H3 clips of 3-15 s rendered
//! by Tela, pictures attached by name, spoken lines as `Name <d>words</d>`.

use super::{Bible, Brief, Memory, Script};
use serde_json::json;

pub(super) fn system(brief: &Brief) -> String {
    let language = brief.language();
    let mut text = format!(
        "You are the showrunner, head writer and director of a series made in INGODVDO, a desktop app that renders \
each clip with MiniMax H3 (3-{} seconds per clip) and joins the clips into episodes.\n\
\n\
Answer with one JSON object only: no comments, no text around it, no code fence needed.\n\
Write every note for the people making the film (titles, actions, purposes, states) in {language}. Write spoken \
lines in natural spoken {language}: rough, plain and concrete, reacting to what is on screen; no speeches, no clever \
or literary lines, no narrator explaining what we can see. Prompts for the renderer are in English, with spoken lines \
kept in {language} inside them.\n\
\n\
Craft you always apply:\n\
- Every scene changes something (who has the upper hand, what someone knows, what they want). A scene that changes \
nothing is cut.\n\
- Show, do not tell. Mix silent clips that show with clips that talk.\n\
- Real, restrained film acting: small eye and face movements, real pauses.\n\
- Cause and effect hold: nothing happens because the plot needs it; people act from what they want and know.\n\
- Respect what was settled earlier (injuries, clothes, who knows what, where things are).\n",
        brief.longest_clip()
    );
    if !brief.film_language.trim().is_empty() {
        text.push_str(&format!(
            "\nFilm language: the person turned on the film-language skill \"{}\". Choose the look, light, camera grammar, \
shot sizes, rhythm and joins by it wherever it speaks to them; the rules above and the app's clip limits still hold. \
The skill follows.\n\n<film-language>\n{}\n</film-language>\n",
            brief.film_language_name.trim(),
            brief.film_language.trim()
        ));
    }
    text
}

fn shape(aspect: &str) -> &'static str {
    match aspect {
        "wide" => "wide 16:9",
        "square" => "square 1:1",
        _ => "vertical 9:16 (faces and key action in the middle; keep the top 15% and the bottom 25% free for platform buttons and subtitles)",
    }
}

fn saved_list(brief: &Brief) -> String {
    if brief.saved.is_empty() {
        return "none yet".into();
    }
    brief.saved.iter().map(|s| format!("- {} ({})", s.name, s.kind)).collect::<Vec<_>>().join("\n")
}

fn length(brief: &Brief) -> String {
    let minutes = |s: u32| {
        if s.is_multiple_of(60) { format!("{}", s / 60) } else { format!("{:.1}", f64::from(s) / 60.0) }
    };
    format!(
        "{}–{} minutes ({}–{} seconds)",
        minutes(brief.min_seconds),
        minutes(brief.max_seconds),
        brief.min_seconds,
        brief.max_seconds
    )
}

/// The picked template, for the bible (whole) or later steps (how episodes are built and look).
fn template(brief: &Brief, whole: bool) -> String {
    let Some(t) = &brief.template else { return String::new() };
    let moments = t.moments.iter().map(|m| format!("- {m}")).collect::<Vec<_>>().join("\n");
    if whole {
        format!(
            "## Series template: {} ({})\nThe person started from this template. Their own goal, idea and source come first; \
the template fills what they leave open. Make the story your own: names, places and events are yours to invent.\n\
- Goal: {}\n- Premise to build on: {}\n- Genre: {}\n- Tone: {}\n- Look: {}\n- How each episode is built: {}\n\
- Moments the series should have:\n{moments}\n\n",
            t.title_en, t.category, t.goal, t.idea, t.genre, t.tone, t.look, t.engine
        )
    } else {
        format!(
            "## Series template: {}\n- How each episode is built: {}\n- Tone: {}\n- Moments the series should have (use the ones that fit this episode):\n{moments}\n\n",
            t.title_en, t.engine, t.tone
        )
    }
}

pub(super) fn bible_request(brief: &Brief) -> String {
    let mut text = String::from("# Step 1 · The series bible\n\n");
    text.push_str(&template(brief, true));
    for (title, value) in [("Goal", &brief.goal), ("Idea", &brief.idea)] {
        if !value.trim().is_empty() {
            text.push_str(&format!("## {title}\n{}\n\n", value.trim()));
        }
    }
    if !brief.source.trim().is_empty() {
        text.push_str(&format!(
            "## Source to adapt\nAdapt it faithfully: keep its people, events, order and ending; cut and compress for the screen, \
and split it into the episodes along its own turns. Invent only what the screen needs and the source leaves open.\n\n\
<source>\n{}\n</source>\n\n",
            brief.source.trim()
        ));
    }
    text.push_str(&format!(
        "## The order\n- {} episodes, each {} long.\n- Shape: {}.\n- Spoken language: {}.\n\n\
## Pictures already saved in the project\nUse these names exactly for the same people, places and things; never rename them.\n{}\n\n\
## How to build it\n\
- The series has one arc that rises episode by episode and pays off in the last one. Each episode is a complete \
small story with its own turn, and ends on a hook: an open question that makes people press the next episode.\n\
- Keep the cast and the places few and reused: every person, look, place and prop needs a picture, and the same \
pictures keep faces and rooms the same from clip to clip. Usually 2-6 people and 2-6 places.\n\
- Names are short, unique, written as people in the film would say them. A person's other look (a child self, a \
uniform, a disguise) is a `variant` with its own full name, e.g. \"<name> ชุดนักเรียน\"; only for looks that come back, \
never for a one-off stain or wound.\n\
- `picture_prompt` (English): a person as a character sheet, full body front, side and back on a plain light \
background, even light, the face clear, with the whole outfit named: top, trousers or skirt, shoes; a place as an empty establishing shot with no people, in the series look; \
a prop alone on plain light grey. Leave it empty only for a name already saved.\n\
- `look`: one colour palette, one kind of light and one motif for the whole series.\n\
- `voice`: how they sound (age, pitch, pace, accent or dialect) so a voice can be cast.\n\
- Everyone who speaks, even only as a voice on the phone, and everyone whose words move the story is in `characters`.\n\
- Tell the story with pictures, actions and spoken words only. The renderer cannot write readable text, so nothing \
the audience must know may rest on a phone screen, a message, a sign or a letter: plan a call, a line or a picture \
instead.\n\n\
## JSON to return\n{}\n",
        brief.episodes,
        length(brief),
        shape(&brief.aspect),
        brief.language(),
        saved_list(brief),
        serde_json::to_string_pretty(&json!({
            "title": "", "logline": "", "genre": "", "tone": "", "audience": "", "world": "", "look": "", "arc": "",
            "characters": [{"name": "", "role": "", "age": "", "gender": "", "look": "", "wardrobe": "", "voice": "",
                "personality": "", "want": "", "variants": [{"name": "", "change": "", "picture_prompt": ""}], "picture_prompt": ""}],
            "places": [{"name": "", "look": "", "layout": "fixed things that never move: doors, windows, furniture, where the light comes from",
                "variants": [{"name": "", "change": "", "picture_prompt": ""}], "picture_prompt": ""}],
            "props": [{"name": "", "look": "", "picture_prompt": ""}],
            "episodes": [{"number": 1, "title": "", "premise": "", "turn": "", "hook": ""}]
        }))
        .unwrap_or_default()
    ));
    text
}

/// How long clips run: shorter than the renderer allows when the PC's memory says so.
fn clip_length(brief: &Brief) -> String {
    match brief.longest_clip() {
        limit @ 13.. => format!("3-{limit} s (most clips 5-10 s, an insert or reaction 3 s)"),
        limit => format!("3-{limit} s: {limit} s is the most this PC renders in one clip (an insert or reaction 3 s; a longer moment becomes two clips that continue)"),
    }
}

fn menus(bible: &Bible) -> String {
    let names = bible.names();
    format!(
        "Characters and looks: {}\nPlaces: {}\nProps: {}",
        names.characters.join(" | "),
        names.places.join(" | "),
        if names.props.is_empty() { "none".into() } else { names.props.join(" | ") }
    )
}

pub(super) fn script_request(brief: &Brief, bible: &Bible, memory: Option<&Memory>, number: u16) -> String {
    let beat = |n: u16| bible.episodes.iter().find(|e| e.number == n);
    let memory = match memory {
        Some(m) => serde_json::to_string_pretty(m).unwrap_or_default(),
        None => "This is the first episode; nothing has happened yet.".into(),
    };
    let language = brief.language();
    format!(
        "# Step 2 · Script and clips for episode {number}\n\n\
## Series bible\n{}\n\n\
## What happened before (memory)\n{memory}\n\n\
## This episode\n{}\n\n## Next episode (set it up, do not play it)\n{}\n\n\
{}## Names you may use, exactly as written\n{}\n\
Any other person may only appear unnamed and undescribed in passing (a crowd, a passer-by).\n\n\
## Length\nThe clips must add up to {} ({}–{} s). Budget the scenes first, then fill them with clips.\n\n\
## Rules for clips\n\
- One clip is one moment on screen: one main action and one camera move, {}. More than that in one clip makes faces and bodies melt.\n\
- The first clip is the hook: a picture and sound that stop a thumb within the first seconds. A new turn or \
reveal at least every 20-30 s. The last clip lands the episode's hook and holds on a face or a detail.\n\
- `hard_cut: true` for a new place, a jump in time or a deliberately new angle; otherwise the clip opens on the \
last frame of the clip before it, so write it as what happens next from that frame.\n\
- `shot`: size, angle and lens feel (medium, close-up and over-the-shoulder read best on a phone). `camera`: the \
one move (slow push in, handheld follow, locked off, pan...). `end_state`: where each person stands, what they hold \
and which way they face when the clip ends.\n\
- `characters`: each person in the picture once, by the look they have now. `props`: the listed props that show.\n\
- Lines: at most one or two short sentences per clip; a line must be said with at least one second to spare \
(about 10 Thai letters a second). Nobody talks in a very wide shot, from behind or in chaotic motion: use \
`off_screen` there or let it play silent. The speaker on screen is written exactly as in that clip's `characters`; \
others in the picture keep their mouths closed and react. Mark phone, door and inner voices `off_screen`.\n\
- `sound`: real ambience and effects. No music unless the goal asks for it.\n\
- Write `title`, `action`, `end_state`, `purpose` and every other note in {language}, and write people, places and \
props by their exact names from the list, never translated or in Latin letters.\n\
- The episode ends on its hook: after the hook's line or picture, at most one short clip that holds on it.\n\
- A scene is one place. When people go through a door into another place, that is a new scene with its own place.\n\
- Props stay where they were left. A prop changes hands or place only in a clip that shows it, and `end_state` says \
who holds each prop that showed.\n\
- Nothing the audience must know is written text (screens, messages, signs, letters): the renderer cannot write \
readable text. Say it in a line instead; a phone call is an `off_screen` line of a listed character.\n\
- Never repeat a beat. Every clip shows something the audience did not have yet.\n\
- Keep it moving: the first two seconds already show action, a line or a striking sound (never a plain arrival), and \
no stretch longer than about 15 s goes by without a line, a sound that matters or a new piece of information.\n\
- Lines agree with the action in the same clip, and each person speaks as they would to that listener: the right \
words for self and other for their age and closeness, and polite particles that match the speaker's gender.\n\n\
## JSON to return\n{}\n",
        serde_json::to_string_pretty(bible).unwrap_or_default(),
        beat(number).map(|b| serde_json::to_string_pretty(b).unwrap_or_default()).unwrap_or_default(),
        beat(number + 1).map_or_else(|| "This is the last episode: pay the series off.".into(), |b| serde_json::to_string_pretty(b).unwrap_or_default()),
        template(brief, false),
        menus(bible),
        length(brief),
        brief.min_seconds,
        brief.max_seconds,
        clip_length(brief),
        serde_json::to_string_pretty(&json!({
            "number": number, "title": "", "synopsis": "", "cliffhanger": "",
            "scenes": [{"title": "", "place": "", "time": "", "purpose": "",
                "clips": [{"title": "", "beat": "hook|dialogue|action|insert|reveal|payoff", "seconds": brief.longest_clip().min(6), "hard_cut": true,
                    "characters": [""], "props": [], "shot": "", "camera": "", "action": "",
                    "lines": [{"speaker": "", "delivery": "", "text": "", "off_screen": false}],
                    "sound": "", "end_state": ""}]}]
        }))
        .unwrap_or_default()
    )
}

pub(super) fn revise_request(brief: &Brief, bible: &Bible, memory: Option<&Memory>, draft: &Script) -> String {
    let beat = bible.episodes.iter().find(|e| e.number == draft.number);
    format!(
        "# Step 2b · Story edit of episode {}\n\n\
You are now the story editor. The draft below passed the format checks; read it as the audience will see it, clip \
by clip, and fix what is wrong in story and craft. Keep what works; do not rewrite for taste.\n\n\
## Series bible\n{}\n\n## What happened before (memory)\n{}\n\n## What this episode must deliver\n{}\n\n{}\
## Names you may use, exactly as written\n{}\n\n## Length\n{} ({}–{} s) in total.\n\n\
## The draft\n{}\n\n\
## Go through these in order\n\
1. Logic and continuity: follow every person and prop from clip to clip. Where is each one, who holds it, which \
way they face? Something carried away cannot be back in a hand without a clip that shows how. People know only what \
they have seen or been told on screen.\n\
2. Places: every clip happens where its scene says. A clip that happens elsewhere moves to a scene of that place.\n\
3. Repeats: two clips with the same beat become one, and the time goes to something new.\n\
4. Pace: the opening seconds grab; a turn or reveal every 20-30 s; no stretch over about 15 s without a line, a sound \
that matters or new information; the end lands the hook and holds.\n\
5. Written text: nothing the audience must know may sit on a screen, a message, a sign or a letter. Turn it into a \
line or a picture.\n\
6. The episode delivers its premise, turn and hook from the bible and sets up the next episode.\n\
7. Notes are in {} and use the exact names from the list. The end lands on the hook and holds there, with no long \
exit after it.\n\
8. Spoken lines in {}: rough, plain, concrete and reacting to what is on screen; the right words for self and the \
other for this pair's age and closeness; particles that fit the speaker's gender; no line explains what we already \
see; each line agrees with the action of its clip. All clip rules of the draft still hold (lengths, one action and \
one move per clip, time to say each line, speakers on screen listed in the clip).\n\n\
## JSON to return\n\
{{\"notes\": [{{\"clip\": \"1.3\", \"problem\": \"...\", \"fix\": \"...\"}}], \"script\": {{the whole fixed script, the same shape as the draft}}}}\n\
Write the notes in {}. With no problems, return no notes and the draft as it is.\n",
        draft.number,
        serde_json::to_string_pretty(bible).unwrap_or_default(),
        memory.map_or_else(|| "This is the first episode; nothing has happened yet.".into(), |m| serde_json::to_string_pretty(m).unwrap_or_default()),
        beat.map(|b| serde_json::to_string_pretty(b).unwrap_or_default()).unwrap_or_default(),
        template(brief, false),
        menus(bible),
        length(brief),
        brief.min_seconds,
        brief.max_seconds,
        serde_json::to_string_pretty(draft).unwrap_or_default(),
        brief.language(),
        brief.language(),
        brief.language(),
    )
}

/// The camera part of the installed prompt guide. The rest is left out: it teaches the renderer's
/// long form (field labels, shot tags, keyframes), which the checks here refuse, and it filled more
/// than half of the request, too much for a small local model.
fn camera_moves(guide: &str) -> &str {
    let Some((_, part)) = guide.split_once("Camera Motion") else { return "" };
    let part = part.split_once('\n').map_or("", |(_, rest)| rest);
    part.split("\n#").next().unwrap_or_default().trim()
}

pub(super) fn prompt_request(
    brief: &Brief,
    bible: &Bible,
    script: &Script,
    ids: &[String],
    previous: Option<&str>,
) -> String {
    let clips: Vec<_> = script
        .clips()
        .filter(|(id, _, _)| ids.contains(id))
        .map(|(id, scene, clip)| json!({"clip": id, "scene": {"title": scene.title, "place": scene.place, "time": scene.time}, "detail": clip}))
        .collect();
    let people: Vec<_> = bible
        .characters
        .iter()
        .map(|c| json!({"name": c.name, "age": c.age, "voice": c.voice, "looks": c.variants.iter().map(|v| &v.name).collect::<Vec<_>>()}))
        .collect();
    let guide = match camera_moves(&brief.h3_guide) {
        "" => String::new(),
        moves => format!("\n## Camera moves the renderer knows (from the installed MiniMax H3 prompt guide)\n{moves}\n"),
    };
    format!(
        "# Step 3 · Renderer prompts for clips {}\n\n\
## Series look\n{}\nShape: {}.\n\n## People\n{}\n\n## The clips\n{}\n\n## The prompt before these clips\n{}\n\n\
## How to write each prompt (English)\n\
- Open with the shot, the lens feel and the light (e.g. \"Medium close-up, 50 mm, shallow focus, cold window light\"), \
then the one camera move, then the action and the small acting beats, then the sound.\n\
- A clip that continues starts \"Continuing from the last frame,\" and keeps positions, hands, gaze and light from \
the clip before.\n\
- Name people, looks, places and props exactly as in the clip details: the app attaches the picture of every name it \
finds, so faces, clothes and rooms come from the pictures. Do not describe faces or clothes that a picture already \
shows, and never name anyone who is not in this clip.\n\
- Every spoken line, word for word in {}, as: how it is said, then `Name <d>words</d>`, e.g. \
`she answers low and flat in natural Thai: <name> <d>...</d>`. Off-screen voices: `Name (off-screen) <d>...</d>`. \
One `<d>` per line, none extra. Others in the picture keep their mouths closed.\n\
- Name the clip's place exactly once, as written in the scene (\"at <place>\"): that attaches the room's picture. \
Name no other place.\n\
- Outside the spoken lines and the names, write only English. Never ask for readable words on screens, signs or \
labels: the renderer cannot write them.\n\
- One plain paragraph per prompt, no field labels and no [Shot] tags. Do not restate the frame shape or the safe-zone \
numbers; just keep faces and the key action in the middle.\n\
- Real ambience and sound effects; no music unless the clip's sound asks for it. No <Picture N> tags, no file names.\n\
- Usually 60-160 words per prompt.\n{guide}\n\
## JSON to return\n{{\"prompts\": [{{\"clip\": \"{}\", \"prompt\": \"...\"}}]}} with one entry per clip, in the order given.\n",
        ids.join(", "),
        bible.look,
        shape(&brief.aspect),
        serde_json::to_string_pretty(&people).unwrap_or_default(),
        serde_json::to_string_pretty(&clips).unwrap_or_default(),
        previous.unwrap_or("none: these are the first clips of the episode"),
        brief.language(),
        ids.first().map(String::as_str).unwrap_or("1.1"),
    )
}

pub(super) fn memory_request(brief: &Brief, bible: &Bible, memory: Option<&Memory>, script: &Script) -> String {
    format!(
        "# Step 4 · Series memory after episode {}\n\n\
## Names\n{}\n\n## Memory before this episode\n{}\n\n## The episode as written\n{}\n\n\
## What to return\nThe memory the next episode's writer needs, in {}. Fold the old memory and this episode together:\n\
- `story_so_far`: the whole story to now in a few short paragraphs, the latest episode in the most detail.\n\
- `characters`: everyone who has appeared, by their main name: where they are, what they wear and hold, injuries, \
what they know and do not know, what they want now and how they feel about the others.\n\
- `props`: where each prop is and who has it, its state.\n\
- `open_threads`: questions, promises, threats and lies still open.\n\
- `settled`: what is done and must not be undone (deaths, reveals, broken things).\n\n\
## JSON to return\n{}\n",
        script.number,
        menus(bible),
        memory.map_or_else(|| "none".into(), |m| serde_json::to_string_pretty(m).unwrap_or_default()),
        serde_json::to_string_pretty(script).unwrap_or_default(),
        brief.language(),
        serde_json::to_string_pretty(&json!({
            "story_so_far": "", "characters": [{"name": "", "now": ""}], "props": [{"name": "", "now": ""}],
            "open_threads": [""], "settled": [""]
        }))
        .unwrap_or_default()
    )
}

#[cfg(test)]
mod tests {
    use super::camera_moves;

    #[test]
    fn only_the_camera_part_of_the_guide_is_sent() {
        let guide = "# Guide\n### 4.2 Shots\nUse [Shot 1].\n### 4.3 Camera Motion: type\n\nPush In\n\n### 4.4 Speakers\n<d>[English]</d>";
        assert_eq!(camera_moves(guide), "Push In");
        assert_eq!(camera_moves("a guide without that part"), "");
        assert_eq!(camera_moves(""), "");
    }
}
