---
version: 1
slug: "web"
primary_target: "web"
related_targets: []
---

# Surface brief — Nagoya web prototype

- **Scope:** standalone static prototype under `web/prototype/`: global
  navigation, homepage, beatmap browser, player profile, rankings, and a
  component gallery.
- **Mode:** Operate. The visitor comes to read standings, find beatmaps,
  inspect a player, and understand the component system; the world must
  never get in the way of the data.
- **Audience and job:** osu!stable and osu!lazer players checking the
  community site on desktop or phone. They scan dense competitive data,
  recognise players and beatmaps at a glance, and move between sections
  without hunting.
- **Constraints:** synthetic fixtures only, clearly labelled; no backend;
  Nagoya-real capabilities only; original artwork and emblems; no official
  osu! assets, fonts, pink, or interface imitation; preserve the existing
  API client, auth, models and routes untouched.
- **Chosen direction:** **Beat Sheet** — a community rhythm-club scorebook
  and gig-night programme printed on warm paper with limited riso inks,
  heavy rules, rubber-stamp grades, highlighter active states and original
  cut-paper cover art. It refuses both the generic SaaS card grid and the
  dark neon gamer dashboard.
- **Memorable moment:** a beat rail runs through the shell and page headers;
  the active section sits on a highlighter swipe, and the page's featured
  beatmap opens as a printed programme cover with difficulty beats and
  grades stamped beside it.
- **Unresolved decisions:** final production page migration and any backend
  integration wait for owner approval after the prototype review.

## Direction contract

THESIS: A rhythm-club scorebook and gig programme for a community server:
warm paper, limited riso inks, heavy rules and stamped grades, refusing
both the SaaS card grid and the dark neon gamer dashboard. OWN-WORLD:
warm cream stock, aubergine ink shell, highlighter lime for active state,
section inks (tangerine home, cobalt beatmaps, jade rankings, gold
players), Anybody display, Bricolage Grotesque UI, Spline Sans Mono data,
cut-paper SVG covers and non-initial player emblems. STORY: the visitor
sees who is winning, what is worth playing and where to go next, then
moves into a dense list without losing their place. FIRST VIEWPORT: a
compact ink shell with brand emblem and task nav; beneath it a prototype
strip and the front-page programme: a large featured beatmap cover and
title on the left, server pulse and top players on the right, and a
highlighter beat rail under the section title. FORM: grounded candidate 4
of 7, seed c1c0e1cb. FINISH: unreviewed and undocumented is unfinished;
this build ends with the finish review, the verdict, DESIGN.md, and every
shipping raster carrying its provenance.
