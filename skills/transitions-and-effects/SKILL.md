---
name: cut-transitions-and-effects
description: Apply GPU WGSL effects, color grading wheels/curves/LUTs, multi-masks, adjustment layers, and 20 transitions in CUT timelines and TSX TransitionSeries.
---

# CUT Transitions, Effects & Color Grading Skill

## 1. Timeline WGSL Effect Stack (39 Built-in Effects)
- Add/edit/reorder effects via `apply_effect`, `update_effect_params`, `set_effect_mix`, `set_effect_enabled`, `reorder_effects`, `remove_effect`.
- Save and reuse effect stacks via `save_effect_preset`, `apply_effect_preset`, `copy_effects`, `paste_effects`.
- Apply clip-wide looks across underlying tracks using `add_adjustment_clip`.
- Restrict effects to regions with `add_mask` (bezier paths, feather, expand, invert, opacity, `add`/`subtract`/`intersect` boolean modes, keyframed via `set_mask_keyframe`).

## 2. Linear-Light Color Pipeline & Scopes
- Input camera log transforms (`set_clip_input_transform`): `s_log3`, `v_log`, `log_c3`, `c_log`, `rec709`, `srgb`, `rec2020`, `display_p3`, `hlg`, `pq`.
- Full grading (`set_color_grade`): 4-way lift/gamma/gain/offset wheels, RGB/luma/hue-vs-sat/hue-vs-hue curves, HSL secondary qualifier, `.cube` 1D/3D LUTs, and Reinhard/ACES/Hable tone mapping.
- Inspect objective color telemetry with `get_scopes` (returns PNGs + stats for `waveform`, `vectorscope`, `histogram`, `rgb_parade`).

## 3. Timeline Transitions & Composition `TransitionSeries`
- Timeline transitions (`configure_transition`, `remove_transition`, `set_track_default_transition`): 20 built-in transitions (`fade`, `dissolve`, `dip_to_color`, `wipe_linear`, `wipe_radial`, `wipe_clock`, `wipe_iris`, `wipe_barn`, `slide`, `push`, `zoom`, `spin`, `cube`, `page_peel`, `glitch`, `flash`, `whip_pan`, `blur`, `shape_reveal`) with `start`/`center`/`end` alignment and handle validation.
- Inside TSX compositions (`"cut/transitions"`):
  Use `<TransitionSeries>`, `<TransitionSeries.Sequence>`, and `<TransitionSeries.Transition presentation={slide({ direction: "from-right" })} timing={springTiming({ durationInFrames: 15 })} />`.
