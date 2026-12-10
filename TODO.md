# TODO

Open work only.

- [ ] Quagmire's records and timeline onto `ouro-play` (it keeps its own `records.rs` and
      `timeline.rs`, which came first; S.C.Out and Harry use `ouro-play`)
- [ ] Gamepad mapping onto `Key` shared by the ports (now each port maps it)
- [ ] The pack library's screen (rule 8, `../ouro-packs/PLAN.md`): the index's packs for
      the game, mods and level packs apart; install with `ouro-pack`'s checks, updates,
      "no longer in the library"; the option to switch an installed mod on at once
- [ ] `ouro-pack`: extra files a port loads beyond its data pack's (in-between animation
      steps, frames facing left) in the catalogue, once a port loads them
- [ ] The system's file dialog as a second way in the browser (SDL3
      `SDL_ShowOpenFileDialog`; leaves full screen while open)
- [ ] A hook for a game's own conversion when adding a file: an original's fan
      file (Harry's custom worlds `Hwld`, data files `Hrdt`) goes through the
      game's extract code, with progress, and is kept as an Ouro dataset
      (decided 2026-11-19: only Harry needs it; Quagmire, Sammy and S.C.Out
      took no add-on files)
- [ ] Entries too long for their row (level names, settings): today the
      lists draw them in the smaller `Role::Small`, then cut them with "...".
      Either two-line rows (the row grows when its text needs it), or the
      chosen entry's text scrolls sideways while it is selected. Seen with
      Sammy's Star Trek font, where the smaller size has to be the bitmap
      scaled down (Ouro-Quagmire, 2026-11-27).
