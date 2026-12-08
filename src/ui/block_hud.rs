//! One help line for the city block, refreshed with the walker's gait, weapon, and lock.

use bevy::prelude::*;

use crate::agents::walker::{Gait, Walker};
use crate::combat::range::Weapon;

#[derive(Component)]
pub(crate) struct GaitReadout;

pub(crate) fn spawn_hint(mut commands: Commands) {
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(16.0),
            left: Val::Px(16.0),
            padding: UiRect::all(Val::Px(8.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.05, 0.06, 0.08, 0.72)),
        Text::new(
            "Left click or WASD to walk. R toggles run. Q and E turn the camera. F uses a door.",
        ),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::srgb(0.93, 0.95, 0.97)),
        GaitReadout,
    ));
}

pub(crate) fn refresh_hint(walker: Query<&Walker>, mut text: Query<&mut Text, With<GaitReadout>>) {
    let Ok(walker) = walker.single() else {
        return;
    };
    let mode = if walker.running { "run" } else { "walk" };
    let gait = match walker.gait {
        Gait::Idle => "standing",
        Gait::Walk => "walking",
        Gait::Run => "running",
    };
    for mut line in &mut text {
        let weapon = match walker.weapon {
            Weapon::Pistol => "pistol",
            Weapon::Rifle => "rifle",
        };
        let aim = if walker.lock.is_some() {
            "locked"
        } else {
            "no target"
        };
        *line = Text::new(format!(
            "WASD or left click walks. R run ({mode}). Q E turn. F door. Right click locks, left click shoots ({weapon}, {aim}). {gait}."
        ));
    }
}
