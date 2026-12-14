# INGODVDO episode plan (JSON)

INGODVDO adds a whole episode at once from this JSON (`import_episode` with the project's `series` id, or
**Import plan** in the app). Return the JSON alone in one code box, with no comments inside it.

```json
{
  "title": "Episode 1: The Lost Cat",
  "synopsis": "One or two sentences about the episode.",
  "scenes": [
    {
      "title": "Floating market, dawn",
      "shots": [
        {
          "title": "01 Hook: the empty basket",
          "prompt": "Close-up, 35 mm, shallow focus, cold dawn light ... Mae looks into the empty basket and whispers, Mae <d>...</d> Water lapping, distant boat engine.",
          "seconds": 5,
          "hard_cut": true
        },
        {
          "title": "02 She looks up",
          "prompt": "Continuing from the last frame ... slow push in ...",
          "seconds": 6,
          "hard_cut": false
        }
      ]
    }
  ]
}
```

| Field | Rule |
| --- | --- |
| `title` | Episode title, up to 160 characters. |
| `synopsis` | Optional, up to 4000 characters. |
| `scenes` | 1-40 scenes, each with a `title` and at least one shot; at most 100 shots in the episode. |
| `shots[].title` | Up to 160 characters. Start with the clip number so the order reads at a glance. |
| `shots[].prompt` | Up to 6000 characters, English, spoken lines as `Name <d>exact words</d>`. Name saved characters, places and props exactly as saved; leave out `<Picture N>` tags and file paths. |
| `shots[].seconds` | 3-15 for a normal clip (2 is the minimum). Over 15 makes a Long Take. |
| `shots[].hard_cut` | `true` starts a fresh picture (new place, time jump, new angle). `false` (default) opens on the last frame of the clip before it. The first clip of the episode is always fresh. |

A clip with a `<d>` line is voiced by its characters' Voice Masters with lip-sync (when lip-sync is on in
Settings). Every clip renders at the project's own shape and size.
