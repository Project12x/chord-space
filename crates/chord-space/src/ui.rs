//! The control panel.

use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};
use chord_math::{space, theory};

use crate::audio::PlayQueue;
use crate::path::ProgressionState;
use crate::state::{ColourBy, Points, UiHover, ViewState, sounding_pitches};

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
    points: Res<Points>,
    mut queue: ResMut<PlayQueue>,
    mut hover: ResMut<UiHover>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    egui::Window::new("Chord Space")
        .anchor(egui::Align2::RIGHT_TOP, [-12.0, 12.0])
        .default_width(300.0)
        .resizable(false)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;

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
                        queue.0.push((sounding, 1.4));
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

    hover.0 = ctx.is_pointer_over_egui() || ctx.egui_wants_pointer_input();
    Ok(())
}
