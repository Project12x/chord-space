//! The control panel.

use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};
use chord_math::{roughness, space, theory};

use crate::audio::{Play, PlayQueue};
use crate::path::ProgressionState;
use crate::rough::{IN_WELL, MAX_VOICES, Picked, RoughState, TimbreKind};
use crate::state::{ColourBy, Mode, Points, UiHover, ViewState, sounding_pitches};

/// Plain-language name of a basis coordinate.
fn direction_name(coordinate: usize) -> String {
    if coordinate == 0 { "transposition".to_string() } else { format!("quality {coordinate}") }
}

/// What the picture leaves out, so a projection is never mistaken for the
/// whole space.
fn flattened_note(view: &ViewState) -> String {
    let n = view.n;
    match n {
        2 if view.folded => "2 voices: a flat strip. The two orange ends are the same edge, \
             joined with a flip (a Mobius strip). Distances are true within the strip; a move \
             across an orange edge re-enters at the other one."
            .to_string(),
        2 => "2 voices: nothing is flattened.".to_string(),
        3 if view.folded => "3 voices: nothing is flattened. Up is transposition (all voices \
             moving together). The top and bottom triangles are the same face, joined with a \
             one-third turn: a path leaving one re-enters at the other."
            .to_string(),
        3 => "3 voices: nothing is flattened. Up is transposition (all voices moving together)."
            .to_string(),
        _ => {
            let hidden: Vec<String> =
                space::draw_order(n)[3..].iter().map(|&c| direction_name(c)).collect();
            format!(
                "{n} voices: showing 3 of {n} directions. Hidden until you rotate them in: {}.{}",
                hidden.join(", "),
                if view.folded {
                    " The two transposition ends of the shape are the same face; a path \
                     leaving one re-enters at the other."
                } else {
                    ""
                }
            )
        }
    }
}

