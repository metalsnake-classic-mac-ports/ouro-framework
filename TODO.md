# TODO

Open work only.

- [ ] Quagmire's records and timeline onto `ouro-play` (it keeps its own `records.rs` and
      `timeline.rs`, which came first; S.C.Out and Harry use `ouro-play`)
- [ ] Quagmire's and Harry's installed packs onto `ouro_pack::store` and
      `get_packs::installed` (they keep their own code, which came first; Ouro Thriller uses the shared one)
- [ ] Gamepad mapping onto `Key` shared by the ports (now each port maps it)
- [ ] The pack library's screen: level packs in the game library (phase 4 of
      `../ouro-packs/PLAN.md`); Harry lists and installs its world packs (kind `levels`)
      on its own WORLDS page since 2026-12-20
- [ ] `ouro-pack`: extra files a port loads beyond its data pack's (in-between animation
      steps, frames facing left) in the catalogue, once a port loads them
- [ ] The system's file dialog as a second way in the browser (SDL3
      `SDL_ShowOpenFileDialog`; leaves full screen while open)
- [ ] Entries too long for their row (level names, settings): today the
      lists draw them in the smaller `Role::Small`, then cut them with "...".
      Either two-line rows (the row grows when its text needs it), or the
      chosen entry's text scrolls sideways while it is selected. Seen with
      Sammy's Star Trek font, where the smaller size has to be the bitmap
      scaled down (Ouro-Quagmire, 2026-11-27).
