//! Chord Space: chords as points in a space with one axis per voice.

mod audio;
mod path;
mod points;
mod state;
mod ui;

use bevy::app::AppExit;
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::window::WindowResolution;
use bevy_egui::{EguiPlugin, EguiPrimaryContextPass};
use bevy_panorbit_camera::{PanOrbitCamera, PanOrbitCameraPlugin};

use state::{Options, Points, UiHover, ViewState};

fn main() {
    let options = Options::from_args();
    let mut view = ViewState::new(options.voices, options.folded, options.progression.clone());
    for (angle, value) in view.angles.iter_mut().zip(&options.angles) {
        *angle = value.rem_euclid(std::f64::consts::TAU);
    }
    view.slice = options.slice.filter(|_| view.n >= 4);
    view.colour_by = options.colour_by;

    App::new()
        .insert_resource(ClearColor(Color::srgb(0.055, 0.06, 0.07)))
        .insert_resource(view)
        .insert_resource(options)
        .init_resource::<Points>()
        .init_resource::<UiHover>()
        .init_resource::<audio::PlayQueue>()
        .init_resource::<path::ProgressionState>()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Chord Space".into(),
                resolution: WindowResolution::new(1400, 900),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        .add_plugins(PanOrbitCameraPlugin)
        .add_systems(Startup, (setup_camera, points::setup_palette))
        .add_systems(
            Update,
            (
                points::rebuild_points,
                path::sync_progression,
                points::tumble,
                points::reproject,
                points::animate_fold,
                points::place_points,
                points::restyle,
                frame_camera,
                points::pick,
                path::advance_playback,
                audio::play_queued,
                path::draw,
                scripted_screenshot,
            )
                .chain(),
        )
        .add_systems(EguiPrimaryContextPass, ui::panel)
        .run();
}

fn setup_camera(mut commands: Commands, options: Res<Options>) {
    commands.spawn((
        Transform::from_xyz(0.0, 0.0, 20.0),
        PanOrbitCamera {
            yaw: Some(options.yaw.unwrap_or(0.6)),
            pitch: Some(options.pitch.unwrap_or(0.35)),
            radius: Some(20.0),
            ..default()
        },
        // Colours are chosen directly; no filmic curve on top.
        Tonemapping::None,
        DebandDither::Disabled,
    ));
}

/// Pull the camera to a distance that fits the current view.
fn frame_camera(mut view: ResMut<ViewState>, mut camera: Single<&mut PanOrbitCamera>) {
    // The orbit camera overwrites its targets while it initialises.
    if !view.needs_reframe || !camera.initialized {
        return;
    }
    view.needs_reframe = false;
    let range = chord_math::space::raw_range(view.n);
    let raw_extent = (range.high - range.low) as f32;
    camera.target_radius = if view.folded { 22.0 } else { raw_extent * 2.3 };
    camera.target_focus = Vec3::ZERO;
    camera.force_update = true;
}

/// With `--screenshot <path>`: let the scene settle, save one frame, exit.
fn scripted_screenshot(
    options: Res<Options>,
    mut frame: Local<u32>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(path) = options.screenshot.clone() else { return };
    *frame += 1;
    match *frame {
        90 => {
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
        }
        150 => {
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}