pub fn panel(
    mut contexts: EguiContexts,
    mut view: ResMut<ViewState>,
    mut progression: ResMut<ProgressionState>,
    mut rough: ResMut<RoughState>,
    points: Res<Points>,
    mut queue: ResMut<PlayQueue>,
    mut hover: ResMut<UiHover>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    // Roughness mode's panel is long: let it scroll instead of running off
    // the bottom of the window.
    let room = (ctx.content_rect().height() - 70.0).max(200.0);
    let mut window = egui::Window::new("Chord Space")
        .anchor(egui::Align2::RIGHT_TOP, [-12.0, 12.0])
        .default_width(300.0)
        .resizable(false);
    // Only where it is needed: a scrolling window keeps spare height, which
    // would leave the short Chords panel with an empty tail.
    if view.mode == Mode::Roughness {
        window = window.default_height(room).max_height(room).vscroll(true);
    }
    window.show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;

            ui.horizontal(|ui| {
                ui.label("Mode");
                for (label, mode) in [("Chords", Mode::Chords), ("Roughness", Mode::Roughness)] {
                    if ui.selectable_label(view.mode == mode, label).clicked() {
                        view.mode = mode;
                    }
                }
            });
            if view.mode == Mode::Roughness {
                rough_controls(ui, &mut view, &mut rough, &mut queue);
                return;
            }

            ui.horizontal(|ui| {
                ui.label("Voices");
                for n in 2..=6 {
                    if ui.selectable_label(view.n == n, n.to_string()).clicked() {
                        view.set_voices(n);
                    }
                }
            });

            ui.horizontal(|ui| {
                ui.label("View");
                for (label, folded) in [("Raw", false), ("Folded", true)] {
                    if ui.selectable_label(view.folded == folded, label).clicked()
                        && view.folded != folded
                    {
                        view.folded = folded;
                        view.needs_reframe = true;
                    }
                }
            });

            ui.horizontal(|ui| {
                ui.label("Colour by");
                for (label, mode) in
                    [("chord type", ColourBy::Type), ("transposition", ColourBy::Transposition)]
                {
                    if ui.selectable_label(view.colour_by == mode, label).clicked() {
                        view.colour_by = mode;
                        view.needs_restyle = true;
                    }
                }
            });

            if view.n >= 4 {
                ui.horizontal(|ui| {
                    ui.label("Transposition slice");
                    let mut all = view.slice.is_none();
                    if ui.checkbox(&mut all, "all").changed() {
                        view.slice = if all { None } else { Some(0) };
                        view.needs_restyle = true;
                    }
                });
                if let Some(mut slice) = view.slice {
                    if ui.add(egui::Slider::new(&mut slice, 0..=11)).changed() {
                        view.slice = Some(slice);
                        view.needs_restyle = true;
                    }
                }

                ui.separator();
                ui.label("Rotate hidden directions in");
                let order = space::draw_order(view.n);
                let mut changed = false;
                for index in 0..view.angles.len() {
                    let hidden = direction_name(order[3 + index / 3]);
                    let drawn = ["x", "y", "z"][index % 3];
                    let mut degrees = view.angles[index].to_degrees();
                    ui.horizontal(|ui| {
                        if ui
                            .add(egui::Slider::new(&mut degrees, 0.0..=360.0).suffix("°"))
                            .changed()
                        {
                            // egui clamps the shown value; only take it when moved.
                            view.angles[index] = degrees.to_radians();
                            changed = true;
                        }
                        ui.label(format!("{hidden} into {drawn}"));
                    });
                }
                if changed {
                    view.needs_reproject = true;
                }
                ui.horizontal(|ui| {
                    ui.checkbox(&mut view.tumble, "Tumble");
                    if ui.button("Reset").clicked() {
                        view.angles.iter_mut().for_each(|a| *a = 0.0);
                        view.tumble = false;
                        view.needs_reproject = true;
                    }
                });
            }

            ui.label(egui::RichText::new(flattened_note(&view)).small().weak());
            let range = space::raw_range(view.n);
            if !view.folded && range.sorted_only {
                ui.label(
                    egui::RichText::new(
                        "Raw view shows low-to-high voicings only at this voice count.",
                    )
                    .small()
                    .weak(),
                );
            }

            ui.separator();
            match view.selected.and_then(|i| points.data.get(i)) {
                Some(data) => {
                    let sounding = sounding_pitches(&data.pitches, view.folded);
                    let notes: Vec<&str> =
                        sounding.iter().map(|p| theory::note_name(p.round() as i32)).collect();
                    ui.label(egui::RichText::new(theory::name_chord(&data.pitches)).strong());
                    ui.label(notes.join("  "));
                    if ui.button("Play again").clicked() {
                        queue.0.push(Play::plain(sounding, 1.4));
                    }
                }
                None => {
                    ui.label(egui::RichText::new("Click a point to hear it.").weak());
                }
            }

            ui.separator();
            ui.label("Progression");
            let edited = ui
                .add(
                    egui::TextEdit::singleline(&mut view.progression_text)
                        .hint_text("Dm7 G7 Cmaj7  or  [C E G] [C F A]")
                        .desired_width(f32::INFINITY),
                )
                .changed();
            if edited {
                progression.apply(&view.progression_text, view.n);
            }
            for error in &progression.errors {
                ui.colored_label(egui::Color32::from_rgb(240, 120, 90), error);
            }
            if let Some(message) = &progression.message {
                ui.colored_label(egui::Color32::from_rgb(240, 120, 90), message);
            }
            let placed = &progression.placed;
            if !placed.voicings.is_empty() && progression.n == view.n {
                let names: Vec<String> = placed
                    .voicings
                    .iter()
                    .map(|v| {
                        let pitches: Vec<i32> = v.iter().map(|p| p.round() as i32).collect();
                        theory::name_chord(&pitches)
                    })
                    .collect();
                ui.label(egui::RichText::new(names.join("  >  ")).small());
                if !placed.distances.is_empty() {
                    let steps: Vec<String> =
                        placed.distances.iter().map(|d| format!("{d:.0}")).collect();
                    let total: f64 = placed.distances.iter().sum();
                    ui.label(format!(
                        "Voice movement: {}  (total {total:.0} semitones)",
                        steps.join(" + ")
                    ));
                }
                let playing = progression.playing.is_some();
                if ui.button(if playing { "Stop" } else { "Play" }).clicked() {
                    if playing {
                        progression.playing = None;
                    } else {
                        progression.start(&mut queue);
                    }
                }
            }

            ui.separator();
            ui.label(
                egui::RichText::new("Drag to orbit, right-drag to pan, scroll to zoom.")
                    .small()
                    .weak(),
            );
        });

    if view.mode == Mode::Roughness {
        egui::Window::new("Scale from stacked chords")
            .anchor(egui::Align2::LEFT_BOTTOM, [12.0, -12.0])
            .resizable(false)
            .show(ctx, |ui| scale_strip(ui, &mut view, &mut rough, &mut queue));
    }

    hover.0 = ctx.is_pointer_over_egui() || ctx.egui_wants_pointer_input();
    Ok(())
}

/// The panel in Roughness mode.
fn rough_controls(
    ui: &mut egui::Ui,
    view: &mut ViewState,
    rough: &mut RoughState,
    queue: &mut PlayQueue,
) {
    ui.horizontal(|ui| {
        ui.label("Voices");
        for n in 2..=MAX_VOICES {
            if ui.selectable_label(view.n == n, n.to_string()).clicked() {
                view.set_voices(n);
                rough.notice = None;
            }
        }
    });
    if let Some(notice) = &rough.notice {
        ui.label(egui::RichText::new(notice).small());
    }

    ui.horizontal(|ui| {
        ui.label("Measure");
        for (label, blend) in [("roughness", 0.0), ("mix", 0.5), ("harmonicity", 1.0)] {
            if ui.selectable_label(rough.blend == blend, label).clicked() && rough.blend != blend {
                rough.blend = blend;
                rough.blend_slider = blend;
                rough.remix = true;
            }
        }
    });
    // Mixing again is quick but finding the wells is not, so the slider
    // moves freely and its value is taken up when it is let go.
    let response = ui.add(egui::Slider::new(&mut rough.blend_slider, 0.0..=1.0).text("blend"));
    let let_go = response.drag_stopped() || (response.changed() && !response.dragged());
    if let_go && rough.blend != rough.blend_slider {
        rough.blend = rough.blend_slider;
        rough.remix = true;
    }

    ui.horizontal(|ui| {
        ui.label("Timbre");
        for (label, kind) in [
            ("harmonic", TimbreKind::Harmonic),
            ("odd only", TimbreKind::Odd),
            ("stretched", TimbreKind::Stretched),
        ] {
            if ui.selectable_label(rough.kind == kind, label).clicked() && rough.kind != kind {
                rough.kind = kind;
                rough.dirty = true;
            }
        }
    });
    // Recomputing the field takes a noticeable moment at 3 and 4 voices, so
    // a dragged slider applies when it is let go, not on every frame of the
    // drag. Typing a value or clicking the track applies at once.
    let settled = |response: &egui::Response| {
        response.drag_stopped() || (response.changed() && !response.dragged())
    };
    let response = ui.add(egui::Slider::new(&mut rough.partials, 1..=12).text("overtones"));
    if settled(&response) {
        rough.dirty = true;
    }
    let response = ui.add(egui::Slider::new(&mut rough.rolloff, 0.5..=1.0).text("roll-off"));
    if settled(&response) {
        rough.dirty = true;
    }
    if rough.kind == TimbreKind::Stretched {
        let response =
            ui.add(egui::Slider::new(&mut rough.octave, 1.9..=2.2).text("octave size"));
        if settled(&response) {
            rough.dirty = true;
        }
    }
    if view.n == 4 {
        let mut level = rough.level;
        if ui.add(egui::Slider::new(&mut level, 0.0..=1.0).text("level")).changed() {
            rough.level = level;
            rough.restyle = true;
        }
        ui.label(
            egui::RichText::new(
                "Level is the share of points drawn, lowest first. Colour runs from the \
                 lowest drawn (blue) to the highest drawn (yellow).",
            )
            .small()
            .weak(),
        );
    } else {
        ui.label(
            egui::RichText::new("Height and colour are the measure: blue is low, yellow high.")
                .small()
                .weak(),
        );
    }

    if ui.checkbox(&mut rough.hide_doublings, "Hide doublings (unison, octave)").changed() {
        rough.restyle = true;
        rough.remark = true;
        if let Some(Picked::Well(i)) = rough.selected {
            if rough.wells.get(i).is_some_and(|w| w.doubling) {
                rough.selected = None;
            }
        }
    }

    ui.separator();
    rough_selection(ui, rough, queue);

    ui.separator();
    ui.label("Wells, lowest first");
    let shown = rough.shown_wells();
    if shown.is_empty() {
        ui.label(egui::RichText::new("No wells for this timbre.").weak());
    }
    for &index in shown.iter().take(8) {
        let well = &rough.wells[index];
        let label = format!("{}   {:.0}%", well_ratios(well), rough.share(well.value) * 100.0);
        let selected = rough.selected == Some(Picked::Well(index));
        if ui.selectable_label(selected, label).clicked() {
            rough.selected = Some(Picked::Well(index));
            let play = rough.play(rough.pitches_of(Picked::Well(index)), 1.8);
            queue.0.push(play);
        }
    }
    if shown.len() > 8 {
        ui.label(
            egui::RichText::new(format!("{} more are marked in the view.", shown.len() - 8))
                .small()
                .weak(),
        );
    }

    if !rough.named.is_empty() {
        ui.separator();
        ui.label("Named chords (white rings)");
        ui.label(
            egui::RichText::new(
                "R: roughness, low is smooth. H: harmonicity, high is harmonic. Each is a \
                 percentage of its own range in this region.",
            )
            .small()
            .weak(),
        );
        for index in 0..rough.named.len() {
            let dot = &rough.named[index];
            let place = match dot.to_well {
                Some(d) if d <= IN_WELL => "in a well".to_string(),
                Some(d) => format!("{d:.2} st from a well"),
                None => "no wells".to_string(),
            };
            let label = format!(
                "{}   R {:.0}  H {:.0}   {place}",
                dot.name,
                dot.rough_share * 100.0,
                dot.harm_share * 100.0
            );
            let selected = rough.selected == Some(Picked::Named(index));
            if ui.selectable_label(selected, label).clicked() {
                rough.selected = Some(Picked::Named(index));
                let play = rough.play(rough.pitches_of(Picked::Named(index)), 1.8);
                queue.0.push(play);
            }
        }
    }

    ui.separator();
    ui.label(
        egui::RichText::new(
            "Roughness is the beating between overtones (Sethares' formula); it favours wide \
             spacing. Harmonicity is how strongly the overtones point at one fundamental \
             (Harrison and Pearce's method, applied to the timbre chosen here); it ignores \
             register and scores a chord and its mirror image alike, so major equals minor. \
             Both are models of hearing, not rankings of chords. The mix between them is this program's own: each is \
             rescaled to its own range first, and another rescaling would move the wells. One \
             voice is held at middle C; the axes are the other voices, in semitones above it.",
        )
        .small()
        .weak(),
    );
    ui.label(
        egui::RichText::new("Drag to orbit, right-drag to pan, scroll to zoom.").small().weak(),
    );
}

/// A well's intervals above the held voice as nearest-ratio labels. A "~"
/// marks any that is more than 5 cents from the ratio named.
fn well_ratios(well: &roughness::Well) -> String {
    well.semis
        .iter()
        .map(|s| {
            let (p, q, offset) = roughness::nearest_ratio(*s);
            if offset.abs() > 0.05 { format!("~{p}:{q}") } else { format!("{p}:{q}") }
        })
        .collect::<Vec<_>>()
        .join("  ")
}

/// Both measures for one chord, each as a share of its own range.
fn both_measures(ui: &mut egui::Ui, (rough_share, harm_share): (f32, f32)) {
    ui.label(format!(
        "Roughness {:.0}% (low is smooth), harmonicity {:.0}% (high is harmonic)",
        rough_share * 100.0,
        harm_share * 100.0
    ));
}

/// Details of the selected well or chord.
fn rough_selection(ui: &mut egui::Ui, rough: &RoughState, queue: &mut PlayQueue) {
    let Some(picked) = rough.selected else {
        ui.label(egui::RichText::new("Click a well (pink), a ring or a chord to hear it.").weak());
        return;
    };
    match picked {
        Picked::Well(index) => {
            let Some(well) = rough.wells.get(index) else { return };
            ui.label(egui::RichText::new("Well").strong());
            for semis in &well.semis {
                let (p, q, offset) = roughness::nearest_ratio(*semis);
                ui.label(format!(
                    "{semis:.2} semitones above C: {p}:{q} {:+.0} cents",
                    offset * 100.0
                ));
            }
            both_measures(ui, rough.shares(&well.semis));
            if let Some((chord, moved)) = rough.nearest_chord(well) {
                ui.label(format!(
                    "Nearest piano chord: {}, {moved:.2} semitones of movement away",
                    theory::name_chord(&rough.chords[chord].pitches)
                ));
            }
        }
        Picked::Named(index) => {
            let Some(dot) = rough.named.get(index) else { return };
            ui.label(egui::RichText::new(dot.name).strong());
            for semis in &dot.semis {
                ui.label(format!("{semis:.2} semitones above C"));
            }
            both_measures(ui, (dot.rough_share, dot.harm_share));
            match dot.to_well {
                Some(d) if d <= IN_WELL => ui.label("It sits in a well."),
                Some(d) => ui.label(format!(
                    "The nearest well is {d:.2} semitones of voice movement away."
                )),
                None => ui.label("This timbre has no wells."),
            };
        }
        Picked::Chord(index) => {
            let Some(chord) = rough.chords.get(index) else { return };
            let notes: Vec<&str> = chord.pitches.iter().map(|p| theory::note_name(*p)).collect();
            ui.label(egui::RichText::new(theory::name_chord(&chord.pitches)).strong());
            ui.label(notes.join("  "));
            both_measures(ui, (chord.rough_share, chord.harm_share));
        }
    }
    if ui.button("Play again").clicked() {
        queue.0.push(rough.play(rough.pitches_of(picked), 1.8));
    }
}

/// The scale strip: chords in, probe curve and its dips out.
fn scale_strip(
    ui: &mut egui::Ui,
    view: &mut ViewState,
    rough: &mut RoughState,
    queue: &mut PlayQueue,
) {
    const WIDTH: f32 = 860.0;
    const HEIGHT: f32 = 150.0;
    let marked = rough.marked_dips();

    ui.horizontal(|ui| {
        ui.label("Chords");
        ui.add(
            egui::TextEdit::singleline(&mut view.progression_text)
                .hint_text("C F G  or  [C E G] [C F A]")
                .desired_width(240.0),
        );
        if ui.button("Play chords").clicked() && !rough.strip.notes.is_empty() {
            let pitches = rough.strip.notes.iter().map(|s| roughness::HELD_MIDI + s).collect();
            queue.0.push(rough.play(pitches, 2.0));
        }
        let playing = rough.scale_playback.is_some();
        if ui.button(if playing { "Stop" } else { "Play scale" }).clicked() {
            if playing {
                rough.scale_playback = None;
            } else {
                rough.start_scale(queue);
            }
        }
        let cut = ui.add(egui::Slider::new(&mut rough.cut, 0.0..=1.0).text("depth cut"));
        // Counting the dips at every stage is not instant, so it follows
        // the slider when it is let go.
        if cut.drag_stopped() || (cut.changed() && !cut.dragged()) {
            rough.cut_applied = rough.cut;
        }
        if ui.button("Save scale").on_hover_text("Write the marked dips as a Scala .scl file in scales/").clicked() {
            rough.save_scale();
        }
    });
    for error in &rough.strip.errors {
        ui.colored_label(egui::Color32::from_rgb(240, 120, 90), error);
    }

    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(WIDTH, HEIGHT), egui::Sense::click());
    let painter = ui.painter_at(rect);
    let dim = egui::Color32::from_gray(95);
    let text = egui::Color32::from_gray(190);
    let accent = egui::Color32::from_rgb(255, 77, 184);
    let font = egui::FontId::proportional(11.0);
    let (left, right) = (rect.left() + 10.0, rect.right() - 10.0);
    let (top, bottom) = (rect.top() + 26.0, rect.bottom() - 20.0);
    let x_of = |semis: f64| left + (right - left) * (semis / roughness::SPAN) as f32;

    for semitone in 0..=12 {
        let x = x_of(semitone as f64);
        painter.line_segment(
            [egui::pos2(x, top), egui::pos2(x, bottom)],
            egui::Stroke::new(1.0, egui::Color32::from_gray(48)),
        );
        painter.text(
            egui::pos2(x, bottom + 3.0),
            egui::Align2::CENTER_TOP,
            theory::note_name(60 + semitone),
            font.clone(),
            dim,
        );
    }
    // The stacked notes. One inside this octave is drawn solid and always
    // has a dip on it; one above the octave is drawn faint at its note name,
    // and need not have one.
    for note in &rough.strip.notes {
        let inside = (0.0..=roughness::SPAN).contains(note);
        let x = x_of(if inside { *note } else { note.rem_euclid(12.0) });
        let colour = if inside {
            egui::Color32::from_rgb(245, 184, 51)
        } else {
            egui::Color32::from_rgb(110, 88, 40)
        };
        painter.line_segment(
            [egui::pos2(x, bottom - 8.0), egui::pos2(x, bottom)],
            egui::Stroke::new(3.0, colour),
        );
    }

    let curve = &rough.strip.curve;
    if curve.is_empty() {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Type chords to stack them.",
            egui::FontId::proportional(13.0),
            dim,
        );
    } else {
        let low = curve.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        let high = curve.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
        let range = (high - low).max(1e-12);
        let y_of = |value: f64| bottom - (bottom - top) * ((value - low) / range) as f32;
        let line: Vec<egui::Pos2> =
            curve.iter().map(|(semis, value)| egui::pos2(x_of(*semis), y_of(*value))).collect();
        painter.add(egui::Shape::line(line, egui::Stroke::new(1.5, text)));
        for dip in &rough.strip.dips {
            painter.circle_filled(egui::pos2(x_of(dip.semis), y_of(dip.value)), 2.0, dim);
        }
        for dip in &marked {
            let at = egui::pos2(x_of(dip.semis), y_of(dip.value));
            painter.circle_filled(at, 4.0, accent);
            painter.text(
                egui::pos2(at.x, rect.top() + 2.0),
                egui::Align2::CENTER_TOP,
                dip_label(dip.semis),
                font.clone(),
                accent,
            );
        }
        if response.clicked() {
            if let Some(pointer) = response.interact_pointer_pos() {
                let nearest = marked.iter().min_by(|a, b| {
                    (x_of(a.semis) - pointer.x).abs().total_cmp(&(x_of(b.semis) - pointer.x).abs())
                });
                if let Some(dip) = nearest.filter(|d| (x_of(d.semis) - pointer.x).abs() < 12.0) {
                    queue.0.push(rough.play(vec![roughness::HELD_MIDI + dip.semis], 1.2));
                }
            }
        }
    }

    // The two ends of the octave are the same note.
    let notes = marked.iter().filter(|d| d.semis < roughness::SPAN - 0.01).count();
    ui.label(
        egui::RichText::new(format!(
            "Scale: {notes} notes. Dips are where one more voice costs least against these \
             chords, by the measure chosen; a pink dot is a dip at least the depth cut times as deep as the deepest. \
             Labels give the nearest piano note and the offset in cents. Click a dot to hear it. \
             Gold ticks are the chords' notes (faint: sounding above this octave)."
        ))
        .small()
        .weak(),
    );

    let matches = rough.matches();
    if !matches.is_empty() {
        let list: Vec<String> = matches
            .iter()
            .map(|m| {
                format!(
                    "{} ({} of {} found notes fit, {} of its {} notes found, miss {:.0} c, its first note at {})",
                    m.name,
                    m.found_matched,
                    m.found_total,
                    m.named_matched,
                    m.named_total,
                    m.mean_miss,
                    dip_label(m.tonic_cents / 100.0),
                )
            })
            .collect();
        ui.label(
            egui::RichText::new(format!(
                "Closest named scales, within {:.0} cents, octaves aside: {}. A scale and its modes \
are one entry. {} of the {} found notes are the chords' own notes, which are always dips, so a match made of them \
says only what the chords spell.",
                crate::rough::MATCH_CENTS,
                list.join("; "),
                rough.marked_on_notes().0,
                rough.marked_on_notes().1,
            ))
            .small(),
        );
    }
    if rough.strip.stages.len() > 1 {
        let list: Vec<String> = rough
            .strip
            .stages
            .iter()
            .enumerate()
            .map(|(i, s)| {
                format!(
                    "{} chord{}, {} notes: {} marked ({} on notes), {} at fixed depth ({} on notes)",
                    i + 1,
                    if i == 0 { "" } else { "s" },
                    s.notes,
                    s.relative,
                    s.relative_on_notes,
                    s.fixed,
                    s.fixed_on_notes,
                )
            })
            .collect();
        ui.label(
            egui::RichText::new(format!(
                "Dips as chords stack (cut {:.2}{}). {}. Fixed depth: at least the cut of the first chord's deepest dip, all stages on the first chord's scaling. The two ends of the octave count once.",
                rough.strip.stages_cut,
                if rough.strip.chords > crate::rough::MAX_STAGES {
                    format!(", first {} chords only", crate::rough::MAX_STAGES)
                } else {
                    String::new()
                },
                list.join(" | ")
            ))
            .small(),
        );
    }
    if let Some(saved) = &rough.saved {
        ui.label(egui::RichText::new(saved).small());
    }
}

/// Nearest piano note to a pitch, with the offset in cents when it is off.
fn dip_label(semis: f64) -> String {
    let nearest = semis.round();
    let cents = ((semis - nearest) * 100.0).round() as i32;
    let name = theory::note_name(60 + nearest as i32);
    if cents == 0 { name.to_string() } else { format!("{name}{cents:+}") }
}
